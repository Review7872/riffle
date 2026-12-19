//! 来源管理相关命令。

use crate::scan::PreviewResult;
use crate::state::{AppState, RescanReport, SourceInfo, SourcePatch};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn list_sources(state: State<'_, Arc<AppState>>) -> Vec<SourceInfo> {
    state.list_sources()
}

#[tauri::command]
pub fn preview_folder(
    state: State<'_, Arc<AppState>>,
    path: String,
    recursive: bool,
) -> Result<PreviewResult, String> {
    state.preview_folder(&path, recursive)
}

#[tauri::command]
pub fn add_source_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<SourceInfo, String> {
    let info = state.add_source_file(&path)?;
    let _ = app.emit("items://updated", ());
    Ok(info)
}

#[tauri::command]
pub fn add_source_folder(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: String,
    recursive: bool,
    force: bool,
) -> Result<SourceInfo, String> {
    let info = state.add_source_folder(&path, recursive, force)?;
    let _ = app.emit("items://updated", ());
    Ok(info)
}

#[tauri::command]
pub fn update_source(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    patch: SourcePatch,
) -> Result<SourceInfo, String> {
    let info = state.update_source(&id, patch)?;
    let _ = app.emit("items://updated", ());
    Ok(info)
}

#[tauri::command]
pub fn remove_source(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    state.remove_source(&id)?;
    let _ = app.emit("items://updated", ());
    Ok(())
}

#[tauri::command]
pub fn rescan(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    source_id: Option<String>,
) -> Result<RescanReport, String> {
    let report = state.rescan(source_id.as_deref(), true)?;
    let _ = app.emit("items://updated", ());
    Ok(report)
}
