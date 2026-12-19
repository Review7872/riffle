//! 开始菜单与桌面快捷方式扫描（架构书 §9.2）。

use crate::scan::associations::extension_of;
use crate::scan::shortcut::{read_version_strings, resolve_lnk};
use crate::scan::{derive_names, icon_key_for, is_filtered_default_name};
use crate::util::{clean_path, known_folder_path, mtime_secs, non_empty, path_key, stable_id};
use riffle_core::{Item, ItemKind};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_PublicDesktop,
};

pub const SRC_START_MENU_USER: &str = "start-menu-user";
pub const SRC_START_MENU_SYSTEM: &str = "start-menu-system";
pub const SRC_DESKTOP: &str = "desktop";

/// 各内置快捷方式来源对应的根目录。
pub fn roots_for(source_id: &str) -> Vec<PathBuf> {
    match source_id {
        SRC_START_MENU_USER => known_folder_path(&FOLDERID_Programs).into_iter().collect(),
        SRC_START_MENU_SYSTEM => known_folder_path(&FOLDERID_CommonPrograms)
            .into_iter()
            .collect(),
        SRC_DESKTOP => [
            known_folder_path(&FOLDERID_Desktop),
            known_folder_path(&FOLDERID_PublicDesktop),
        ]
        .into_iter()
        .flatten()
        .collect(),
        _ => Vec::new(),
    }
}

/// 轻量指纹：根目录的修改时间。
pub fn fingerprint(source_id: &str) -> String {
    let roots = roots_for(source_id);
    if roots.is_empty() {
        return "missing".to_string();
    }
    let parts: Vec<String> = roots
        .iter()
        .map(|r| match mtime_secs(r) {
            Some(m) => m.to_string(),
            None => "na".to_string(),
        })
        .collect();
    format!("dir:{}", parts.join(","))
}

/// 扫描某个内置快捷方式来源。
pub fn scan(source_id: &str) -> Vec<Item> {
    let mut items = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();

    for root in roots_for(source_id) {
        if !root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = extension_of(&clean_path(path));
            if ext != ".lnk" && ext != ".url" && ext != ".appref-ms" {
                continue;
            }
            let path_str = clean_path(path);
            if !seen_paths.insert(path_key(&path_str)) {
                continue;
            }
            if let Some(item) = item_from_shortcut(&path_str, &ext, source_id) {
                items.push(item);
            }
        }
    }

    items
}

fn item_from_shortcut(path_str: &str, ext: &str, source_id: &str) -> Option<Item> {
    let path = Path::new(path_str);
    let original = path.file_stem()?.to_string_lossy().trim().to_string();
    if original.is_empty() {
        return None;
    }

    // `.lnk` 需要解析并校验目标存在；`.url` / `.appref-ms` 直接交给 Shell 启动
    let (version, args, working_dir) = if ext == ".lnk" {
        let info = resolve_lnk(path_str)?;
        if info.target.trim().is_empty() {
            return None;
        }
        if !Path::new(&info.target).exists() {
            // 失效快捷方式丢弃
            return None;
        }
        let version = if extension_of(&info.target) == ".exe" {
            read_version_strings(&info.target)
        } else {
            None
        };
        (version, non_empty(&info.args), non_empty(&info.working_dir))
    } else {
        (None, None, None)
    };

    let key = path_key(path_str);
    Some(Item {
        id: stable_id("lnk", &key),
        kind: ItemKind::Shortcut,
        source_id: source_id.to_string(),
        target: path_str.to_string(),
        location: path_str.to_string(),
        args,
        working_dir,
        icon_key: icon_key_for("shortcut", &key),
        names: derive_names(&original, version.as_ref()),
        enabled_default: !is_filtered_default_name(&original),
        file_size: None,
        modified: mtime_secs(path),
    })
}
