//! 图标提取与 PNG 缓存（架构书 §10）。
//!
//! 使用 `IShellItemImageFactory::GetImage(SIIGBF_ICONONLY)` 从 Shell 获取图标位图
//! （对快捷方式、exe、普通文件、UWP 的 `shell:AppsFolder\<AUMID>` 一视同仁），
//! 转换为 RGBA 后编码为 PNG，按 `item.icon_key` 缓存到数据目录 `icons/` 下。

use crate::util::{clean_path, sha256_hex, wide, ComGuard};
use riffle_core::{Item, ItemKind};
use std::ffi::c_void;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Shell::{
    IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
};

/// 提取图标的尺寸（像素）。
const ICON_SIZE: i32 = 48;

fn icon_file_path(item: &Item, icons_dir: &Path) -> PathBuf {
    let key = if item.icon_key.is_empty() {
        let hex = sha256_hex(&format!("icon:{}:{}", item.target, item.location));
        hex[..16].to_string()
    } else {
        item.icon_key.clone()
    };
    icons_dir.join(format!("{key}.png"))
}

/// 读取图标 PNG：命中缓存直接返回，否则提取并写入缓存。
pub fn get_icon_png(item: &Item, icons_dir: &Path) -> Result<Vec<u8>, String> {
    let file = icon_file_path(item, icons_dir);
    if let Ok(bytes) = fs::read(&file) {
        if !bytes.is_empty() {
            return Ok(bytes);
        }
    }

    let png = extract_icon_png(item)?;
    if let Err(e) = fs::create_dir_all(icons_dir) {
        eprintln!("[icons] 创建图标缓存目录失败：{e}");
        return Ok(png);
    }
    let tmp = file.with_file_name(format!(
        "{}.tmp{}",
        file.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("icon.png"),
        std::process::id()
    ));
    let written = fs::write(&tmp, &png).and_then(|_| fs::rename(&tmp, &file));
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        eprintln!("[icons] 写入图标缓存失败：{e}");
    }
    Ok(png)
}

/// 构造 Shell 解析名：UWP 使用 `shell:AppsFolder\<AUMID>`，其余使用文件路径。
fn parsing_name_for(item: &Item) -> String {
    match item.kind {
        ItemKind::Uwp => format!("shell:AppsFolder\\{}", item.target),
        _ => {
            let p = if item.target.trim().is_empty() {
                &item.location
            } else {
                &item.target
            };
            if p.starts_with("shell:") {
                p.clone()
            } else {
                clean_path(Path::new(p))
            }
        }
    }
}

fn extract_icon_png(item: &Item) -> Result<Vec<u8>, String> {
    let _com = ComGuard::new();
    let parsing_name = parsing_name_for(item);
    let w = wide(&parsing_name);

    let hbitmap: HBITMAP = unsafe {
        let shell_item: IShellItem =
            SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None::<&IBindCtx>)
                .map_err(|e| format!("ERR_ICON: 无法解析图标来源「{parsing_name}」：{e}"))?;
        let factory: IShellItemImageFactory = shell_item
            .cast()
            .map_err(|e| format!("ERR_ICON: 无法获取图标工厂：{e}"))?;
        factory
            .GetImage(
                SIZE {
                    cx: ICON_SIZE,
                    cy: ICON_SIZE,
                },
                SIIGBF_ICONONLY,
            )
            .map_err(|e| format!("ERR_ICON: 提取图标失败：{e}"))?
    };

    let result = hbitmap_to_png(hbitmap);
    unsafe {
        let _ = DeleteObject(HGDIOBJ(hbitmap.0));
    }
    result
}

fn hbitmap_to_png(hbitmap: HBITMAP) -> Result<Vec<u8>, String> {
    if hbitmap.0.is_null() {
        return Err("ERR_ICON: 图标位图为空".to_string());
    }
    unsafe {
        let mut bmp: BITMAP = std::mem::zeroed();
        let got = GetObjectW(
            HGDIOBJ(hbitmap.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut BITMAP as *mut c_void),
        );
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            return Err("ERR_ICON: 无法读取图标位图信息".to_string());
        }
        let width = bmp.bmWidth as u32;
        let height = bmp.bmHeight as u32;

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: bmp.bmWidth,
            biHeight: -bmp.bmHeight, // 负数表示自上而下
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };

        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return Err("ERR_ICON: 创建兼容 DC 失败".to_string());
        }
        let mut buffer = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = GetDIBits(
            dc,
            hbitmap,
            0,
            height,
            Some(buffer.as_mut_ptr() as *mut c_void),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if lines == 0 {
            return Err("ERR_ICON: GetDIBits 失败".to_string());
        }

        // BGRA -> RGBA，并检查 alpha 通道
        let mut has_alpha = false;
        for px in buffer.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            if px[3] != 0 {
                has_alpha = true;
            }
        }
        if !has_alpha {
            for px in buffer.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }

        encode_png(width, height, &buffer)
    }
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    use image::codecs::png::PngEncoder;
    use image::{ExtendedColorType, ImageEncoder};

    let mut cursor = Cursor::new(Vec::new());
    PngEncoder::new(&mut cursor)
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|e| format!("ERR_ICON: PNG 编码失败：{e}"))?;
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use riffle_core::{Item, ItemKind, ItemNames};

    fn exe_item(target: &str) -> Item {
        Item {
            id: "itm_icon_test".into(),
            kind: ItemKind::Executable,
            source_id: "manual:test".into(),
            target: target.into(),
            location: target.into(),
            args: None,
            working_dir: None,
            icon_key: "testicon".into(),
            names: ItemNames {
                original: "Notepad".into(),
                zh: None,
                en: Some("Notepad".into()),
                aliases: vec![],
            },
            enabled_default: true,
            file_size: None,
            modified: None,
        }
    }

    #[test]
    fn extracts_png_and_hits_cache() {
        let exe = r"C:\Windows\System32\notepad.exe";
        if !Path::new(exe).exists() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let item = exe_item(exe);
        let png = get_icon_png(&item, dir.path()).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(dir.path().join("testicon.png").exists());
        // 第二次命中缓存
        let cached = get_icon_png(&item, dir.path()).unwrap();
        assert_eq!(cached, png);
    }

    #[test]
    fn missing_source_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let item = exe_item(r"C:\Windows\System32\definitely-not-here-riffle.exe");
        assert!(get_icon_png(&item, dir.path()).is_err());
    }
}
