//! 用户覆盖（架构书 §5.2）：对扫描结果的改名、别名与启用状态修改。
//!
//! 只保存用户实际修改过的字段；未修改的字段继续跟随扫描结果。
//! 扫描缓存可以整体重建，而 `overrides.json` 按稳定 ID 长期保留。

use riffle_core::{Item, ItemNames};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const OVERRIDES_FILE: &str = "overrides.json";

/// 单个条目的用户覆盖。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemOverride {
    /// `Some("")` 表示用户显式清空了中文名；`None` 表示未修改。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zh: Option<String>,
    /// `Some("")` 表示用户显式清空了英文名；`None` 表示未修改。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en: Option<String>,
    /// 覆盖别名列表。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    /// 覆盖启用状态；`None` 跟随扫描阶段的 `enabled_default`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

/// 全部用户覆盖。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overrides {
    #[serde(default)]
    pub items: HashMap<String, ItemOverride>,
}

fn trimmed_or_none(value: &str) -> Option<String> {
    let t = value.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

/// 清洗别名列表：去首尾空白、去空、去重（保持顺序）。
pub fn clean_aliases(aliases: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for alias in aliases {
        if let Some(t) = trimmed_or_none(alias) {
            if !out.iter().any(|existing| existing.eq_ignore_ascii_case(&t)) {
                out.push(t);
            }
        }
    }
    out
}

/// 把用户覆盖合并到扫描得到的条目上（不修改 `enabled_default`）。
pub fn apply(raw: &Item, ov: Option<&ItemOverride>) -> Item {
    let mut item = raw.clone();
    if let Some(ov) = ov {
        if let Some(zh) = &ov.zh {
            item.names.zh = trimmed_or_none(zh);
        }
        if let Some(en) = &ov.en {
            item.names.en = trimmed_or_none(en);
        }
        if let Some(aliases) = &ov.aliases {
            item.names.aliases = clean_aliases(aliases);
        }
    }
    // 防御：若合并后中英文名都为空（理论上被命令校验阻止），回退到原始名
    if item.names.zh.is_none() && item.names.en.is_none() {
        item.names = ItemNames {
            original: raw.names.original.clone(),
            zh: if raw.names.zh.is_some() {
                raw.names.zh.clone()
            } else {
                None
            },
            en: if raw.names.zh.is_none() {
                raw.names.en.clone()
            } else {
                None
            },
            aliases: item.names.aliases.clone(),
        };
    }
    item
}

/// 条目的最终启用状态。
pub fn effective_enabled(raw: &Item, ov: Option<&ItemOverride>) -> bool {
    ov.and_then(|o| o.enabled).unwrap_or(raw.enabled_default)
}

/// 规范化后的名称输入：`(zh, en, aliases)`，`zh`/`en` 为 `None` 表示对应名称为空（显式清空）。
pub type NormalizedNames = (Option<String>, Option<String>, Vec<String>);

/// 校验并规范化 `update_item_names` 的输入。
pub fn normalize_names_input(
    zh: &str,
    en: &str,
    aliases: &[String],
) -> Result<NormalizedNames, String> {
    let zh_norm = trimmed_or_none(zh);
    let en_norm = trimmed_or_none(en);
    if zh_norm.is_none() && en_norm.is_none() {
        return Err("ERR_NAME_EMPTY: 中文名和英文名至少填写一个".to_string());
    }
    Ok((zh_norm, en_norm, clean_aliases(aliases)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use riffle_core::{ItemKind, ItemNames};

    fn raw_item() -> Item {
        Item {
            id: "itm_1".into(),
            kind: ItemKind::Shortcut,
            source_id: "start-menu-user".into(),
            target: "C:\\a.lnk".into(),
            location: "C:\\a.lnk".into(),
            args: None,
            working_dir: None,
            icon_key: String::new(),
            names: ItemNames {
                original: "微信".into(),
                zh: Some("微信".into()),
                en: None,
                aliases: vec!["wx".into()],
            },
            enabled_default: true,
            file_size: None,
            modified: None,
        }
    }

    #[test]
    fn apply_without_override_is_identity() {
        let raw = raw_item();
        assert_eq!(apply(&raw, None), raw);
        assert!(effective_enabled(&raw, None));
    }

    #[test]
    fn apply_overrides_fields() {
        let raw = raw_item();
        let ov = ItemOverride {
            zh: Some(" 微信电脑版 ".into()),
            en: Some("WeChat Desktop".into()),
            aliases: Some(vec![" wx ".into(), "wechat".into(), "".into(), "WX".into()]),
            enabled: Some(false),
        };
        let merged = apply(&raw, Some(&ov));
        assert_eq!(merged.names.zh.as_deref(), Some("微信电脑版"));
        assert_eq!(merged.names.en.as_deref(), Some("WeChat Desktop"));
        assert_eq!(merged.names.aliases, vec!["wx", "wechat"]);
        assert!(!effective_enabled(&raw, Some(&ov)));
        // 原始条目不被修改
        assert_eq!(raw.names.zh.as_deref(), Some("微信"));
    }

    #[test]
    fn explicit_empty_clears_name_and_falls_back_if_both_empty() {
        let raw = raw_item();
        // 显式清空中文名、保留英文名
        let ov = ItemOverride {
            zh: Some("".into()),
            en: Some("WeChat".into()),
            ..Default::default()
        };
        let merged = apply(&raw, Some(&ov));
        assert_eq!(merged.names.zh, None);
        assert_eq!(merged.names.en.as_deref(), Some("WeChat"));

        // 两个都清空：回退到原始名，不会产生非法条目
        let ov = ItemOverride {
            zh: Some("".into()),
            en: Some("".into()),
            ..Default::default()
        };
        let merged = apply(&raw, Some(&ov));
        assert!(merged.names.is_valid());
        assert_eq!(merged.names.zh.as_deref(), Some("微信"));
    }

    #[test]
    fn name_input_requires_at_least_one_name() {
        assert!(normalize_names_input("", "  ", &[]).is_err());
        let (zh, en, aliases) =
            normalize_names_input(" 网易云音乐 ", "", &[" wyy ".into(), "wyy".into()]).unwrap();
        assert_eq!(zh.as_deref(), Some("网易云音乐"));
        assert_eq!(en, None);
        assert_eq!(aliases, vec!["wyy"]);
    }
}
