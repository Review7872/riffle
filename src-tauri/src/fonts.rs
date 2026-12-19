//! 字体导入、复制、解析与读取（架构书 §13.5）。
//!
//! - 支持 `.ttf` / `.otf` / `.ttc`，用 `ttf-parser` 校验并读取字体族名
//! - 导入的字体文件复制到数据目录 `fonts/`，元数据保存在 `fonts.json`
//! - 前端通过 [`font_data_url`] 取得 data URL 后用 CSS `@font-face` 注册
//! - 中文缺字时由前端字体栈自动回退到系统中文字体

use crate::storage::Storage;
use crate::util::{absolute_clean_path, clean_path, sha256_hex_bytes};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const FONTS_FILE: &str = "fonts.json";

/// 已导入的字体信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontInfo {
    /// 字体 ID，形如 `font_ab12cd34ef56`。
    pub id: String,
    /// 从字体元数据读取的字体族名（读取失败时退回文件名）。
    pub family: String,
    /// 展示名称（通常等于 family）。
    pub display_name: String,
    /// 存放在 `fonts/` 目录下的文件名。
    pub stored_file: String,
    /// 扩展名：`ttf` / `otf` / `ttc`。
    pub format: String,
    /// 文件大小（字节）。
    pub size: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct FontStore {
    #[serde(default)]
    fonts: Vec<FontInfo>,
}

fn load_store(storage: &Storage) -> FontStore {
    storage
        .read_json::<FontStore>(FONTS_FILE)
        .unwrap_or_default()
}

fn save_store(storage: &Storage, store: &FontStore) -> Result<(), String> {
    storage.write_json(FONTS_FILE, store)
}

/// 检查字体数据是否可解析并尽量读取字体族名。
///
/// 返回 `Err(())` 表示不是可解析的 TTF/OTF/TTC 字体。
fn inspect_font(data: &[u8]) -> Result<Option<String>, ()> {
    let face_count = ttf_parser::fonts_in_collection(data).unwrap_or(1).max(1);
    let mut any_parsed = false;
    let mut family: Option<String> = None;

    for index in 0..face_count {
        let Ok(face) = ttf_parser::Face::parse(data, index) else {
            continue;
        };
        any_parsed = true;
        if family.is_none() {
            for name in face.names() {
                if name.name_id == ttf_parser::name_id::FAMILY {
                    if let Some(text) = name.to_string() {
                        let trimmed = text.trim();
                        if !trimmed.is_empty() {
                            family = Some(trimmed.to_string());
                            break;
                        }
                    }
                }
            }
        }
    }

    if any_parsed {
        Ok(family)
    } else {
        Err(())
    }
}

fn mime_for_format(format: &str) -> &'static str {
    match format {
        "otf" => "font/otf",
        "ttc" => "font/collection",
        _ => "font/ttf",
    }
}

/// 列出所有已导入且文件仍存在的字体。
pub fn list_fonts(storage: &Storage) -> Vec<FontInfo> {
    let dir = storage.fonts_dir();
    load_store(storage)
        .fonts
        .into_iter()
        .filter(|f| dir.join(&f.stored_file).is_file())
        .collect()
}

/// 导入字体文件并复制到数据目录；相同内容的字体只保留一份。
pub fn import_font(storage: &Storage, path: &str) -> Result<FontInfo, String> {
    let abs = absolute_clean_path(path);
    let path_str = clean_path(&abs);
    let meta = fs::metadata(&abs).map_err(|_| "ERR_FONT_NOT_FOUND: 字体文件不存在".to_string())?;
    if !meta.is_file() {
        return Err("ERR_FONT_NOT_FOUND: 所选路径不是文件".to_string());
    }

    let ext = Path::new(&path_str)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "ttf" | "otf" | "ttc") {
        return Err("ERR_FONT_FORMAT: 仅支持 .ttf / .otf / .ttc 字体文件".to_string());
    }

    let bytes = fs::read(&abs).map_err(|e| format!("ERR_FONT_READ: 读取字体文件失败：{e}"))?;
    if bytes.is_empty() {
        return Err("ERR_FONT_INVALID: 字体文件为空".to_string());
    }

    let family = inspect_font(&bytes).map_err(|_| {
        "ERR_FONT_INVALID: 无法解析字体文件，文件可能已损坏或不是有效字体".to_string()
    })?;

    let id = format!("font_{}", &sha256_hex_bytes(&bytes)[..12]);
    let mut store = load_store(storage);
    if let Some(existing) = store.fonts.iter().find(|f| f.id == id).cloned() {
        if storage.fonts_dir().join(&existing.stored_file).is_file() {
            return Ok(existing);
        }
    }

    let fallback_name = Path::new(&path_str)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Custom Font")
        .to_string();
    let family = family
        .filter(|f| !f.trim().is_empty())
        .unwrap_or_else(|| fallback_name.clone());
    let stored_file = format!("{id}.{ext}");

    let fonts_dir = storage.fonts_dir();
    fs::create_dir_all(&fonts_dir).map_err(|e| format!("ERR_FONT_WRITE: 创建字体目录失败：{e}"))?;
    let dest = fonts_dir.join(&stored_file);
    let tmp = fonts_dir.join(format!("{stored_file}.tmp{}", std::process::id()));
    fs::write(&tmp, &bytes).map_err(|e| format!("ERR_FONT_WRITE: 写入字体文件失败：{e}"))?;
    if let Err(e) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("ERR_FONT_WRITE: 保存字体文件失败：{e}"));
    }

    let info = FontInfo {
        id: id.clone(),
        display_name: family.clone(),
        family,
        stored_file,
        format: ext,
        size: bytes.len() as u64,
    };
    // 同 ID 的旧记录先移除（文件丢失后重新导入同一字体的情况）
    store.fonts.retain(|f| f.id != id);
    store.fonts.push(info.clone());
    save_store(storage, &store)?;
    Ok(info)
}

/// 删除已导入的字体（同时删除复制的字体文件）。
pub fn remove_font(storage: &Storage, id: &str) -> Result<(), String> {
    let mut store = load_store(storage);
    let Some(pos) = store.fonts.iter().position(|f| f.id == id) else {
        return Err("ERR_FONT_NOT_FOUND: 字体不存在".to_string());
    };
    let removed = store.fonts.remove(pos);
    let _ = fs::remove_file(storage.fonts_dir().join(&removed.stored_file));
    save_store(storage, &store)
}

/// 读取字体文件并编码为 `data:` URL，供前端 `@font-face` 使用。
pub fn font_data_url(storage: &Storage, id: &str) -> Result<String, String> {
    let store = load_store(storage);
    let info = store
        .fonts
        .iter()
        .find(|f| f.id == id)
        .ok_or_else(|| "ERR_FONT_NOT_FOUND: 字体不存在".to_string())?;
    let bytes = fs::read(storage.fonts_dir().join(&info.stored_file))
        .map_err(|e| format!("ERR_FONT_READ: 读取字体文件失败：{e}"))?;
    Ok(format!(
        "data:{};base64,{}",
        mime_for_format(&info.format),
        STANDARD.encode(bytes)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find_system_font() -> Option<std::path::PathBuf> {
        for name in [
            "msyh.ttc",
            "segoeui.ttf",
            "arial.ttf",
            "simsun.ttc",
            "consola.ttf",
        ] {
            let p = Path::new(r"C:\Windows\Fonts").join(name);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }

    #[test]
    fn rejects_bad_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().to_path_buf());
        assert!(import_font(&storage, r"C:\definitely\missing\font.ttf")
            .unwrap_err()
            .starts_with("ERR_FONT_NOT_FOUND"));

        let bad_ext = dir.path().join("note.txt");
        fs::write(&bad_ext, b"hello").unwrap();
        assert!(import_font(&storage, &bad_ext.to_string_lossy())
            .unwrap_err()
            .starts_with("ERR_FONT_FORMAT"));

        let fake = dir.path().join("fake.ttf");
        fs::write(&fake, b"not a real font").unwrap();
        assert!(import_font(&storage, &fake.to_string_lossy())
            .unwrap_err()
            .starts_with("ERR_FONT_INVALID"));
        assert!(remove_font(&storage, "font_nope")
            .unwrap_err()
            .starts_with("ERR_FONT_NOT_FOUND"));
    }

    #[test]
    fn import_list_read_and_remove_system_font() {
        let Some(font_path) = find_system_font() else {
            return; // 没有可用系统字体的环境跳过
        };
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().to_path_buf());
        let info = import_font(&storage, &font_path.to_string_lossy()).unwrap();
        assert!(info.id.starts_with("font_"));
        assert!(!info.family.trim().is_empty());
        assert!(!info.display_name.trim().is_empty());
        assert!(dir.path().join("fonts").join(&info.stored_file).is_file());
        assert!(dir.path().join("fonts.json").is_file());

        // 幂等：重复导入相同内容返回同一条目
        let again = import_font(&storage, &font_path.to_string_lossy()).unwrap();
        assert_eq!(again.id, info.id);
        assert_eq!(list_fonts(&storage).len(), 1);

        let url = font_data_url(&storage, &info.id).unwrap();
        assert!(url.starts_with("data:font/"));
        assert!(url.contains(";base64,"));

        remove_font(&storage, &info.id).unwrap();
        assert!(list_fonts(&storage).is_empty());
        assert!(!dir.path().join("fonts").join(&info.stored_file).exists());
        assert!(font_data_url(&storage, &info.id).is_err());
    }
}
