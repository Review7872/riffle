//! 搜索命令。

use crate::state::{AppState, SearchResponse};
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub fn search(state: State<'_, Arc<AppState>>, query: String, seq: u64) -> SearchResponse {
    state.search(&query, seq)
}
