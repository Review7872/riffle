//! 开机自启（当前用户注册表 Run 项，由 `tauri-plugin-autostart` 提供）。

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

/// 让系统自启状态与设置保持一致。
///
/// 开启时每次启动都重写一次注册表 Run 项：`tauri-plugin-autostart` 的
/// `is_enabled()` 只判断键是否存在，安装/移动可执行文件后旧路径会失效；
/// 直接 `enable()` 会把路径刷新为当前 exe。
pub fn apply(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("ERR_AUTOSTART: 开启开机自启失败：{e}"))?;
    } else if manager.is_enabled().unwrap_or(false) {
        manager
            .disable()
            .map_err(|e| format!("ERR_AUTOSTART: 关闭开机自启失败：{e}"))?;
    }
    Ok(())
}
