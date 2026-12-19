//! 核心数据模型。
//!
//! 与 `docs/architecture.md` §5 对应。所有类型均可直接序列化为 JSON，
//! 作为前后端 IPC 与本地持久化的契约。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 可启动条目的类型（§5.1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// 开始菜单 / 桌面快捷方式（`.lnk`、`.url` 等）。
    Shortcut,
    /// UWP / Microsoft Store 应用（以 AUMID 启动）。
    Uwp,
    /// 可执行程序（`.exe`）。
    Executable,
    /// 通过文件关联打开的文件（`.mp3`、`.mp4`、`.pdf` 等）。
    File,
}

/// 条目的名称集合（§3.1）。
///
/// 约束：`zh` 与 `en` 至少存在一个非空值（见 [`ItemNames::is_valid`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ItemNames {
    /// 系统显示名 / 文件名（去扩展名），必填。
    pub original: String,
    /// 中文名，用于中文子串与拼音匹配。
    #[serde(default)]
    pub zh: Option<String>,
    /// 英文名，用于英文子串与英文单词首字母匹配。
    #[serde(default)]
    pub en: Option<String>,
    /// 额外别名。
    #[serde(default)]
    pub aliases: Vec<String>,
}

fn non_blank(value: &Option<String>) -> bool {
    value
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
}

impl ItemNames {
    /// 中文名与英文名是否至少存在一个非空值。
    pub fn is_valid(&self) -> bool {
        non_blank(&self.zh) || non_blank(&self.en)
    }
}

/// 扫描得到的可启动条目（§5.1）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// 稳定 ID，规则见 §5.4。
    pub id: String,
    pub kind: ItemKind,
    /// 来源 ID：`start-menu-user` / `start-menu-system` / `uwp` / `desktop` / `manual:<uuid>`。
    pub source_id: String,
    /// 启动目标：exe 路径 / 文件路径 / `.lnk` 路径 / AUMID。
    pub target: String,
    /// 展示位置：快捷方式路径或文件路径。
    pub location: String,
    /// 快捷方式参数。
    #[serde(default)]
    pub args: Option<String>,
    /// 工作目录。
    #[serde(default)]
    pub working_dir: Option<String>,
    /// 图标缓存键。
    #[serde(default)]
    pub icon_key: String,
    /// 名称集合。
    pub names: ItemNames,
    /// 扫描阶段判断的默认启用状态（过滤卸载程序等）。
    #[serde(default = "default_true")]
    pub enabled_default: bool,
    /// 手动源文件条目的文件大小，用于变化检测。
    #[serde(default)]
    pub file_size: Option<u64>,
    /// 文件修改时间（Unix 秒），用于变化检测。
    #[serde(default)]
    pub modified: Option<i64>,
}

fn default_true() -> bool {
    true
}

fn default_version() -> u32 {
    1
}

fn default_hotkey() -> String {
    "Alt+Space".to_string()
}

fn default_max_results() -> usize {
    50
}

impl Item {
    /// 按名称字段取对应的显示文本；缺失时回退到 `original`。
    ///
    /// 返回值与匹配器给出的 `ranges`（字符下标）对应。
    pub fn name_text(&self, field: NameField) -> &str {
        match field {
            NameField::Zh => self
                .names
                .zh
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&self.names.original),
            NameField::En => self
                .names
                .en
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&self.names.original),
            NameField::Original => &self.names.original,
            NameField::Alias(index) => self
                .names
                .aliases
                .get(index)
                .map(String::as_str)
                .unwrap_or(&self.names.original),
        }
    }

    /// 列表展示用的首选名称字段：优先中文名，其次英文名，最后原始名。
    pub fn primary_name_field(&self) -> NameField {
        if non_blank(&self.names.zh) {
            NameField::Zh
        } else if non_blank(&self.names.en) {
            NameField::En
        } else {
            NameField::Original
        }
    }
}

/// 界面语言（§5.5）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en-US")]
    EnUs,
}

/// 皮肤（§5.5 / §9.1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Skin {
    #[default]
    Win11,
    Win10,
    Macos,
}

/// 浅色 / 深色模式（§5.5）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    #[default]
    System,
    Light,
    Dark,
}

/// 内置来源开关（§5.5）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuiltinSources {
    pub start_menu_user: bool,
    pub start_menu_system: bool,
    pub uwp: bool,
    pub desktop: bool,
}

impl Default for BuiltinSources {
    fn default() -> Self {
        Self {
            start_menu_user: true,
            start_menu_system: true,
            uwp: true,
            desktop: false,
        }
    }
}

/// 手动源类型（§5.3）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ManualSourceKind {
    /// 单个文件。
    File,
    /// 文件夹（默认递归）。
    Folder,
}

/// 手动添加的来源（§5.3）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualSource {
    /// 形如 `manual:<uuid>`。
    pub id: String,
    pub kind: ManualSourceKind,
    /// 文件或文件夹的完整路径。
    pub path: String,
    /// 展示用名称（通常为文件名 / 文件夹名）。
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 仅 `Folder` 有效：是否递归子文件夹。
    #[serde(default = "default_true")]
    pub recursive: bool,
    /// 仅 `Folder` 有效：空表示全部可打开类型。
    #[serde(default)]
    pub include_ext: Vec<String>,
    /// 仅 `Folder` 有效：排除的扩展名。
    #[serde(default)]
    pub exclude_ext: Vec<String>,
}

/// 某块显示器上保存的浮窗位置（相对该显示器工作区左上角的逻辑像素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SavedPosition {
    pub x: i32,
    pub y: i32,
}

/// 浮窗窗口外观与布局设置（「窗口」设置页）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    /// 浮窗宽度（逻辑像素，480–1200）。
    pub width: u32,
    /// 高度模式：`auto`（按结果行数自适应）或 `fixed`（固定高度）。
    pub height_mode: String,
    /// 自适应模式下的最大可见行数（3–12），超出滚动。
    pub max_rows: u8,
    /// 固定模式下的高度（逻辑像素，320–900）。
    pub fixed_height: u32,
    /// 界面缩放百分比（90–130）。
    pub font_scale: u8,
    /// 行密度：`compact` / `standard` / `cozy`。
    pub row_density: String,
    /// 图标尺寸（逻辑像素，24–48）。
    pub icon_size: u8,
    /// 显示器：`cursor`（鼠标所在）/ `primary`（主显示器）/ 显示器设备 ID。
    pub monitor: String,
    /// 水平对齐：`center` / `left` / `right`。
    pub align_x: String,
    /// 水平偏移（逻辑像素，-300–300）。
    pub offset_x: i32,
    /// 垂直位置：工作区高度的百分比（0–100）。
    pub y_percent: u8,
    /// 垂直偏移（逻辑像素，-300–300）。
    pub offset_y: i32,
    /// 背景不透明度百分比（40–100）；`None` 表示跟随皮肤默认值。
    pub opacity: Option<u8>,
    /// 是否启用系统窗口模糊（亚克力 / Mica）。
    pub blur: bool,
    /// 输入内容时背景变实（不透明）。
    pub solid_on_focus: bool,
    /// 唤起动画：`off` / `fast` / `normal`。
    pub animation: String,
    /// 是否显示行尾 `Alt+N` 快捷键提示。
    pub show_hints: bool,
    /// 是否显示结果副标题（英文名 / 类型 / 路径）。
    pub show_subtitle: bool,
    /// 是否按显示器分别记住拖动后的浮窗位置。
    pub remember_position: bool,
    /// 每块显示器上保存的位置，键为显示器设备 ID（如 `\\.\DISPLAY1`）。
    #[serde(default)]
    pub saved_positions: std::collections::BTreeMap<String, SavedPosition>,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            width: 700,
            height_mode: "auto".to_string(),
            max_rows: 7,
            fixed_height: 480,
            font_scale: 100,
            row_density: "standard".to_string(),
            icon_size: 36,
            monitor: "cursor".to_string(),
            align_x: "center".to_string(),
            offset_x: 0,
            y_percent: 18,
            offset_y: 0,
            opacity: None,
            blur: true,
            solid_on_focus: false,
            animation: "normal".to_string(),
            show_hints: true,
            show_subtitle: true,
            remember_position: true,
            saved_positions: std::collections::BTreeMap::new(),
        }
    }
}

/// 应用设置（§5.5）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub hotkey: String,
    pub language: Language,
    pub skin: Skin,
    pub color_mode: ColorMode,
    pub font_id: Option<String>,
    pub autostart: bool,
    pub clear_query_on_show: bool,
    pub max_results: usize,
    pub sources: BuiltinSources,
    pub manual_sources: Vec<ManualSource>,
    pub window: WindowSettings,
    /// 是否隐藏右下角任务栏通知区的托盘图标（隐藏后可通过浮窗右键菜单或 Ctrl+I 打开设置）。
    #[serde(default)]
    pub hide_tray_icon: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: default_version(),
            hotkey: default_hotkey(),
            language: Language::System,
            skin: Skin::Win11,
            color_mode: ColorMode::System,
            font_id: None,
            autostart: false,
            clear_query_on_show: true,
            max_results: default_max_results(),
            sources: BuiltinSources::default(),
            manual_sources: Vec::new(),
            window: WindowSettings::default(),
            hide_tray_icon: false,
        }
    }
}

/// 名称字段标识：命中发生在哪个名称上（用于前端选取高亮文本）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameField {
    Zh,
    En,
    Original,
    Alias(usize),
}

/// 命中类型（§7.1 的命中等级）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchType {
    /// 空查询（按 frecency 排列的常用条目）。
    Empty,
    /// 名称完全匹配。
    Exact,
    /// 名称前缀匹配。
    Prefix,
    /// 拼音首字母或英文单词首字母精确 / 前缀匹配。
    Initials,
    /// 全拼前缀匹配。
    PinyinFullPrefix,
    /// 名称子串匹配。
    Substring,
    /// 全拼子串匹配。
    PinyinFullSubstring,
    /// 拼音首字母子串匹配。
    InitialsSubstring,
    /// 英文单词首字母子串匹配。
    WordInitialsSubstring,
    /// 模糊子序列匹配。
    Fuzzy,
}

/// 高亮区间：`[start, end)`，单位是名称字符串的 `char`（Unicode 标量）下标。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchRange {
    pub start: usize,
    pub end: usize,
}

/// 单条使用统计（§5.6）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct UsageEntry {
    /// 累计成功启动次数。
    #[serde(default)]
    pub count: u32,
    /// 最近一次成功启动时间（Unix 秒）。
    #[serde(default)]
    pub last_used: i64,
    /// 最近一次写入时的衰减分，便于调试与排序缓存。
    #[serde(default)]
    pub score: f64,
}

/// 全部条目的使用统计（§5.6）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct UsageStats {
    #[serde(default)]
    pub items: HashMap<String, UsageEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_require_zh_or_en() {
        let mut names = ItemNames {
            original: "foo".into(),
            zh: None,
            en: None,
            aliases: vec![],
        };
        assert!(!names.is_valid());
        names.zh = Some("   ".into());
        assert!(!names.is_valid());
        names.en = Some("Foo".into());
        assert!(names.is_valid());
        names.en = None;
        names.zh = Some("示例".into());
        assert!(names.is_valid());
    }

    #[test]
    fn default_settings_match_spec() {
        let s = Settings::default();
        assert_eq!(s.version, 1);
        assert_eq!(s.hotkey, "Alt+Space");
        assert_eq!(s.language, Language::System);
        assert_eq!(s.skin, Skin::Win11);
        assert_eq!(s.color_mode, ColorMode::System);
        assert!(s.clear_query_on_show);
        assert_eq!(s.max_results, 50);
        assert!(s.sources.start_menu_user);
        assert!(s.sources.start_menu_system);
        assert!(s.sources.uwp);
        assert!(!s.sources.desktop);
        assert!(s.manual_sources.is_empty());
    }

    #[test]
    fn settings_json_roundtrip_and_defaults() {
        let json = r#"{ "hotkey": "Ctrl+Space", "skin": "macos", "language": "zh-CN", "max_results": 30 }"#;
        let s: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(s.hotkey, "Ctrl+Space");
        assert_eq!(s.skin, Skin::Macos);
        assert_eq!(s.language, Language::ZhCn);
        assert_eq!(s.max_results, 30);
        // 未提供的字段取默认值
        assert_eq!(s.version, 1);
        assert!(s.sources.start_menu_user);
        let back = serde_json::to_string(&s).unwrap();
        let round: Settings = serde_json::from_str(&back).unwrap();
        assert_eq!(s, round);
    }

    #[test]
    fn name_text_falls_back_when_field_missing() {
        let item = Item {
            id: "itm_x".into(),
            kind: ItemKind::Shortcut,
            source_id: "start-menu-user".into(),
            target: "C:\\WeChat.lnk".into(),
            location: "C:\\WeChat.lnk".into(),
            args: None,
            working_dir: None,
            icon_key: String::new(),
            names: ItemNames {
                original: "微信".into(),
                zh: Some("微信".into()),
                en: Some("WeChat".into()),
                aliases: vec!["weixin".into()],
            },
            enabled_default: true,
            file_size: None,
            modified: None,
        };
        assert_eq!(item.name_text(NameField::Zh), "微信");
        assert_eq!(item.name_text(NameField::En), "WeChat");
        assert_eq!(item.name_text(NameField::Alias(0)), "weixin");
        assert_eq!(item.name_text(NameField::Alias(9)), "微信");
        assert_eq!(item.primary_name_field(), NameField::Zh);
    }
}
