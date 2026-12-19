//! 托盘图标与菜单（架构书 §12.3）。
//!
//! 菜单项：显示浮窗 / 设置 / 退出；文案按设置语言（或系统语言）选择中英文。
//! 左键单击托盘图标直接唤出浮窗。

use crate::window;
use riffle_core::{Language, Settings};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Runtime};

const TRAY_ID: &str = "main";

fn system_is_chinese() -> bool {
    unsafe {
        let lang_id = windows::Win32::Globalization::GetUserDefaultUILanguage();
        (lang_id & 0x03ff) == 0x04
    }
}

/// 解析实际生效的语言：`System` 跟随 Windows 界面语言。
pub fn is_chinese(language: Language) -> bool {
    match language {
        Language::ZhCn => true,
        Language::EnUs => false,
        Language::System => system_is_chinese(),
    }
}

fn labels(zh: bool) -> (&'static str, &'static str, &'static str) {
    if zh {
        ("显示 Riffle", "设置", "退出")
    } else {
        ("Show Riffle", "Settings", "Quit")
    }
}

fn build_menu<R: Runtime>(app: &AppHandle<R>, zh: bool) -> tauri::Result<Menu<R>> {
    let (show, settings, quit) = labels(zh);
    let show_item = MenuItem::with_id(app, "show", show, true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", settings, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
    Menu::with_items(app, &[&show_item, &settings_item, &quit_item])
}

/// 创建托盘图标与菜单（启动时调用一次）。
pub fn setup(app: &AppHandle, settings: &Settings) -> tauri::Result<()> {
    let zh = is_chinese(settings.language);
    let menu = build_menu(app, zh)?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Riffle")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => window::show_launcher(app),
            "settings" => {
                if let Err(e) = window::open_settings(app) {
                    eprintln!("[tray] {e}");
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::show_launcher(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// 按设置显示或隐藏托盘图标。
///
/// 隐藏时直接移除托盘图标（右下角通知区不再占位）；重新显示时按当前设置重建托盘与菜单。
pub fn apply_visibility(app: &AppHandle, settings: &Settings) {
    if settings.hide_tray_icon {
        if app.tray_by_id(TRAY_ID).is_some() {
            let _ = app.remove_tray_by_id(TRAY_ID);
        }
    } else if app.tray_by_id(TRAY_ID).is_none() {
        if let Err(e) = setup(app, settings) {
            eprintln!("[tray] 重新创建托盘失败：{e}");
        }
    }
}

/// 语言切换后刷新托盘菜单文案。
pub fn refresh(app: &AppHandle, settings: &Settings) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let zh = is_chinese(settings.language);
    match build_menu(app, zh) {
        Ok(menu) => {
            if let Err(e) = tray.set_menu(Some(menu)) {
                eprintln!("[tray] 更新菜单失败：{e}");
            }
        }
        Err(e) => eprintln!("[tray] 构建菜单失败：{e}"),
    }
}
