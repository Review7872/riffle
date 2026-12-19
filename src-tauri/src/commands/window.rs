//! 窗口控制相关命令（浮窗显示/隐藏/缩放/拖动、设置窗口、主题、显示器列表）。

use crate::state::AppState;
use crate::window::MonitorInfo;
use riffle_core::Skin;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn hide_launcher(app: AppHandle) {
    crate::window::hide_launcher(&app);
}

#[tauri::command]
pub fn show_launcher(app: AppHandle) {
    crate::window::show_launcher(&app);
}

#[tauri::command]
pub fn open_settings(app: AppHandle) -> Result<(), String> {
    crate::window::open_settings(&app)
}

/// 前端解析出实际深浅色后通知后端更新浮窗背景（Mica / 亚克力 / 关闭模糊）与设置窗口标题栏。
#[tauri::command]
pub fn set_window_theme(app: AppHandle, skin: Skin, dark: bool, blur: bool) {
    crate::window::apply_theme(&app, skin, dark, blur);
}

/// 按「窗口」设置实时调整浮窗尺寸（逻辑像素）。
#[tauri::command]
pub fn resize_launcher(app: AppHandle, width: f64, height: f64) {
    crate::window::resize_launcher(&app, width, height);
}

#[tauri::command]
pub fn list_monitors() -> Vec<MonitorInfo> {
    crate::window::list_monitors()
}

/// 退出 Riffle（由浮窗右键菜单调用；即使托盘图标被隐藏也可退出）。
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// 进入原生拖动循环移动浮窗；拖动结束后按设置把位置记到当前显示器上。
#[tauri::command]
pub fn start_launcher_drag(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let remember = state.settings().window.remember_position;
    let Some((monitor_id, x, y)) = crate::window::drag_launcher(&app)? else {
        return Ok(());
    };
    if remember {
        let updated = state.set_saved_position(&monitor_id, x, y)?;
        let _ = app.emit("settings://changed", &updated);
    }
    Ok(())
}
