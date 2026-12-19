//! 启动相关命令。

use crate::state::AppState;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub fn launch_item(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state.launch_item(&id)
}

#[tauri::command]
pub fn open_containing_folder(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state.open_containing_folder(&id)
}
