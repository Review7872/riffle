//! 来源扫描子系统（架构书 §9）。
//!
//! - [`start_menu`]：开始菜单 / 桌面快捷方式（`.lnk`、`.url`、`.appref-ms`）
//! - [`uwp`]：AppsFolder 中的 UWP / Microsoft Store 应用
//! - [`files`]：手动添加的单个文件与文件夹
//! - [`associations`]：文件关联与可打开判定
//! - [`shortcut`]：`.lnk` 解析与 PE 版本信息读取

pub mod associations;
pub mod files;
pub mod shortcut;
pub mod start_menu;
pub mod uwp;

use crate::util::{contains_han, is_ascii_name, path_key, sha256_hex, stable_id};
use riffle_core::{Item, ItemNames, Settings};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub use files::PreviewResult;
pub use start_menu::{SRC_DESKTOP, SRC_START_MENU_SYSTEM, SRC_START_MENU_USER};
pub use uwp::SRC_UWP;

/// 文件夹数量守卫阈值：可打开文件超过 255 个时提示用户。
pub const FOLDER_WARN_THRESHOLD: usize = 255;
/// 预扫描上限：数到第 256 个即停止。
pub const FOLDER_PREVIEW_LIMIT: usize = FOLDER_WARN_THRESHOLD + 1;

/// 扫描缓存文件内容（`items.cache.json`）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanCache {
    pub version: u32,
    /// 最近一次扫描时间（Unix 秒）。
    pub scanned_at: i64,
    /// 原始扫描结果（未合并用户覆盖）。
    pub items: Vec<Item>,
    /// 各来源的指纹：`source_id -> fingerprint`。
    pub fingerprints: HashMap<String, String>,
}

/// 由来源与键生成图标缓存键（16 位十六进制）。
pub fn icon_key_for(kind_tag: &str, key: &str) -> String {
    let hex = sha256_hex(&format!("icon:{kind_tag}:{key}"));
    hex[..16].to_string()
}

/// 由原始名称与可选的版本信息推导中文名 / 英文名。
///
/// 规则（需求 §3.1）：
/// - 原始名含汉字 → 作为中文名；否则作为英文名
/// - 版本信息中的 FileDescription / ProductName 若与原始名不同：
///   含汉字且中文名为空 → 填中文名；纯 ASCII 且英文名为空 → 填英文名
/// - 最终至少保证一个名称存在
pub fn derive_names(original: &str, version: Option<&shortcut::VersionStrings>) -> ItemNames {
    let original = original.trim().to_string();
    let mut zh: Option<String> = None;
    let mut en: Option<String> = None;

    if contains_han(&original) {
        zh = Some(original.clone());
    } else if !original.is_empty() {
        en = Some(original.clone());
    }

    if let Some(v) = version {
        let candidates = [v.file_description.as_deref(), v.product_name.as_deref()];
        for candidate in candidates.into_iter().flatten() {
            let c = candidate.trim();
            if c.is_empty() || c.eq_ignore_ascii_case(&original) || c == original {
                continue;
            }
            if contains_han(c) {
                if zh.is_none() {
                    zh = Some(c.to_string());
                }
            } else if is_ascii_name(c) && en.is_none() {
                en = Some(c.to_string());
            }
        }
    }

    if zh.is_none() && en.is_none() {
        if original.is_empty() {
            zh = Some("未命名".to_string());
        } else {
            en = Some(original.clone());
        }
    }

    ItemNames {
        original,
        zh,
        en,
        aliases: Vec::new(),
    }
}

/// 默认过滤规则：卸载程序与说明文档默认禁用（仍可在应用列表中手动启用）。
pub fn is_filtered_default_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["uninstall", "卸载", "readme"]
        .iter()
        .any(|kw| lower.contains(kw))
}

/// 当前启用的来源 ID 列表（内置来源按优先级顺序 + 启用的手动源）。
pub fn active_source_ids(settings: &Settings) -> Vec<String> {
    let mut ids = Vec::new();
    if settings.sources.start_menu_user {
        ids.push(SRC_START_MENU_USER.to_string());
    }
    if settings.sources.start_menu_system {
        ids.push(SRC_START_MENU_SYSTEM.to_string());
    }
    if settings.sources.desktop {
        ids.push(SRC_DESKTOP.to_string());
    }
    if settings.sources.uwp {
        ids.push(SRC_UWP.to_string());
    }
    for src in &settings.manual_sources {
        if src.enabled {
            ids.push(src.id.clone());
        }
    }
    ids
}

/// 去重优先级：数值越小越优先（开始菜单用户 > 系统 > 桌面 > UWP > 手动源）。
pub fn source_priority(source_id: &str) -> u8 {
    match source_id {
        SRC_START_MENU_USER => 0,
        SRC_START_MENU_SYSTEM => 1,
        SRC_DESKTOP => 2,
        SRC_UWP => 3,
        _ => 4,
    }
}

/// 来源指纹：用于判断该来源自上次扫描以来是否发生变化。
pub fn source_fingerprint(source_id: &str, settings: &Settings) -> String {
    match source_id {
        SRC_START_MENU_USER | SRC_START_MENU_SYSTEM | SRC_DESKTOP => {
            start_menu::fingerprint(source_id)
        }
        SRC_UWP => "uwp:v1".to_string(),
        other => match settings.manual_sources.iter().find(|s| s.id == other) {
            Some(src) => files::manual_fingerprint(src),
            None => "missing".to_string(),
        },
    }
}

/// 扫描单个来源，返回原始条目列表（不合并用户覆盖）。
pub fn scan_source(source_id: &str, settings: &Settings) -> Vec<Item> {
    match source_id {
        SRC_START_MENU_USER | SRC_START_MENU_SYSTEM | SRC_DESKTOP => start_menu::scan(source_id),
        SRC_UWP => uwp::scan_uwp(),
        other => match settings.manual_sources.iter().find(|s| s.id == other) {
            Some(src) => files::scan_manual(src),
            None => Vec::new(),
        },
    }
}

/// 便捷函数：给定来源与路径生成手动文件条目（供测试使用）。
#[allow(dead_code)]
pub fn manual_file_item(path: &Path, source_id: &str) -> Option<Item> {
    files::item_from_file(path, source_id)
}

/// 稳定 ID 辅助导出，供状态层生成手动源 ID 以外的键。
#[allow(dead_code)]
pub fn make_stable_id(prefix: &str, key: &str) -> String {
    stable_id(prefix, &path_key(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shortcut::VersionStrings;

    #[test]
    fn derive_names_rules() {
        // 中文原名
        let n = derive_names("微信", None);
        assert_eq!(n.zh.as_deref(), Some("微信"));
        assert_eq!(n.en, None);

        // 英文原名
        let n = derive_names("Visual Studio Code", None);
        assert_eq!(n.en.as_deref(), Some("Visual Studio Code"));
        assert_eq!(n.zh, None);

        // 中文原名 + 英文版本信息
        let v = VersionStrings {
            file_description: Some("WeChat".into()),
            product_name: Some("微信".into()),
        };
        let n = derive_names("微信", Some(&v));
        assert_eq!(n.zh.as_deref(), Some("微信"));
        assert_eq!(n.en.as_deref(), Some("WeChat"));

        // 英文原名 + 中文版本信息
        let v = VersionStrings {
            file_description: Some("计算器".into()),
            product_name: Some("Calculator".into()),
        };
        let n = derive_names("calc", Some(&v));
        assert_eq!(n.zh.as_deref(), Some("计算器"));
        assert_eq!(n.en.as_deref(), Some("calc"));

        // 版本信息与原名相同则忽略
        let v = VersionStrings {
            file_description: Some("Notepad".into()),
            product_name: None,
        };
        let n = derive_names("Notepad", Some(&v));
        assert_eq!(n.en.as_deref(), Some("Notepad"));
        assert_eq!(n.zh, None);
    }

    #[test]
    fn derive_names_always_valid() {
        for original in ["微信", "Chrome", "QQ音乐", "", "!!!"] {
            let n = derive_names(original, None);
            assert!(n.is_valid(), "original = {original:?}");
        }
    }

    #[test]
    fn filtered_default_names() {
        assert!(is_filtered_default_name("Uninstall Tool"));
        assert!(is_filtered_default_name("卸载 微信"));
        assert!(is_filtered_default_name("README"));
        assert!(!is_filtered_default_name("微信"));
        assert!(!is_filtered_default_name("Visual Studio Code"));
    }

    #[test]
    fn priorities_and_active_sources() {
        let mut settings = Settings::default();
        assert_eq!(
            active_source_ids(&settings),
            vec![SRC_START_MENU_USER, SRC_START_MENU_SYSTEM, SRC_UWP]
        );
        settings.sources.desktop = true;
        settings.manual_sources.push(riffle_core::ManualSource {
            id: "manual:1".into(),
            kind: riffle_core::ManualSourceKind::File,
            path: "C:\\a.mp3".into(),
            label: "a.mp3".into(),
            enabled: true,
            recursive: false,
            include_ext: vec![],
            exclude_ext: vec![],
        });
        settings.manual_sources.push(riffle_core::ManualSource {
            id: "manual:2".into(),
            kind: riffle_core::ManualSourceKind::File,
            path: "C:\\b.mp3".into(),
            label: "b.mp3".into(),
            enabled: false,
            recursive: false,
            include_ext: vec![],
            exclude_ext: vec![],
        });
        let ids = active_source_ids(&settings);
        assert!(ids.contains(&SRC_DESKTOP.to_string()));
        assert!(ids.contains(&"manual:1".to_string()));
        assert!(!ids.contains(&"manual:2".to_string()));
        assert!(source_priority(SRC_START_MENU_USER) < source_priority(SRC_START_MENU_SYSTEM));
        assert!(source_priority(SRC_DESKTOP) < source_priority(SRC_UWP));
        assert!(source_priority(SRC_UWP) < source_priority("manual:1"));
    }
}
