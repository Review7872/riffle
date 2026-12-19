//! 手动源扫描：单个文件与文件夹（架构书 §9.3）。
//!
//! 文件才是首要目的：单文件直接成为一个条目；文件夹递归扫描所有 Windows 能打开的文件，
//! 并在添加前通过 [`preview_folder`] 做 255 数量守卫（数到第 256 个即停）。

use crate::scan::associations::{extension_of, ExtCache};
use crate::scan::shortcut::read_version_strings;
use crate::scan::{derive_names, icon_key_for, FOLDER_PREVIEW_LIMIT};
use crate::util::{absolute_clean_path, clean_path, mtime_secs, path_key, stable_id, wide};
use riffle_core::{Item, ItemKind, ManualSource, ManualSourceKind};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    GetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, INVALID_FILE_ATTRIBUTES,
};

/// `preview_folder` 的返回值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PreviewResult {
    /// 可打开文件数量；`overflow == true` 时固定为 256（表示超过 255）。
    pub count: usize,
    /// 可打开文件数是否超过 255。
    pub overflow: bool,
}

/// 是否为隐藏或系统文件 / 目录。
pub fn is_hidden_or_system(path: &Path) -> bool {
    let w = wide(&clean_path(path));
    let attrs = unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return false;
    }
    (attrs & FILE_ATTRIBUTE_HIDDEN.0) != 0 || (attrs & FILE_ATTRIBUTE_SYSTEM.0) != 0
}

fn matches_filter(ext: &str, include: &[String], exclude: &[String]) -> bool {
    if !include.is_empty() && !include.iter().any(|e| e == ext) {
        return false;
    }
    if exclude.iter().any(|e| e == ext) {
        return false;
    }
    true
}

/// 遍历目录下的候选文件，`on_file` 返回 `false` 时提前结束。
fn visit_files(
    root: &Path,
    recursive: bool,
    include: &[String],
    exclude: &[String],
    cache: &mut ExtCache,
    on_file: &mut dyn FnMut(&Path) -> bool,
) {
    let max_depth = if recursive { usize::MAX } else { 1 };
    let walker = WalkDir::new(root)
        .min_depth(1)
        .max_depth(max_depth)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !is_hidden_or_system(e.path()));

    for entry in walker.filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let ext = extension_of(&clean_path(path));
        if ext.is_empty() || !matches_filter(&ext, include, exclude) {
            continue;
        }
        if !cache.is_openable(&ext) {
            continue;
        }
        if !on_file(path) {
            break;
        }
    }
}

/// 文件夹预扫描：统计可打开文件数量，数到第 256 个立即停止并标记 `overflow`。
pub fn preview_folder(path: &str, recursive: bool) -> Result<PreviewResult, String> {
    let root = absolute_clean_path(path);
    let meta = fs::metadata(&root).map_err(|_| "ERR_PATH_NOT_FOUND: 文件夹不存在".to_string())?;
    if !meta.is_dir() {
        return Err("ERR_NOT_A_FOLDER: 所选路径不是文件夹".to_string());
    }

    let mut cache = ExtCache::new();
    let mut count = 0usize;
    let mut overflow = false;
    visit_files(&root, recursive, &[], &[], &mut cache, &mut |_| {
        count += 1;
        if count >= FOLDER_PREVIEW_LIMIT {
            overflow = true;
            return false;
        }
        true
    });

    Ok(PreviewResult { count, overflow })
}

/// 由单个文件生成条目。
pub fn item_from_file(path: &Path, source_id: &str) -> Option<Item> {
    let path_str = clean_path(path);
    let ext = extension_of(&path_str);
    let kind = if ext == ".exe" {
        ItemKind::Executable
    } else {
        ItemKind::File
    };
    let original = path
        .file_stem()
        .map(|s| s.to_string_lossy().trim().to_string())
        .unwrap_or_default();
    let version = if kind == ItemKind::Executable {
        read_version_strings(&path_str)
    } else {
        None
    };
    let meta = fs::metadata(path).ok();
    let key = path_key(&path_str);

    Some(Item {
        id: stable_id("file", &key),
        kind,
        source_id: source_id.to_string(),
        target: path_str.clone(),
        location: path_str,
        args: None,
        working_dir: None,
        icon_key: icon_key_for("file", &key),
        names: derive_names(&original, version.as_ref()),
        enabled_default: true,
        file_size: meta.as_ref().map(|m| m.len()),
        modified: mtime_secs(path),
    })
}

/// 扫描一个手动源，返回条目列表（不合并用户覆盖）。
pub fn scan_manual(src: &ManualSource) -> Vec<Item> {
    let path = PathBuf::from(&src.path);
    match src.kind {
        ManualSourceKind::File => {
            let meta = match fs::metadata(&path) {
                Ok(m) if m.is_file() => m,
                _ => return Vec::new(),
            };
            let _ = meta;
            let mut cache = ExtCache::new();
            let launchable = cache.is_openable(&extension_of(&src.path));
            if !launchable {
                return Vec::new();
            }
            item_from_file(&path, &src.id).into_iter().collect()
        }
        ManualSourceKind::Folder => {
            if !path.is_dir() {
                return Vec::new();
            }
            let mut cache = ExtCache::new();
            let mut items = Vec::new();
            visit_files(
                &path,
                src.recursive,
                &src.include_ext,
                &src.exclude_ext,
                &mut cache,
                &mut |file| {
                    if let Some(item) = item_from_file(file, &src.id) {
                        items.push(item);
                    }
                    true
                },
            );
            items
        }
    }
}

/// 手动源指纹：
/// - 单文件：`file:<mtime>:<size>`
/// - 文件夹：`tree:<哈希>`，对目录下全部候选文件的（路径, mtime, size）排序后哈希
///
/// Windows 的目录 mtime 更新可能延迟，因此文件夹不能只看目录时间戳；
/// 轻量遍历一次元数据比完整扫描（构造条目 + 拼音索引）便宜得多，且能感知子目录变化。
pub fn manual_fingerprint(src: &ManualSource) -> String {
    let path = Path::new(&src.path);
    match src.kind {
        ManualSourceKind::File => match fs::metadata(path) {
            Ok(m) => format!("file:{}:{}", mtime_secs(path).unwrap_or(0), m.len()),
            Err(_) => "missing".to_string(),
        },
        ManualSourceKind::Folder => {
            if !path.is_dir() {
                return "missing".to_string();
            }
            let mut cache = ExtCache::new();
            let mut entries: Vec<(String, i64, u64)> = Vec::new();
            visit_files(
                path,
                src.recursive,
                &src.include_ext,
                &src.exclude_ext,
                &mut cache,
                &mut |file| {
                    if let Ok(meta) = fs::metadata(file) {
                        entries.push((
                            path_key(&clean_path(file)),
                            mtime_secs(file).unwrap_or(0),
                            meta.len(),
                        ));
                    }
                    true
                },
            );
            entries.sort();
            let mut joined = String::with_capacity(entries.len() * 64);
            for (key, mtime, size) in entries {
                use std::fmt::Write;
                let _ = writeln!(&mut joined, "{key}|{mtime}|{size}");
            }
            format!("tree:{}", crate::util::sha256_hex(&joined))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_counts_and_stops_at_256() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..300 {
            fs::write(dir.path().join(format!("f{i}.cmd")), b"@echo off").unwrap();
        }
        let res = preview_folder(&dir.path().to_string_lossy(), true).unwrap();
        assert!(res.overflow);
        assert_eq!(res.count, 256);

        let small = tempfile::tempdir().unwrap();
        for i in 0..3 {
            fs::write(small.path().join(format!("f{i}.cmd")), b"@echo off").unwrap();
        }
        let res = preview_folder(&small.path().to_string_lossy(), true).unwrap();
        assert!(!res.overflow);
        assert_eq!(res.count, 3);
    }

    #[test]
    fn preview_exactly_255_is_not_overflow() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..255 {
            fs::write(dir.path().join(format!("f{i}.cmd")), b"@echo off").unwrap();
        }
        let res = preview_folder(&dir.path().to_string_lossy(), true).unwrap();
        assert!(!res.overflow);
        assert_eq!(res.count, 255);
    }

    #[test]
    fn preview_respects_recursive_flag() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.cmd"), b"x").unwrap();
        fs::write(dir.path().join("b.cmd"), b"x").unwrap();
        let sub = dir.path().join("sub");
        fs::create_dir(&sub).unwrap();
        for i in 0..3 {
            fs::write(sub.join(format!("c{i}.cmd")), b"x").unwrap();
        }
        let path = dir.path().to_string_lossy().to_string();
        assert_eq!(preview_folder(&path, false).unwrap().count, 2);
        assert_eq!(preview_folder(&path, true).unwrap().count, 5);
    }

    #[test]
    fn unknown_extensions_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.cmd"), b"x").unwrap();
        // 没有关联的随机扩展名不应计入
        fs::write(dir.path().join("b.riffle-nonsense-ext"), b"x").unwrap();
        let res = preview_folder(&dir.path().to_string_lossy(), true).unwrap();
        assert_eq!(res.count, 1);
    }

    #[test]
    fn folder_scan_applies_ext_filters() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.cmd"), b"x").unwrap();
        fs::write(dir.path().join("b.bat"), b"x").unwrap();
        let src = ManualSource {
            id: "manual:t".into(),
            kind: ManualSourceKind::Folder,
            path: dir.path().to_string_lossy().to_string(),
            label: "t".into(),
            enabled: true,
            recursive: true,
            include_ext: vec![".cmd".into()],
            exclude_ext: vec![],
        };
        let items = scan_manual(&src);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].names.original, "a");

        let src2 = ManualSource {
            exclude_ext: vec![".cmd".into()],
            include_ext: vec![],
            ..src.clone()
        };
        let items = scan_manual(&src2);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].names.original, "b");
    }

    #[test]
    fn preview_missing_path_is_error() {
        let err = preview_folder(r"C:\this\path\should\not\exist\riffle", true).unwrap_err();
        assert!(err.starts_with("ERR_PATH_NOT_FOUND"));
    }
}
