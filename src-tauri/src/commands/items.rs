//! 应用列表、条目编辑与图标命令。

use crate::state::{AppInfo, AppState, ItemDetail, ItemList};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn list_items(
    state: State<'_, Arc<AppState>>,
    filter: Option<String>,
    offset: usize,
    limit: usize,
) -> ItemList {
    state.list_items(filter.as_deref(), offset, limit)
}

#[tauri::command]
pub fn get_item_detail(state: State<'_, Arc<AppState>>, id: String) -> Result<ItemDetail, String> {
    state.get_item_detail(&id)
}

#[tauri::command]
pub fn update_item_names(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    zh: String,
    en: String,
    aliases: Vec<String>,
) -> Result<ItemDetail, String> {
    let detail = state.update_item_names(&id, &zh, &en, &aliases)?;
    let _ = app.emit("items://updated", ());
    Ok(detail)
}

#[tauri::command]
pub fn set_item_enabled(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    enabled: bool,
) -> Result<ItemDetail, String> {
    let detail = state.set_item_enabled(&id, enabled)?;
    let _ = app.emit("items://updated", ());
    Ok(detail)
}

#[tauri::command]
pub fn set_items_enabled(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
    enabled: bool,
) -> Result<usize, String> {
    let changed = state.set_items_enabled(&ids, enabled)?;
    let _ = app.emit("items://updated", ());
    Ok(changed)
}

#[tauri::command]
pub fn get_icon(state: State<'_, Arc<AppState>>, id: String) -> Result<Option<String>, String> {
    state.get_icon(&id)
}

#[tauri::command]
pub fn get_app_info(state: State<'_, Arc<AppState>>) -> AppInfo {
    state.app_info()
}

fn open_folder(path: &str) -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("ERR_OPEN_DIR: 无法打开文件夹：{e}"))
}

#[tauri::command]
pub fn open_data_dir(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    open_folder(&state.app_info().data_dir)
}

#[tauri::command]
pub fn open_log_dir(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let info = state.app_info();
    let _ = std::fs::create_dir_all(&info.log_dir);
    open_folder(&info.log_dir)
}
