//! Riffle Tauri 应用壳入口。
//!
//! 模块划分与职责见 `docs/architecture.md` §3。当前处于 M3：
//! 隐藏预热的浮窗、全局热键、托盘、单实例、开机自启与浮窗搜索界面已接入；
//! 完整设置中心与三套皮肤分别在 M4、M5 完成。

/// 重新导出平台无关的核心引擎，便于后续模块统一通过 `crate::core` 引用。
pub use riffle_core as core;

pub mod autostart;
pub mod commands;
pub mod fonts;
pub mod hotkey;
pub mod icons;
pub mod launch;
pub mod overrides;
pub mod scan;
pub mod settings;
pub mod state;
pub mod storage;
pub mod tray;
pub mod util;
pub mod window;

use state::AppState;
use std::sync::Arc;
use tauri::Manager;

/// 构建并运行 Tauri 应用。
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // 单实例插件应最先注册：第二个实例启动时直接唤出已有实例的浮窗
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_launcher(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(|window, event| {
            if window.label() == window::SETTINGS_LABEL {
                // 设置窗口是预创建并复用的：拦截关闭请求改为隐藏，
                // 否则用户点 X 后窗口被销毁，再次打开设置就会失败。
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            if window.label() == window::LAUNCHER_LABEL {
                match event {
                    tauri::WindowEvent::Focused(false) => {
                        if window::should_hide_on_blur() {
                            window::hide_launcher_window(window);
                        }
                    }
                    tauri::WindowEvent::Resized(_) => {
                        window::on_launcher_resized(window);
                    }
                    _ => {}
                }
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?;
            // 工作名从 RFL 改为 Riffle 后数据目录随 identifier 变化：
            // 首次启动时把旧目录数据复制过来，保留用户的设置、缓存与字体。
            if let Some(parent) = data_dir.parent() {
                storage::migrate_legacy_data_dir(
                    &parent.join(storage::LEGACY_DATA_DIR_NAME),
                    &data_dir,
                );
            }
            let state = Arc::new(AppState::load(data_dir));
            // 启动时只扫描指纹发生变化的来源（`force = false`）
            if let Err(e) = state.rescan(None, false) {
                eprintln!("[riffle] 启动扫描失败：{e}");
            }
            let settings = state.settings();
            app.manage(state);

            window::setup_launcher(
                &handle,
                settings.skin,
                window::is_dark(settings.color_mode),
                settings.window.blur,
                &settings.window,
            );
            window::set_settings_title(&handle, tray::is_chinese(settings.language));

            if !settings.hide_tray_icon {
                if let Err(e) = tray::setup(&handle, &settings) {
                    eprintln!("[riffle] 托盘初始化失败：{e}");
                }
            }
            if let Err(e) = hotkey::register(&handle, &settings.hotkey) {
                eprintln!("[riffle] {e}");
            }
            if settings.autostart {
                if let Err(e) = autostart::apply(&handle, true) {
                    eprintln!("[riffle] {e}");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::export_settings_preset,
            commands::settings::import_settings_preset,
            commands::search::search,
            commands::launch::launch_item,
            commands::launch::open_containing_folder,
            commands::sources::list_sources,
            commands::sources::preview_folder,
            commands::sources::add_source_file,
            commands::sources::add_source_folder,
            commands::sources::update_source,
            commands::sources::remove_source,
            commands::sources::rescan,
            commands::items::list_items,
            commands::items::get_item_detail,
            commands::items::update_item_names,
            commands::items::set_item_enabled,
            commands::items::set_items_enabled,
            commands::items::get_icon,
            commands::items::get_app_info,
            commands::items::open_data_dir,
            commands::items::open_log_dir,
            commands::fonts::list_fonts,
            commands::fonts::import_font,
            commands::fonts::remove_font,
            commands::fonts::get_font_data,
            commands::window::hide_launcher,
            commands::window::show_launcher,
            commands::window::open_settings,
            commands::window::set_window_theme,
            commands::window::resize_launcher,
            commands::window::list_monitors,
            commands::window::start_launcher_drag,
            commands::window::quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Riffle");
}
