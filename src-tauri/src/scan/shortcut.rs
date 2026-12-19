//! `.lnk` 快捷方式解析与可执行文件版本信息读取。

use crate::util::{from_wide_ptr, wide, ComGuard};
use std::ffi::c_void;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Com::{
    CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};

/// `.lnk` 解析结果。
#[derive(Debug, Clone, Default)]
pub struct LnkInfo {
    /// 目标路径（未展开环境变量）。
    pub target: String,
    /// 命令行参数。
    pub args: String,
    /// 工作目录。
    pub working_dir: String,
}

/// 解析 `.lnk` 文件；失败返回 `None`。
pub fn resolve_lnk(path: &str) -> Option<LnkInfo> {
    let _com = ComGuard::new();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        let wide_path = wide(path);
        persist.Load(PCWSTR(wide_path.as_ptr()), STGM_READ).ok()?;

        let mut target_buf = vec![0u16; 4096];
        link.GetPath(&mut target_buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
        let target = from_wide_ptr(target_buf.as_ptr());

        let mut args_buf = vec![0u16; 4096];
        let args = if link.GetArguments(&mut args_buf).is_ok() {
            from_wide_ptr(args_buf.as_ptr())
        } else {
            String::new()
        };

        let mut dir_buf = vec![0u16; 2048];
        let working_dir = if link.GetWorkingDirectory(&mut dir_buf).is_ok() {
            from_wide_ptr(dir_buf.as_ptr())
        } else {
            String::new()
        };

        Some(LnkInfo {
            target,
            args,
            working_dir,
        })
    }
}

/// 从可执行文件版本信息中提取的字符串。
#[derive(Debug, Clone, Default)]
pub struct VersionStrings {
    pub file_description: Option<String>,
    pub product_name: Option<String>,
}

fn query_string(data: &[u8], name: &str) -> Option<String> {
    let sub = wide(name);
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len: u32 = 0;
    unsafe {
        if !VerQueryValueW(
            data.as_ptr() as *const c_void,
            PCWSTR(sub.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
        {
            return None;
        }
        if ptr.is_null() || len == 0 {
            return None;
        }
        let slice = std::slice::from_raw_parts(ptr as *const u16, len as usize);
        let s = String::from_utf16_lossy(slice);
        let s = s.trim_end_matches('\0').trim();
        if s.is_empty() {
            None
        } else {
            Some(s.to_string())
        }
    }
}

/// 读取 PE 文件的版本信息字符串（FileDescription / ProductName）。
///
/// 不是 PE 文件、没有版本资源或读取失败时返回 `None`。
pub fn read_version_strings(path: &str) -> Option<VersionStrings> {
    let wide_path = wide(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide_path.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(
            PCWSTR(wide_path.as_ptr()),
            None,
            size,
            data.as_mut_ptr() as *mut c_void,
        )
        .ok()?;

        // 查 \VarFileInfo\Translation 获取第一组 (语言, 代码页)
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len: u32 = 0;
        let sub = wide("\\VarFileInfo\\Translation");
        if !VerQueryValueW(
            data.as_ptr() as *const c_void,
            PCWSTR(sub.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            || ptr.is_null()
            || len < 4
        {
            return None;
        }
        let lang = *(ptr as *const u16);
        let codepage = *((ptr as *const u16).add(1));

        let get = |field: &str| -> Option<String> {
            let key = format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\{field}");
            query_string(&data, &key)
        };

        let strings = VersionStrings {
            file_description: get("FileDescription"),
            product_name: get("ProductName"),
        };
        if strings.file_description.is_none() && strings.product_name.is_none() {
            None
        } else {
            Some(strings)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_version_info_of_notepad() {
        let path = r"C:\Windows\System32\notepad.exe";
        if std::path::Path::new(path).exists() {
            let info = read_version_strings(path);
            // 现代 Windows 的记事本至少应有版本资源之一
            assert!(info.is_some(), "expected version info for notepad.exe");
        }
    }

    #[test]
    fn non_pe_file_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, b"hello").unwrap();
        assert!(read_version_strings(&file.to_string_lossy()).is_none());
    }
}
