//! 字体管理命令。

use crate::fonts::FontInfo;
use crate::state::AppState;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn list_fonts(state: State<'_, Arc<AppState>>) -> Vec<FontInfo> {
    state.list_fonts()
}

#[tauri::command]
pub fn import_font(state: State<'_, Arc<AppState>>, path: String) -> Result<FontInfo, String> {
    state.import_font(&path)
}

#[tauri::command]
pub fn remove_font(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    state.remove_font(&id)?;
    // 若被删除的字体正是当前界面字体，设置已在状态层清除，这里广播更新
    let _ = app.emit("settings://changed", state.settings());
    Ok(())
}

#[tauri::command]
pub fn get_font_data(state: State<'_, Arc<AppState>>, id: String) -> Result<String, String> {
    state.font_data_url(&id)
}
