//! UWP / Microsoft Store 应用枚举（架构书 §9.2）。
//!
//! 通过 `FOLDERID_AppsFolder`（`shell:AppsFolder`）绑定 `BHID_EnumItems`
//! 枚举全部开始菜单应用；只保留解析名为 AUMID（含 `!` 且不是文件路径）的 UWP 条目，
//! Win32 应用由开始菜单来源负责，避免重复。

use crate::scan::{derive_names, icon_key_for};
use crate::util::{stable_id, ComGuard};
use riffle_core::{Item, ItemKind};
use std::collections::HashSet;
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
    KNOWN_FOLDER_FLAG, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

pub const SRC_UWP: &str = "uwp";

/// 枚举本机 UWP 应用；失败时记录日志并返回空列表，不影响其他来源。
pub fn scan_uwp() -> Vec<Item> {
    let _com = ComGuard::new();
    match unsafe { enumerate_apps() } {
        Ok(items) => items,
        Err(e) => {
            eprintln!("[scan] UWP 枚举失败：{e}");
            Vec::new()
        }
    }
}

unsafe fn enumerate_apps() -> windows::core::Result<Vec<Item>> {
    let apps: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KNOWN_FOLDER_FLAG(0), None)?;
    let enumerator: IEnumShellItems = apps.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;

    let mut items = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    loop {
        let mut batch: [Option<IShellItem>; 1] = [None];
        let mut fetched: u32 = 0;
        if enumerator.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
            break;
        }
        let Some(child) = batch[0].take() else {
            break;
        };

        let Ok(name_pwstr) = child.GetDisplayName(SIGDN_NORMALDISPLAY) else {
            continue;
        };
        let name = name_pwstr.to_string().unwrap_or_default();
        let Ok(parsing_pwstr) = child.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) else {
            continue;
        };
        let parsing = parsing_pwstr.to_string().unwrap_or_default();

        // 只保留 AUMID 形式的条目
        if !parsing.contains('!') || parsing.contains('\\') || parsing.contains('/') {
            continue;
        }
        let aumid = parsing.trim().to_string();
        if aumid.is_empty() || name.trim().is_empty() {
            continue;
        }
        if !seen.insert(aumid.to_lowercase()) {
            continue;
        }

        let original = name.trim().to_string();
        items.push(Item {
            id: stable_id("uwp", &aumid.to_lowercase()),
            kind: ItemKind::Uwp,
            source_id: SRC_UWP.to_string(),
            target: aumid.clone(),
            location: format!("shell:AppsFolder\\{aumid}"),
            args: None,
            working_dir: None,
            icon_key: icon_key_for("uwp", &aumid.to_lowercase()),
            names: derive_names(&original, None),
            enabled_default: true,
            file_size: None,
            modified: None,
        });
    }

    Ok(items)
}
