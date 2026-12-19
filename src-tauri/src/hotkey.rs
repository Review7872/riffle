//! 全局热键注册与变更（架构书 §12.2）。
//!
//! 使用 `tauri-plugin-global-shortcut`：触发时唤出浮窗；
//! 设置中修改热键时先注销全部已注册热键，再尝试注册新热键，失败则恢复旧热键。

use crate::window;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// 注册热键并绑定"唤出浮窗"行为。
pub fn register(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let trimmed = accelerator.trim();
    let shortcut: Shortcut = trimmed
        .parse()
        .map_err(|e| format!("ERR_HOTKEY_INVALID: 热键格式无效「{trimmed}」：{e}"))?;
    app.global_shortcut()
        .on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                window::show_launcher(app);
            }
        })
        .map_err(|e| {
            format!("ERR_HOTKEY_REGISTER: 无法注册热键「{trimmed}」（可能已被其他程序占用）：{e}")
        })
}

/// 切换到新热键；失败时自动恢复 `old_accelerator` 并返回错误。
pub fn replace(
    app: &AppHandle,
    new_accelerator: &str,
    old_accelerator: &str,
) -> Result<(), String> {
    let _ = app.global_shortcut().unregister_all();
    match register(app, new_accelerator) {
        Ok(()) => Ok(()),
        Err(e) => {
            if let Err(restore_err) = register(app, old_accelerator) {
                eprintln!("[hotkey] 恢复旧热键失败：{restore_err}");
            }
            Err(e)
        }
    }
}
