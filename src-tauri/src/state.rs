//! 应用运行时状态与核心业务编排（架构书 §4、§9、§15）。
//!
//! 所有命令层操作都落到 [`AppState`] 的方法上，便于脱离 Tauri 运行时做集成测试。

use crate::icons;
use crate::launch;
use crate::overrides::{self, Overrides, OVERRIDES_FILE};
use crate::scan::{self, PreviewResult, ScanCache};
use crate::settings as settings_store;
use crate::storage::Storage;
use crate::util::{absolute_clean_path, clean_path, manual_source_id, now_unix, path_key};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use riffle_core::{
    Item, ManualSource, ManualSourceKind, PinyinEngine, SearchHit, SearchIndex, Settings,
    UsageStats,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

pub const CACHE_FILE: &str = "items.cache.json";
pub const USAGE_FILE: &str = "usage.json";

/// `search` 命令返回值。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub seq: u64,
    pub results: Vec<SearchHit>,
}

/// 来源信息（内置来源 + 手动来源）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceInfo {
    pub id: String,
    pub builtin: bool,
    /// 来源类型：`start_menu_user` / `start_menu_system` / `desktop` / `uwp` / `file` / `folder`。
    pub source_type: String,
    pub label: String,
    pub path: Option<String>,
    pub enabled: bool,
    pub recursive: Option<bool>,
    pub include_ext: Vec<String>,
    pub exclude_ext: Vec<String>,
    /// 缓存中属于该来源的条目数。
    pub item_count: usize,
}

/// 应用列表中的一行：合并用户覆盖后的条目 + 生效的启用状态 + 扩展名。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemView {
    #[serde(flatten)]
    pub item: Item,
    pub enabled: bool,
    /// 小写、不带点的扩展名（如 `html`、`mp3`、`exe`、`lnk`）；UWP 应用为空。
    pub extension: String,
}

/// `list_items` 的分页结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemList {
    pub total: usize,
    pub items: Vec<ItemView>,
}

/// `get_item_detail` 的返回值，额外附带主读音的拼音与首字母。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemDetail {
    #[serde(flatten)]
    pub item: Item,
    pub enabled: bool,
    /// 小写、不带点的扩展名；快捷方式与 UWP 应用为空。
    pub extension: String,
    pub pinyin_full: Option<String>,
    pub pinyin_initials: Option<String>,
}

/// 条目的扩展名（小写、不带点）。
///
/// 快捷方式取 `.lnk` / `.url` 等实际扩展名，可执行程序与文件取目标路径扩展名；
/// UWP 应用以 AUMID 启动，没有文件扩展名，返回空字符串。
fn item_extension(item: &Item) -> String {
    if item.kind == riffle_core::ItemKind::Uwp {
        return String::new();
    }
    let path = if item.target.is_empty() {
        &item.location
    } else {
        &item.target
    };
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// 关于页信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub log_dir: String,
}

/// 一次扫描的汇总。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RescanReport {
    /// 本次真正重新扫描的来源 ID。
    pub scanned_sources: Vec<String>,
    /// 重建索引后的条目总数（有效来源、去重后，含被禁用的条目）。
    pub total_items: usize,
}

/// `update_source` 的局部修改。
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SourcePatch {
    pub enabled: Option<bool>,
    pub recursive: Option<bool>,
    pub include_ext: Option<Vec<String>>,
    pub exclude_ext: Option<Vec<String>>,
    pub label: Option<String>,
}

struct Inner {
    settings: Settings,
    cache: ScanCache,
    overrides: Overrides,
    usage: UsageStats,
    /// 合并覆盖后的全部有效条目（含被禁用的），按展示名排序。
    effective_items: Vec<Item>,
    /// 条目 ID -> 生效启用状态。
    enabled_map: HashMap<String, bool>,
    /// 仅包含启用条目的搜索索引。
    index: SearchIndex,
}

/// 应用全局状态（Tauri 中以 `Arc<AppState>` 管理）。
pub struct AppState {
    storage: Storage,
    engine: PinyinEngine,
    inner: RwLock<Inner>,
    scan_mutex: Mutex<()>,
}

impl AppState {
    /// 从数据目录加载设置、缓存、覆盖与使用统计，并构建搜索索引。
    ///
    /// 不在此处主动扫描；启动时调用 [`AppState::rescan`]`(None, false)` 只扫描变化的来源。
    pub fn load(data_dir: PathBuf) -> Self {
        let storage = Storage::new(data_dir);
        let settings = settings_store::load(&storage);
        let cache = storage
            .read_json::<ScanCache>(CACHE_FILE)
            .unwrap_or_default();
        let overrides = storage
            .read_json::<Overrides>(OVERRIDES_FILE)
            .unwrap_or_default();
        let usage = storage
            .read_json::<UsageStats>(USAGE_FILE)
            .unwrap_or_default();
        let engine = PinyinEngine::new();

        let mut inner = Inner {
            settings,
            cache,
            overrides,
            usage,
            effective_items: Vec::new(),
            enabled_map: HashMap::new(),
            index: SearchIndex::build(Vec::new(), &engine),
        };
        rebuild(&mut inner, &engine);

        Self {
            storage,
            engine,
            inner: RwLock::new(inner),
            scan_mutex: Mutex::new(()),
        }
    }

    /// 当前设置副本。
    pub fn settings(&self) -> Settings {
        self.inner.read().unwrap().settings.clone()
    }

    // ------------------------------------------------------------------
    // 设置
    // ------------------------------------------------------------------

    /// 校验、保存并应用新设置，然后扫描因启用而变陈旧的来源。
    pub fn update_settings(&self, new_settings: Settings) -> Result<Settings, String> {
        let sanitized = settings_store::sanitize(new_settings)?;
        {
            let mut inner = self.inner.write().unwrap();
            let old_sources = inner.settings.sources.clone();
            let old_manual = inner.settings.manual_sources.clone();
            inner.settings = sanitized.clone();
            if let Err(e) = settings_store::save(&self.storage, &sanitized) {
                inner.settings.sources = old_sources;
                inner.settings.manual_sources = old_manual;
                return Err(e);
            }
            rebuild(&mut inner, &self.engine);
        }
        // 新启用的来源 / 变化的手动源在缓存中没有指纹，会被判定为过期并扫描
        self.rescan(None, false)?;
        Ok(sanitized)
    }

    /// 记录某块显示器上拖动后的浮窗位置（相对工作区左上角的逻辑像素）并持久化。
    pub fn set_saved_position(&self, monitor_id: &str, x: i32, y: i32) -> Result<Settings, String> {
        let snapshot = {
            let mut inner = self.inner.write().unwrap();
            inner
                .settings
                .window
                .saved_positions
                .insert(monitor_id.to_string(), riffle_core::SavedPosition { x, y });
            inner.settings.clone()
        };
        settings_store::save(&self.storage, &snapshot)?;
        Ok(snapshot)
    }

    // ------------------------------------------------------------------
    // 搜索与启动
    // ------------------------------------------------------------------

    /// 执行搜索（使用当前的 frecency 统计与 `max_results`）。
    pub fn search(&self, query: &str, seq: u64) -> SearchResponse {
        let inner = self.inner.read().unwrap();
        let results =
            inner
                .index
                .search(query, &inner.usage, now_unix(), inner.settings.max_results);
        SearchResponse { seq, results }
    }

    /// 启动条目；成功后才记录一次使用统计。
    pub fn launch_item(&self, id: &str) -> Result<(), String> {
        let item = self.find_item(id)?;
        // 先真正启动，失败不记录使用
        launch::launch(&item)?;

        let usage_snapshot = {
            let mut inner = self.inner.write().unwrap();
            inner.usage.record_launch(id, now_unix());
            inner.usage.clone()
        };
        if let Err(e) = self.storage.write_json(USAGE_FILE, &usage_snapshot) {
            eprintln!("[state] 写入使用统计失败：{e}");
        }
        Ok(())
    }

    /// 在资源管理器中打开条目所在位置。
    pub fn open_containing_folder(&self, id: &str) -> Result<(), String> {
        let item = self.find_item(id)?;
        launch::open_containing_folder(&item)
    }

    fn find_item(&self, id: &str) -> Result<Item, String> {
        let inner = self.inner.read().unwrap();
        inner
            .effective_items
            .iter()
            .find(|i| i.id == id)
            .cloned()
            .ok_or_else(|| "ERR_ITEM_NOT_FOUND: 条目不存在".to_string())
    }

    // ------------------------------------------------------------------
    // 应用列表
    // ------------------------------------------------------------------

    /// 分页列出有效条目（含禁用项），可按任意名称字段 / 路径过滤。
    pub fn list_items(&self, filter: Option<&str>, offset: usize, limit: usize) -> ItemList {
        let inner = self.inner.read().unwrap();
        let needle = filter
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());

        let matched: Vec<ItemView> = inner
            .effective_items
            .iter()
            .filter(|item| match &needle {
                None => true,
                Some(n) => item_matches(item, n),
            })
            .map(|item| ItemView {
                enabled: inner
                    .enabled_map
                    .get(&item.id)
                    .copied()
                    .unwrap_or(item.enabled_default),
                extension: item_extension(item),
                item: item.clone(),
            })
            .collect();

        let total = matched.len();
        let items = matched.into_iter().skip(offset).take(limit).collect();
        ItemList { total, items }
    }

    /// 条目详情：合并后的名称、启用状态与主读音拼音。
    pub fn get_item_detail(&self, id: &str) -> Result<ItemDetail, String> {
        let inner = self.inner.read().unwrap();
        let item = inner
            .effective_items
            .iter()
            .find(|i| i.id == id)
            .ok_or_else(|| "ERR_ITEM_NOT_FOUND: 条目不存在".to_string())?
            .clone();
        let enabled = inner
            .enabled_map
            .get(&item.id)
            .copied()
            .unwrap_or(item.enabled_default);
        let display = item.name_text(item.primary_name_field());
        let primary = self.engine.primary(display);
        let extension = item_extension(&item);
        Ok(ItemDetail {
            item,
            enabled,
            extension,
            pinyin_full: primary.as_ref().map(|p| p.full.clone()),
            pinyin_initials: primary.as_ref().map(|p| p.initials.clone()),
        })
    }

    /// 批量启用或禁用多个条目（用于应用列表按筛选结果一键开关）。
    ///
    /// 返回实际发生状态变化的条目数量；未知或重复的 ID 会被忽略，覆盖文件只写一次。
    pub fn set_items_enabled(&self, ids: &[String], enabled: bool) -> Result<usize, String> {
        let (snapshot, changed) = {
            let mut inner = self.inner.write().unwrap();
            let mut to_change: Vec<String> = Vec::new();
            let mut seen: HashSet<&str> = HashSet::new();
            for id in ids {
                if !seen.insert(id.as_str()) {
                    continue;
                }
                let Some(current) = inner.enabled_map.get(id).copied() else {
                    continue;
                };
                if current != enabled {
                    to_change.push(id.clone());
                }
            }
            if to_change.is_empty() {
                return Ok(0);
            }
            for id in &to_change {
                inner.overrides.items.entry(id.clone()).or_default().enabled = Some(enabled);
            }
            rebuild(&mut inner, &self.engine);
            (inner.overrides.clone(), to_change.len())
        };
        self.storage.write_json(OVERRIDES_FILE, &snapshot)?;
        Ok(changed)
    }

    /// 修改条目的中文名 / 英文名 / 别名；中英文名至少一个非空。
    pub fn update_item_names(
        &self,
        id: &str,
        zh: &str,
        en: &str,
        aliases: &[String],
    ) -> Result<ItemDetail, String> {
        let (zh_norm, en_norm, aliases_norm) = overrides::normalize_names_input(zh, en, aliases)?;

        let (changed, snapshot) = {
            let mut inner = self.inner.write().unwrap();
            if !inner.effective_items.iter().any(|i| i.id == id) {
                return Err("ERR_ITEM_NOT_FOUND: 条目不存在".to_string());
            }
            let ov = inner.overrides.items.entry(id.to_string()).or_default();
            // Some("") 表示显式清空；None 不会出现在这里（输入已校验至少一个非空）
            ov.zh = Some(zh_norm.unwrap_or_default());
            ov.en = Some(en_norm.unwrap_or_default());
            ov.aliases = Some(aliases_norm);
            rebuild(&mut inner, &self.engine);
            (true, inner.overrides.clone())
        };
        if changed {
            self.storage.write_json(OVERRIDES_FILE, &snapshot)?;
        }
        self.get_item_detail(id)
    }

    /// 启用或禁用条目。
    pub fn set_item_enabled(&self, id: &str, enabled: bool) -> Result<ItemDetail, String> {
        let snapshot = {
            let mut inner = self.inner.write().unwrap();
            if !inner.effective_items.iter().any(|i| i.id == id) {
                return Err("ERR_ITEM_NOT_FOUND: 条目不存在".to_string());
            }
            let ov = inner.overrides.items.entry(id.to_string()).or_default();
            ov.enabled = Some(enabled);
            rebuild(&mut inner, &self.engine);
            inner.overrides.clone()
        };
        self.storage.write_json(OVERRIDES_FILE, &snapshot)?;
        self.get_item_detail(id)
    }

    // ------------------------------------------------------------------
    // 来源管理
    // ------------------------------------------------------------------

    /// 列出全部来源及其缓存条目数。
    pub fn list_sources(&self) -> Vec<SourceInfo> {
        let inner = self.inner.read().unwrap();
        let s = &inner.settings;
        let count_for = |id: &str| {
            inner
                .cache
                .items
                .iter()
                .filter(|i| i.source_id == id)
                .count()
        };

        let mut out = vec![
            SourceInfo {
                id: scan::SRC_START_MENU_USER.to_string(),
                builtin: true,
                source_type: "start_menu_user".to_string(),
                label: "Start Menu (User)".to_string(),
                path: None,
                enabled: s.sources.start_menu_user,
                recursive: None,
                include_ext: Vec::new(),
                exclude_ext: Vec::new(),
                item_count: count_for(scan::SRC_START_MENU_USER),
            },
            SourceInfo {
                id: scan::SRC_START_MENU_SYSTEM.to_string(),
                builtin: true,
                source_type: "start_menu_system".to_string(),
                label: "Start Menu (System)".to_string(),
                path: None,
                enabled: s.sources.start_menu_system,
                recursive: None,
                include_ext: Vec::new(),
                exclude_ext: Vec::new(),
                item_count: count_for(scan::SRC_START_MENU_SYSTEM),
            },
            SourceInfo {
                id: scan::SRC_DESKTOP.to_string(),
                builtin: true,
                source_type: "desktop".to_string(),
                label: "Desktop".to_string(),
                path: None,
                enabled: s.sources.desktop,
                recursive: None,
                include_ext: Vec::new(),
                exclude_ext: Vec::new(),
                item_count: count_for(scan::SRC_DESKTOP),
            },
            SourceInfo {
                id: scan::SRC_UWP.to_string(),
                builtin: true,
                source_type: "uwp".to_string(),
                label: "UWP / Microsoft Store".to_string(),
                path: None,
                enabled: s.sources.uwp,
                recursive: None,
                include_ext: Vec::new(),
                exclude_ext: Vec::new(),
                item_count: count_for(scan::SRC_UWP),
            },
        ];

        for m in &s.manual_sources {
            out.push(SourceInfo {
                id: m.id.clone(),
                builtin: false,
                source_type: match m.kind {
                    ManualSourceKind::File => "file".to_string(),
                    ManualSourceKind::Folder => "folder".to_string(),
                },
                label: m.label.clone(),
                path: Some(m.path.clone()),
                enabled: m.enabled,
                recursive: Some(m.recursive),
                include_ext: m.include_ext.clone(),
                exclude_ext: m.exclude_ext.clone(),
                item_count: count_for(&m.id),
            });
        }
        out
    }

    fn source_info(&self, id: &str) -> Result<SourceInfo, String> {
        self.list_sources()
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| "ERR_SOURCE_NOT_FOUND: 来源不存在".to_string())
    }

    /// 文件夹预扫描（255 守卫）。
    pub fn preview_folder(&self, path: &str, recursive: bool) -> Result<PreviewResult, String> {
        scan::files::preview_folder(path, recursive)
    }

    /// 添加单个文件作为手动源。
    pub fn add_source_file(&self, path: &str) -> Result<SourceInfo, String> {
        let abs = absolute_clean_path(path);
        let path_str = clean_path(&abs);
        let meta = fs::metadata(&abs).map_err(|_| "ERR_PATH_NOT_FOUND: 文件不存在".to_string())?;
        if !meta.is_file() {
            return Err("ERR_NOT_A_FILE: 所选路径不是文件".to_string());
        }
        if !scan::associations::is_launchable_file(&path_str) {
            return Err("ERR_NOT_LAUNCHABLE: 系统没有打开该文件类型的方式".to_string());
        }

        let id = manual_source_id("file", &path_str);

        let snapshot = {
            let mut inner = self.inner.write().unwrap();
            let exists = inner.settings.manual_sources.iter().any(|s| {
                s.kind == ManualSourceKind::File && path_key(&s.path) == path_key(&path_str)
            });
            if !exists {
                let label = Path::new(&path_str)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&path_str)
                    .to_string();
                inner.settings.manual_sources.push(ManualSource {
                    id: id.clone(),
                    kind: ManualSourceKind::File,
                    path: path_str.clone(),
                    label,
                    enabled: true,
                    recursive: false,
                    include_ext: Vec::new(),
                    exclude_ext: Vec::new(),
                });
                rebuild(&mut inner, &self.engine);
                Some(inner.settings.clone())
            } else {
                None
            }
        };

        if let Some(settings) = snapshot {
            if let Err(e) = settings_store::save(&self.storage, &settings) {
                // 保存失败则回滚内存中的新增
                let mut inner = self.inner.write().unwrap();
                inner.settings.manual_sources.retain(|s| s.id != id);
                rebuild(&mut inner, &self.engine);
                return Err(e);
            }
        }

        self.rescan(None, false)?;
        // 可能是已存在的同路径来源，按路径找到真正生效的 ID
        self.list_sources()
            .into_iter()
            .find(|s| {
                s.source_type == "file"
                    && s.path
                        .as_deref()
                        .map(|p| path_key(p) == path_key(&path_str))
                        .unwrap_or(false)
            })
            .ok_or_else(|| "ERR_SOURCE_NOT_FOUND: 来源添加后未找到".to_string())
    }

    /// 添加文件夹作为手动源；`force == false` 时对超过 255 个可打开文件的目录返回错误。
    pub fn add_source_folder(
        &self,
        path: &str,
        recursive: bool,
        force: bool,
    ) -> Result<SourceInfo, String> {
        let abs = absolute_clean_path(path);
        let path_str = clean_path(&abs);
        let meta =
            fs::metadata(&abs).map_err(|_| "ERR_PATH_NOT_FOUND: 文件夹不存在".to_string())?;
        if !meta.is_dir() {
            return Err("ERR_NOT_A_FOLDER: 所选路径不是文件夹".to_string());
        }

        let preview = scan::files::preview_folder(&path_str, recursive)?;
        if preview.overflow && !force {
            return Err(format!(
                "ERR_FOLDER_TOO_MANY: 该文件夹包含超过 {} 个可打开条目（至少 {} 个），可能导致结果冗长、界面卡顿；确认后可强制添加",
                scan::FOLDER_WARN_THRESHOLD, preview.count
            ));
        }

        let id = manual_source_id("folder", &path_str);
        let key = path_key(&path_str);

        let (snapshot, needs_force_rescan, existing_changed) = {
            let mut inner = self.inner.write().unwrap();
            if let Some(existing) = inner
                .settings
                .manual_sources
                .iter_mut()
                .find(|s| s.kind == ManualSourceKind::Folder && path_key(&s.path) == key)
            {
                let mut changed = false;
                if existing.recursive != recursive {
                    existing.recursive = recursive;
                    changed = true;
                }
                if changed {
                    rebuild(&mut inner, &self.engine);
                }
                (changed.then(|| inner.settings.clone()), changed, true)
            } else {
                let label = Path::new(&path_str)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&path_str)
                    .to_string();
                inner.settings.manual_sources.push(ManualSource {
                    id: id.clone(),
                    kind: ManualSourceKind::Folder,
                    path: path_str.clone(),
                    label,
                    enabled: true,
                    recursive,
                    include_ext: Vec::new(),
                    exclude_ext: Vec::new(),
                });
                rebuild(&mut inner, &self.engine);
                (Some(inner.settings.clone()), false, false)
            }
        };

        if let Some(settings) = snapshot {
            settings_store::save(&self.storage, &settings)?;
        }
        if needs_force_rescan {
            self.rescan(Some(&id), true)?;
        } else if !existing_changed {
            self.rescan(None, false)?;
        }

        self.list_sources()
            .into_iter()
            .find(|s| {
                s.source_type == "folder"
                    && s.path
                        .as_deref()
                        .map(|p| path_key(p) == key)
                        .unwrap_or(false)
            })
            .ok_or_else(|| "ERR_SOURCE_NOT_FOUND: 来源添加后未找到".to_string())
    }

    /// 修改手动源的启用状态、递归、扩展名过滤或名称。
    pub fn update_source(&self, id: &str, patch: SourcePatch) -> Result<SourceInfo, String> {
        if !id.starts_with("manual:") {
            return Err("ERR_BUILTIN_SOURCE: 内置来源请在常规设置中开关".to_string());
        }

        let (snapshot, filter_changed) = {
            let mut inner = self.inner.write().unwrap();
            let Some(src) = inner
                .settings
                .manual_sources
                .iter_mut()
                .find(|s| s.id == id)
            else {
                return Err("ERR_SOURCE_NOT_FOUND: 来源不存在".to_string());
            };
            let mut filter_changed = false;
            if let Some(enabled) = patch.enabled {
                src.enabled = enabled;
            }
            if let Some(recursive) = patch.recursive {
                if src.recursive != recursive {
                    src.recursive = recursive;
                    filter_changed = true;
                }
            }
            if let Some(include) = &patch.include_ext {
                let norm = crate::util::normalize_ext_list(include);
                if src.include_ext != norm {
                    src.include_ext = norm;
                    filter_changed = true;
                }
            }
            if let Some(exclude) = &patch.exclude_ext {
                let norm = crate::util::normalize_ext_list(exclude);
                if src.exclude_ext != norm {
                    src.exclude_ext = norm;
                    filter_changed = true;
                }
            }
            if let Some(label) = &patch.label {
                if !label.trim().is_empty() && src.label != label.trim() {
                    src.label = label.trim().to_string();
                }
            }
            rebuild(&mut inner, &self.engine);
            (inner.settings.clone(), filter_changed)
        };

        settings_store::save(&self.storage, &snapshot)?;

        let enabled_now = snapshot
            .manual_sources
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.enabled)
            .unwrap_or(false);
        if filter_changed && enabled_now {
            self.rescan(Some(id), true)?;
        } else {
            self.rescan(None, false)?;
        }

        self.source_info(id)
    }

    /// 删除手动源，同时清理其缓存条目与指纹。
    pub fn remove_source(&self, id: &str) -> Result<(), String> {
        if !id.starts_with("manual:") {
            return Err("ERR_BUILTIN_SOURCE: 内置来源不能删除".to_string());
        }

        let snapshot = {
            let mut inner = self.inner.write().unwrap();
            let before = inner.settings.manual_sources.len();
            inner.settings.manual_sources.retain(|s| s.id != id);
            if inner.settings.manual_sources.len() == before {
                return Err("ERR_SOURCE_NOT_FOUND: 来源不存在".to_string());
            }
            inner.cache.items.retain(|i| i.source_id != id);
            inner.cache.fingerprints.remove(id);
            rebuild(&mut inner, &self.engine);
            (inner.settings.clone(), inner.cache.clone())
        };

        settings_store::save(&self.storage, &snapshot.0)?;
        self.storage.write_json(CACHE_FILE, &snapshot.1)?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // 扫描
    // ------------------------------------------------------------------

    /// 扫描过期来源（或 `force` 强制全部 / 单源）。
    ///
    /// - `only_source = Some(id)`：只扫描该来源（必须当前启用）
    /// - `force = false`：仅扫描指纹与缓存不一致的来源
    /// - `force = true`：忽略指纹强制重扫目标来源
    pub fn rescan(&self, only_source: Option<&str>, force: bool) -> Result<RescanReport, String> {
        let _guard = self.scan_mutex.lock().unwrap();

        let (settings, old_cache) = {
            let inner = self.inner.read().unwrap();
            (inner.settings.clone(), inner.cache.clone())
        };
        let active_ids = scan::active_source_ids(&settings);

        let mut new_cache = old_cache.clone();
        new_cache.version = 1;
        let mut rescanned: Vec<String> = Vec::new();

        for id in &active_ids {
            let targeted = only_source.map(|o| o == id).unwrap_or(true);
            if !targeted {
                continue;
            }
            let cached_fp = old_cache.fingerprints.get(id);
            let current_fp = scan::source_fingerprint(id, &settings);
            let stale = force || only_source.is_some() || cached_fp != Some(&current_fp);
            if !stale {
                continue;
            }

            let items = scan::scan_source(id, &settings);
            new_cache.items.retain(|i| i.source_id != *id);
            new_cache.items.extend(items);
            // 扫描完成后的指纹写入缓存，下次启动直接比对
            let fp = scan::source_fingerprint(id, &settings);
            new_cache.fingerprints.insert(id.clone(), fp);
            rescanned.push(id.clone());
        }

        // 清理已被删除的手动源在缓存中的残留
        let manual_ids: HashSet<&str> = settings
            .manual_sources
            .iter()
            .map(|s| s.id.as_str())
            .collect();
        new_cache.items.retain(|i| {
            !i.source_id.starts_with("manual:") || manual_ids.contains(i.source_id.as_str())
        });
        new_cache
            .fingerprints
            .retain(|k, _| !k.starts_with("manual:") || manual_ids.contains(k.as_str()));

        if !rescanned.is_empty() {
            new_cache.scanned_at = now_unix();
        } else {
            new_cache.scanned_at = old_cache.scanned_at;
        }

        let total_items = {
            let mut inner = self.inner.write().unwrap();
            inner.cache = new_cache.clone();
            rebuild(&mut inner, &self.engine);
            inner.effective_items.len()
        };

        if !rescanned.is_empty() {
            if let Err(e) = self.storage.write_json(CACHE_FILE, &new_cache) {
                eprintln!("[state] 写入扫描缓存失败：{e}");
            }
        }

        Ok(RescanReport {
            scanned_sources: rescanned,
            total_items,
        })
    }

    // ------------------------------------------------------------------
    // 图标与信息
    // ------------------------------------------------------------------

    /// 获取条目图标（PNG data URL）；条目不存在返回错误，提取失败返回 `Ok(None)`。
    pub fn get_icon(&self, id: &str) -> Result<Option<String>, String> {
        let item = self.find_item(id)?;
        match icons::get_icon_png(&item, &self.storage.icons_dir()) {
            Ok(png) => Ok(Some(format!(
                "data:image/png;base64,{}",
                STANDARD.encode(png)
            ))),
            Err(e) => {
                eprintln!("[state] 提取图标失败（{}）：{e}", item.names.original);
                Ok(None)
            }
        }
    }

    // ------------------------------------------------------------------
    // 字体
    // ------------------------------------------------------------------

    /// 列出已导入的自定义字体。
    pub fn list_fonts(&self) -> Vec<crate::fonts::FontInfo> {
        crate::fonts::list_fonts(&self.storage)
    }

    /// 导入字体文件（复制到数据目录并记录元数据）。
    pub fn import_font(&self, path: &str) -> Result<crate::fonts::FontInfo, String> {
        crate::fonts::import_font(&self.storage, path)
    }

    /// 删除已导入的字体；若它正被设为界面字体，同时清除 `font_id`。
    pub fn remove_font(&self, id: &str) -> Result<(), String> {
        crate::fonts::remove_font(&self.storage, id)?;
        let snapshot = {
            let mut inner = self.inner.write().unwrap();
            if inner.settings.font_id.as_deref() == Some(id) {
                inner.settings.font_id = None;
                Some(inner.settings.clone())
            } else {
                None
            }
        };
        if let Some(settings) = snapshot {
            settings_store::save(&self.storage, &settings)?;
        }
        Ok(())
    }

    /// 读取字体为 data URL（供前端 `@font-face` 使用）。
    pub fn font_data_url(&self, id: &str) -> Result<String, String> {
        crate::fonts::font_data_url(&self.storage, id)
    }

    /// 应用信息（关于页 / 测试）。
    pub fn app_info(&self) -> AppInfo {
        AppInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            data_dir: clean_path(self.storage.data_dir()),
            log_dir: clean_path(&self.storage.data_dir().join("logs")),
        }
    }
}

fn item_matches(item: &Item, needle: &str) -> bool {
    let any = |s: &str| s.to_lowercase().contains(needle);
    item.names.zh.as_deref().map(any).unwrap_or(false)
        || item.names.en.as_deref().map(any).unwrap_or(false)
        || any(&item.names.original)
        || item.names.aliases.iter().any(|a| any(a))
        || any(&item.location)
        || any(&item.target)
}

/// 由缓存 + 覆盖重建有效条目列表与搜索索引。
fn rebuild(inner: &mut Inner, engine: &PinyinEngine) {
    let active: HashSet<String> = scan::active_source_ids(&inner.settings)
        .into_iter()
        .collect();

    let (effective, enabled_map, enabled_items) = {
        let mut raw: Vec<Item> = inner
            .cache
            .items
            .iter()
            .filter(|i| active.contains(&i.source_id))
            .cloned()
            .collect();
        // 稳定排序：优先级高的来源在前；同优先级保持扫描顺序
        raw.sort_by_key(|it| scan::source_priority(&it.source_id));

        let mut seen: HashSet<String> = HashSet::new();
        let mut effective: Vec<Item> = Vec::new();
        let mut enabled_map: HashMap<String, bool> = HashMap::new();
        let mut enabled_items: Vec<Item> = Vec::new();

        for raw_item in raw {
            if !seen.insert(raw_item.id.clone()) {
                continue;
            }
            let ov = inner.overrides.items.get(&raw_item.id);
            let merged = overrides::apply(&raw_item, ov);
            let enabled = overrides::effective_enabled(&raw_item, ov);
            enabled_map.insert(merged.id.clone(), enabled);
            if enabled {
                enabled_items.push(merged.clone());
            }
            effective.push(merged);
        }

        effective.sort_by(|a, b| {
            let an = a.name_text(a.primary_name_field()).to_lowercase();
            let bn = b.name_text(b.primary_name_field()).to_lowercase();
            an.cmp(&bn).then_with(|| a.id.cmp(&b.id))
        });

        (effective, enabled_map, enabled_items)
    };

    inner.index = SearchIndex::build(enabled_items, engine);
    inner.effective_items = effective;
    inner.enabled_map = enabled_map;
}
