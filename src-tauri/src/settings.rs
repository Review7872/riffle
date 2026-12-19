//! 设置加载、校验与保存（架构书 §5.5 / §15）。

use crate::storage::Storage;
use crate::util::{absolute_clean_path, clean_path, non_empty, normalize_ext_list, path_key};
use riffle_core::Settings;

pub const SETTINGS_FILE: &str = "settings.json";

/// 从数据目录读取设置；缺失或损坏时返回默认设置。
pub fn load(storage: &Storage) -> Settings {
    let settings = storage
        .read_json::<Settings>(SETTINGS_FILE)
        .unwrap_or_default();
    sanitize(settings).unwrap_or_default()
}

/// 校验并规整设置。
pub fn sanitize(mut settings: Settings) -> Result<Settings, String> {
    settings.version = 1;

    settings.hotkey = settings.hotkey.trim().to_string();
    if settings.hotkey.is_empty() {
        return Err("ERR_SETTINGS_HOTKEY: 全局热键不能为空".to_string());
    }

    if settings.max_results == 0 {
        settings.max_results = 50;
    } else if settings.max_results > 500 {
        settings.max_results = 500;
    }

    settings.font_id = settings.font_id.and_then(|v| non_empty(&v));
    sanitize_window(&mut settings.window);

    for source in &mut settings.manual_sources {
        source.id = source.id.trim().to_string();
        if source.id.is_empty() {
            return Err("ERR_SETTINGS_SOURCE: 手动源缺少 ID".to_string());
        }
        let cleaned = clean_path(&absolute_clean_path(&source.path));
        source.path = cleaned.clone();
        if source.label.trim().is_empty() {
            source.label = std::path::Path::new(&cleaned)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&cleaned)
                .to_string();
        } else {
            source.label = source.label.trim().to_string();
        }
        source.include_ext = normalize_ext_list(&source.include_ext);
        source.exclude_ext = normalize_ext_list(&source.exclude_ext);
    }

    // 去重（同一路径同一类型只保留第一个）
    let mut seen = std::collections::HashSet::new();
    settings.manual_sources.retain(|s| {
        let key = format!("{:?}:{}", s.kind, path_key(&s.path));
        seen.insert(key)
    });

    Ok(settings)
}

/// 校验并限制「窗口」设置各项在合法范围内，非法枚举值回退默认。
fn sanitize_window(ws: &mut riffle_core::WindowSettings) {
    ws.width = ws.width.clamp(480, 1200);
    ws.fixed_height = ws.fixed_height.clamp(320, 900);
    ws.max_rows = ws.max_rows.clamp(3, 12);
    ws.font_scale = ws.font_scale.clamp(90, 130);
    ws.icon_size = ws.icon_size.clamp(24, 48);
    ws.y_percent = ws.y_percent.min(100);
    ws.offset_x = ws.offset_x.clamp(-300, 300);
    ws.offset_y = ws.offset_y.clamp(-300, 300);
    ws.opacity = ws.opacity.map(|v| v.clamp(40, 100));

    if !matches!(ws.height_mode.as_str(), "auto" | "fixed") {
        ws.height_mode = "auto".to_string();
    }
    if !matches!(ws.row_density.as_str(), "compact" | "standard" | "cozy") {
        ws.row_density = "standard".to_string();
    }
    if !matches!(ws.align_x.as_str(), "center" | "left" | "right") {
        ws.align_x = "center".to_string();
    }
    if !matches!(ws.animation.as_str(), "off" | "fast" | "normal") {
        ws.animation = "normal".to_string();
    }
    ws.monitor = ws.monitor.trim().to_string();
    if ws.monitor.is_empty() {
        ws.monitor = "cursor".to_string();
    }
}

/// 保存设置到数据目录。
pub fn save(storage: &Storage, settings: &Settings) -> Result<(), String> {
    storage.write_json(SETTINGS_FILE, settings)
}

/// 供测试与后续使用：确保 `font_id` 之类可选字段去掉空串。
#[allow(dead_code)]
pub fn normalize_optional_text(value: Option<String>) -> Option<String> {
    value.and_then(|v| non_empty(&v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use riffle_core::{ManualSource, ManualSourceKind, Skin};

    #[test]
    fn load_missing_returns_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().to_path_buf());
        let settings = load(&storage);
        assert_eq!(settings.hotkey, "Alt+Space");
        assert_eq!(settings.skin, Skin::Win11);
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path().to_path_buf());
        let mut settings = Settings {
            skin: Skin::Macos,
            max_results: 30,
            ..Default::default()
        };
        settings.manual_sources.push(ManualSource {
            id: "manual:abc".into(),
            kind: ManualSourceKind::Folder,
            path: dir.path().to_string_lossy().to_string(),
            label: String::new(),
            enabled: true,
            recursive: true,
            include_ext: vec!["MP3".into(), "*.mp4".into()],
            exclude_ext: vec![],
        });
        let settings = sanitize(settings).unwrap();
        assert_eq!(settings.manual_sources[0].include_ext, vec![".mp3", ".mp4"]);
        assert!(!settings.manual_sources[0].label.is_empty());
        save(&storage, &settings).unwrap();
        let loaded = load(&storage);
        assert_eq!(loaded, settings);
    }

    #[test]
    fn empty_hotkey_rejected_and_max_results_clamped() {
        assert!(sanitize(Settings {
            hotkey: "   ".into(),
            ..Default::default()
        })
        .is_err());

        let s = sanitize(Settings {
            max_results: 9999,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(s.max_results, 500);

        let s = sanitize(Settings {
            max_results: 0,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(s.max_results, 50);
    }

    #[test]
    fn duplicate_manual_sources_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_string_lossy().to_string();
        let mut settings = Settings::default();
        for id in ["manual:1", "manual:2"] {
            settings.manual_sources.push(ManualSource {
                id: id.into(),
                kind: ManualSourceKind::Folder,
                path: path.clone(),
                label: "x".into(),
                enabled: true,
                recursive: true,
                include_ext: vec![],
                exclude_ext: vec![],
            });
        }
        let s = sanitize(settings).unwrap();
        assert_eq!(s.manual_sources.len(), 1);
    }

    #[test]
    fn window_settings_are_clamped_and_defaulted() {
        use riffle_core::WindowSettings;
        let mut settings = Settings::default();
        assert_eq!(settings.window, WindowSettings::default());
        assert_eq!(settings.window.width, 700);
        assert!(settings.window.blur);
        assert!(settings.window.show_hints);

        settings.window = WindowSettings {
            width: 50,
            fixed_height: 9999,
            max_rows: 1,
            font_scale: 10,
            icon_size: 200,
            y_percent: 250,
            offset_x: -999,
            offset_y: 999,
            opacity: Some(5),
            height_mode: "weird".into(),
            row_density: "huge".into(),
            align_x: "middle".into(),
            animation: "turbo".into(),
            monitor: "   ".into(),
            ..Default::default()
        };
        let w = sanitize(settings).unwrap().window;
        assert_eq!(w.width, 480);
        assert_eq!(w.fixed_height, 900);
        assert_eq!(w.max_rows, 3);
        assert_eq!(w.font_scale, 90);
        assert_eq!(w.icon_size, 48);
        assert_eq!(w.y_percent, 100);
        assert_eq!(w.offset_x, -300);
        assert_eq!(w.offset_y, 300);
        assert_eq!(w.opacity, Some(40));
        assert_eq!(w.height_mode, "auto");
        assert_eq!(w.row_density, "standard");
        assert_eq!(w.align_x, "center");
        assert_eq!(w.animation, "normal");
        assert_eq!(w.monitor, "cursor");
    }
}
