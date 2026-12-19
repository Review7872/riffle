//! 数据目录与原子 JSON 读写（架构书 §15）。
//!
//! 数据目录默认由 Tauri 的 `app_data_dir()` 提供（`%APPDATA%\com.riffle.launcher\`），
//! 单元测试与集成测试可传入任意临时目录。

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

/// 旧版工作名（RFL）的数据目录名，改名 Riffle 后首次启动时自动迁移。
pub const LEGACY_DATA_DIR_NAME: &str = "com.rfl.launcher";

/// 将旧数据目录完整复制到新数据目录。
///
/// 仅当旧目录存在、且新目录里还没有 `settings.json` 时执行，避免覆盖已有数据。
/// 复制失败不会阻止应用启动（只记录日志），用户会以默认设置启动但旧数据仍保留。
pub fn migrate_legacy_data_dir(legacy: &Path, current: &Path) {
    if current.join("settings.json").exists() || !legacy.is_dir() {
        return;
    }
    match copy_dir_all(legacy, current) {
        Ok(()) => eprintln!(
            "[storage] 已从旧数据目录迁移到 {}：{}",
            current.display(),
            legacy.display()
        ),
        Err(e) => eprintln!("[storage] 迁移旧数据目录失败：{e}"),
    }
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// 数据文件相关操作入口。
#[derive(Debug, Clone)]
pub struct Storage {
    data_dir: PathBuf,
}

impl Storage {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// 数据目录下的某个文件路径。
    pub fn file(&self, name: &str) -> PathBuf {
        self.data_dir.join(name)
    }

    /// 图标缓存目录。
    pub fn icons_dir(&self) -> PathBuf {
        self.data_dir.join("icons")
    }

    /// 字体目录（供 M4 使用）。
    #[allow(dead_code)]
    pub fn fonts_dir(&self) -> PathBuf {
        self.data_dir.join("fonts")
    }

    /// 读取 JSON 文件；不存在或损坏时返回 `None`。
    ///
    /// 损坏的文件会被重命名为 `<name>.bak` 备份，随后的默认值不会立刻覆盖备份。
    pub fn read_json<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let path = self.file(name);
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(_) => return None,
        };
        match serde_json::from_str::<T>(&text) {
            Ok(v) => Some(v),
            Err(e) => {
                eprintln!("[storage] 解析 {name} 失败，已备份为 .bak：{e}");
                let backup = path.with_file_name(format!(
                    "{}.bak",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or(name)
                ));
                let _ = fs::rename(&path, &backup);
                None
            }
        }
    }

    /// 原子写入 JSON 文件（写临时文件 → fsync → 替换）。
    pub fn write_json<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(value)
            .map_err(|e| format!("ERR_STORAGE: 序列化 {name} 失败：{e}"))?;
        self.write_bytes(name, &json)
    }

    /// 原子写入任意字节。
    pub fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        fs::create_dir_all(&self.data_dir)
            .map_err(|e| format!("ERR_STORAGE: 创建数据目录失败：{e}"))?;
        let path = self.file(name);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_file_name(format!(
            "{}.tmp{}",
            path.file_name().and_then(|n| n.to_str()).unwrap_or(name),
            std::process::id()
        ));
        {
            let mut file =
                File::create(&tmp).map_err(|e| format!("ERR_STORAGE: 创建临时文件失败：{e}"))?;
            file.write_all(bytes)
                .map_err(|e| format!("ERR_STORAGE: 写入临时文件失败：{e}"))?;
            file.sync_all()
                .map_err(|e| format!("ERR_STORAGE: 同步临时文件失败：{e}"))?;
        }
        if let Err(first) = fs::rename(&tmp, &path) {
            // 某些环境下目标存在会导致重命名失败：删除目标后重试一次
            let _ = fs::remove_file(&path);
            fs::rename(&tmp, &path).map_err(|e| {
                let _ = fs::remove_file(&tmp);
                format!("ERR_STORAGE: 替换 {name} 失败（{first}; {e}）")
            })
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Sample {
        a: String,
        b: u32,
    }

    #[test]
    fn roundtrip_write_and_read() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().to_path_buf());
        assert!(storage.read_json::<Sample>("sample.json").is_none());
        let sample = Sample {
            a: "你好".into(),
            b: 7,
        };
        storage.write_json("sample.json", &sample).unwrap();
        let read: Sample = storage.read_json("sample.json").unwrap();
        assert_eq!(read, sample);
        // 写入是覆盖式的
        let sample2 = Sample {
            a: "over".into(),
            b: 9,
        };
        storage.write_json("sample.json", &sample2).unwrap();
        let read: Sample = storage.read_json("sample.json").unwrap();
        assert_eq!(read, sample2);
    }

    #[test]
    fn corrupt_file_is_backed_up_and_treated_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().to_path_buf());
        fs::write(storage.file("broken.json"), b"{ not json").unwrap();
        assert!(storage.read_json::<Sample>("broken.json").is_none());
        assert!(!storage.file("broken.json").exists());
        assert!(storage.file("broken.json.bak").exists());
    }

    #[test]
    fn write_creates_nested_directories() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().to_path_buf());
        storage.write_bytes("icons/a.png", b"png").unwrap();
        assert!(storage.icons_dir().join("a.png").exists());
    }

    #[test]
    fn legacy_data_dir_is_migrated_once() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join(LEGACY_DATA_DIR_NAME);
        let current = root.path().join("com.riffle.launcher");
        fs::create_dir_all(legacy.join("icons")).unwrap();
        fs::write(legacy.join("settings.json"), b"{\"version\":1}").unwrap();
        fs::write(legacy.join("icons/a.png"), b"png").unwrap();

        migrate_legacy_data_dir(&legacy, &current);
        assert_eq!(
            fs::read(current.join("settings.json")).unwrap(),
            b"{\"version\":1}"
        );
        assert_eq!(fs::read(current.join("icons/a.png")).unwrap(), b"png");

        // 新目录已有 settings.json 时不覆盖（即使旧目录内容变了）
        fs::write(current.join("settings.json"), b"{\"version\":2}").unwrap();
        fs::write(legacy.join("settings.json"), b"{\"version\":9}").unwrap();
        migrate_legacy_data_dir(&legacy, &current);
        assert_eq!(
            fs::read(current.join("settings.json")).unwrap(),
            b"{\"version\":2}"
        );
    }
}
