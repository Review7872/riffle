//! 通用工具：宽字符串、稳定 ID 哈希、路径规范化、时间与 COM 初始化守卫。

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::PCWSTR;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// 转为以 NUL 结尾的 UTF-16 宽字符串。
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 读取以 NUL 结尾的 UTF-16 指针为 `String`。
///
/// # Safety
/// `ptr` 必须指向有效的 NUL 结尾 UTF-16 字符串。
pub unsafe fn from_wide_ptr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

/// 当前 Unix 时间（秒）。
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// SHA-256 十六进制字符串（小写）。
pub fn sha256_hex(input: &str) -> String {
    sha256_hex_bytes(input.as_bytes())
}

/// 字节数据的 SHA-256 十六进制字符串（小写）。
pub fn sha256_hex_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// 生成稳定条目 ID：`itm_` + 哈希前 16 位十六进制。
pub fn stable_id(prefix: &str, key: &str) -> String {
    let hex = sha256_hex(&format!("{prefix}:{key}"));
    format!("itm_{}", &hex[..16])
}

/// 生成手动源 ID：`manual:` + 哈希前 12 位十六进制。
pub fn manual_source_id(kind: &str, key: &str) -> String {
    let hex = sha256_hex(&format!("{kind}:{}", path_key(key)));
    format!("manual:{}", &hex[..12])
}

/// 路径比较键：统一分隔符、转小写、去掉末尾多余分隔符（保留盘符根）。
pub fn path_key(path: &str) -> String {
    let lower = path.trim().replace('/', "\\").to_lowercase();
    let mut s = lower.as_str();
    while s.len() > 3 && s.ends_with('\\') {
        s = &s[..s.len() - 1];
    }
    s.to_string()
}

/// 清理路径：去掉 Windows 规范化路径可能带上的 `\\?\` 前缀。
pub fn clean_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    s.to_string()
}

/// 把用户输入路径转成清理后的绝对路径（尽量 canonicalize）。
pub fn absolute_clean_path(input: &str) -> PathBuf {
    let raw = PathBuf::from(input.trim().trim_matches('"'));
    let abs = if raw.is_absolute() {
        raw
    } else {
        std::env::current_dir().unwrap_or_default().join(raw)
    };
    match std::fs::canonicalize(&abs) {
        Ok(c) => PathBuf::from(clean_path(&c)),
        Err(_) => abs,
    }
}

/// 是否包含汉字（常用 CJK 统一表意文字区段）。
pub fn contains_han(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c as u32,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2A6DF
        )
    })
}

/// 是否为可读的纯 ASCII 名称（可打印字符，含空格）。
pub fn is_ascii_name(s: &str) -> bool {
    let trimmed = s.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| c.is_ascii() && !c.is_ascii_control())
}

/// 取首个非空、非纯空白的字符串（去首尾空白）。
pub fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

/// 规范化扩展名：小写、带前导点（`mp3` / `.MP3` → `.mp3`）。
pub fn normalize_ext(ext: &str) -> Option<String> {
    let t = ext.trim().trim_start_matches('*').trim_start_matches('.');
    if t.is_empty() {
        None
    } else {
        Some(format!(".{}", t.to_ascii_lowercase()))
    }
}

/// 规范化扩展名列表：去重、保持顺序。
pub fn normalize_ext_list(exts: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for e in exts {
        if let Some(n) = normalize_ext(e) {
            if !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// 查询已知文件夹路径（如 `FOLDERID_Programs`）。
pub fn known_folder_path(folder_id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::SHGetKnownFolderPath;
    use windows::Win32::UI::Shell::KF_FLAG_DEFAULT;
    unsafe {
        let pwstr = SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None).ok()?;
        let s = pwstr.to_string().ok()?;
        CoTaskMemFree(Some(pwstr.0 as *const std::ffi::c_void));
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
}

/// 文件 / 目录的修改时间（Unix 秒）。
pub fn mtime_secs(path: &Path) -> Option<i64> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    modified
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

/// RAII COM 初始化守卫：仅在 `CoInitializeEx` 成功（S_OK / S_FALSE）时负责反初始化。
pub struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub fn new() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Default for ComGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

/// 确保线程已初始化 COM 但不在函数结束时反初始化（用于可能被任意线程调用的短操作）。
pub fn ensure_com_initialized() -> ComGuard {
    ComGuard::new()
}

// 防止未使用告警：保留 PCWSTR 便捷转换辅助。
#[allow(dead_code)]
pub fn pcwstr(buf: &[u16]) -> PCWSTR {
    PCWSTR(buf.as_ptr())
}
