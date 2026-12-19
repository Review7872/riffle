//! 设置相关命令（读取/更新设置、配置预设导入导出）。

use crate::state::AppState;
use crate::util::absolute_clean_path;
use crate::{autostart, hotkey, tray};
use riffle_core::Settings;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn get_settings(state: State<'_, Arc<AppState>>) -> Settings {
    state.settings()
}

/// 应用一组新设置：先校验/切换热键，再持久化，并同步自启、托盘语言、窗口标题、浮窗尺寸。
fn apply_settings(
    app: &AppHandle,
    state: &Arc<AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    let old = state.settings();
    let hotkey_changed = old.hotkey.trim() != settings.hotkey.trim();

    // 先切换热键：若新热键被占用则直接失败，不修改其他设置
    if hotkey_changed {
        hotkey::replace(app, settings.hotkey.trim(), &old.hotkey)?;
    }

    let updated = match state.update_settings(settings) {
        Ok(u) => u,
        Err(e) => {
            if hotkey_changed {
                let _ = hotkey::replace(app, &old.hotkey, &old.hotkey);
            }
            return Err(e);
        }
    };

    if updated.autostart != old.autostart {
        if let Err(e) = autostart::apply(app, updated.autostart) {
            eprintln!("[settings] {e}");
        }
    }
    if updated.hide_tray_icon != old.hide_tray_icon {
        tray::apply_visibility(app, &updated);
    }
    if updated.language != old.language {
        tray::refresh(app, &updated);
        crate::window::set_settings_title(app, tray::is_chinese(updated.language));
    }
    // 应用「窗口」设置中的宽度 / 固定高度（自适应高度由浮窗前端按结果行数实时调整）
    crate::window::apply_launcher_layout(app, &updated.window);

    let _ = app.emit("settings://changed", &updated);
    let _ = app.emit("items://updated", ());
    Ok(updated)
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    settings: Settings,
) -> Result<Settings, String> {
    apply_settings(&app, state.inner(), settings)
}

/// 导出当前全部设置为 JSON 预设文件（不含使用统计、应用列表缓存与已导入字体文件）。
#[tauri::command]
pub fn export_settings_preset(state: State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    let abs = absolute_clean_path(&path);
    let settings = state.settings();
    let json = serde_json::to_vec_pretty(&settings)
        .map_err(|e| format!("ERR_SETTINGS_EXPORT: 序列化设置失败：{e}"))?;
    std::fs::write(&abs, json).map_err(|e| format!("ERR_SETTINGS_EXPORT: 无法写入预设文件：{e}"))
}

/// 从 JSON 预设文件导入设置并立即应用（热键、语言、托盘、窗口布局等副作用全部生效）。
#[tauri::command]
pub fn import_settings_preset(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<Settings, String> {
    let abs = absolute_clean_path(&path);
    let text = std::fs::read_to_string(&abs)
        .map_err(|e| format!("ERR_SETTINGS_IMPORT: 无法读取预设文件：{e}"))?;
    let parsed: Settings = serde_json::from_str(&text)
        .map_err(|e| format!("ERR_SETTINGS_IMPORT: 预设文件格式无效：{e}"))?;
    apply_settings(&app, state.inner(), parsed)
}
