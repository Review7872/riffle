//! 暴露给前端的 Tauri IPC 命令（架构书 §14）。
//!
//! 命令保持薄层：参数转发给 [`crate::state::AppState`]，做完后发出相应事件。

pub mod fonts;
pub mod items;
pub mod launch;
pub mod search;
pub mod settings;
pub mod sources;
pub mod window;
