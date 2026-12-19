//! 开机自启（当前用户注册表 Run 项，由 `tauri-plugin-autostart` 提供）。

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

/// 让系统自启状态与设置保持一致。
pub fn apply(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    let currently = manager.is_enabled().unwrap_or(false);
    if enabled && !currently {
        manager
            .enable()
            .map_err(|e| format!("ERR_AUTOSTART: 开启开机自启失败：{e}"))?;
    } else if !enabled && currently {
        manager
            .disable()
            .map_err(|e| format!("ERR_AUTOSTART: 关闭开机自启失败：{e}"))?;
    }
    Ok(())
}
