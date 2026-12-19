//! 文件关联与"可打开文件"判定（架构书 §9.3）。

use crate::util::wide;
use std::collections::HashMap;
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::{AssocQueryStringW, ASSOCF_NONE, ASSOCSTR_EXECUTABLE};

/// 始终可直接启动的扩展名（不依赖系统文件关联）。
pub const ALWAYS_LAUNCHABLE: &[&str] = &[
    ".exe",
    ".lnk",
    ".url",
    ".bat",
    ".cmd",
    ".appref-ms",
    ".msc",
    ".ps1",
];

/// 规范化扩展名（小写、带前导点）。
pub fn extension_of(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e.to_ascii_lowercase()))
        .unwrap_or_default()
}

/// 是否属于始终可启动的扩展名。
pub fn is_always_launchable(ext: &str) -> bool {
    ALWAYS_LAUNCHABLE.contains(&ext)
}

/// 查询系统是否为该扩展名注册了打开方式（`AssocQueryStringW(ASSOCSTR_EXECUTABLE)`）。
pub fn has_association(ext: &str) -> bool {
    if ext.is_empty() {
        return false;
    }
    let wide_ext = wide(ext);
    unsafe {
        // 注意：不能使用 ASSOCF_INIT_DEFAULTTOSTAR，它会让任何未知扩展名
        // 回退到"未知文件类型"的默认处理程序，导致所有文件都被判定为可打开。
        let flags = ASSOCF_NONE;
        let mut size: u32 = 0;
        let _ = AssocQueryStringW(
            flags,
            ASSOCSTR_EXECUTABLE,
            PCWSTR(wide_ext.as_ptr()),
            PCWSTR::null(),
            None,
            &mut size,
        );
        if size == 0 {
            return false;
        }
        let mut buf = vec![0u16; size as usize];
        let hr = AssocQueryStringW(
            flags,
            ASSOCSTR_EXECUTABLE,
            PCWSTR(wide_ext.as_ptr()),
            PCWSTR::null(),
            Some(windows::core::PWSTR(buf.as_mut_ptr())),
            &mut size,
        );
        // 必须严格为 S_OK；未知扩展名虽然返回 S_OK，但解析结果是"打开方式"程序
        if hr.0 != 0 || size <= 1 {
            return false;
        }
        let exe = crate::util::from_wide_ptr(buf.as_ptr()).to_lowercase();
        !(exe.ends_with("openwith.exe") || exe.is_empty())
    }
}

/// 按扩展名缓存的关联查询结果，避免大目录扫描时重复调用系统 API。
#[derive(Default)]
pub struct ExtCache {
    map: HashMap<String, bool>,
}

impl ExtCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 该扩展名是否可打开（始终可启动集合或存在关联程序）。
    pub fn is_openable(&mut self, ext: &str) -> bool {
        if ext.is_empty() {
            return false;
        }
        if is_always_launchable(ext) {
            return true;
        }
        if let Some(v) = self.map.get(ext) {
            return *v;
        }
        let v = has_association(ext);
        self.map.insert(ext.to_string(), v);
        v
    }
}

/// 单个文件是否可启动。
pub fn is_launchable_file(path: &str) -> bool {
    let ext = extension_of(path);
    ExtCache::new().is_openable(&ext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_launchable_extensions() {
        assert!(is_always_launchable(".exe"));
        assert!(is_always_launchable(".cmd"));
        assert!(!is_always_launchable(".mp3"));
        assert_eq!(extension_of(r"C:\Music\Song.MP3"), ".mp3");
        assert_eq!(extension_of("noext"), "");
    }

    #[test]
    fn unknown_extensions_are_not_openable() {
        assert!(!has_association(".riffle-nonsense-ext"));
        // 本机常见类型：.txt 与 .mp3 通常已有打开方式
        let _ = has_association(".txt");
        let _ = has_association(".mp3");
    }

    #[test]
    fn cache_returns_consistent_results() {
        let mut cache = ExtCache::new();
        assert!(cache.is_openable(".cmd"));
        let a = cache.is_openable(".mp3");
        let b = cache.is_openable(".mp3");
        assert_eq!(a, b);
        assert!(!cache.is_openable(""));
    }
}
