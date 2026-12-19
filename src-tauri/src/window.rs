//! 浮窗定位、显示隐藏、前景聚焦、窗口外观与亚克力背景（架构书 §12.1）。

use crate::state::AppState;
use crate::util::{from_wide_ptr, wide};
use riffle_core::{ColorMode, Skin, WindowSettings};
use serde::Serialize;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI8, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Size, WebviewWindow};
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, EnumDisplayMonitors, GetMonitorInfoW, RedrawWindow, SetWindowRgn, HDC,
    HMONITOR, MONITORINFO, MONITORINFOEXW, RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE,
    RDW_UPDATENOW,
};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowThreadProcessId, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWL_STYLE, HTCAPTION, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOW, WM_NCLBUTTONDOWN, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

pub const LAUNCHER_LABEL: &str = "launcher";
pub const SETTINGS_LABEL: &str = "settings";

/// 最近一次 `show_launcher` 的时间戳（毫秒），用于过滤显示瞬间误触发的失焦事件。
static LAST_SHOW_MS: AtomicU64 = AtomicU64::new(0);

/// 设置窗口最近一次已知的深浅色状态：-1 未知 / 0 浅色 / 1 深色。
static SETTINGS_DARK_STATE: AtomicI8 = AtomicI8::new(-1);

/// 当前皮肤（0 = win11 / 1 = win10 / 2 = macos），用于窗口尺寸变化时重算圆角区域。
static CURRENT_SKIN: AtomicU8 = AtomicU8::new(0);

fn skin_to_code(skin: Skin) -> u8 {
    match skin {
        Skin::Win11 => 0,
        Skin::Win10 => 1,
        Skin::Macos => 2,
    }
}

fn skin_from_code(code: u8) -> Skin {
    match code {
        1 => Skin::Win10,
        2 => Skin::Macos,
        _ => Skin::Win11,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 失焦事件是否应隐藏浮窗。
///
/// 应用刚启动后首次显示浮窗时，Windows 可能在窗口真正获得焦点前后补发一次
/// `Focused(false)`，导致浮窗一闪即隐；显示后 400ms 内的失焦事件一律忽略。
pub fn should_hide_on_blur() -> bool {
    let last = LAST_SHOW_MS.load(Ordering::SeqCst);
    last != 0 && now_ms().saturating_sub(last) > 400
}

/// 启动时对隐藏的窗口做一次性准备：应用主题、窗口尺寸并确保处于隐藏状态。
pub fn setup_launcher(
    app: &AppHandle,
    skin: Skin,
    dark: bool,
    blur: bool,
    window_settings: &WindowSettings,
) {
    apply_theme(app, skin, dark, blur);
    apply_launcher_layout(app, window_settings);
    if let Some(win) = app.get_webview_window(LAUNCHER_LABEL) {
        if let Ok(hwnd) = win.hwnd() {
            let hwnd = HWND(hwnd.0);
            strip_native_frame_hwnd(hwnd);
            raw_hide(hwnd);
        }
    }
    if let Some(win) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = win.hide();
    }
}

/// 去掉浮窗上的原生标题栏与边框样式位。
///
/// tao 即使 `decorations: false` 也会在窗口样式里保留 `WS_CAPTION` 等非客户区样式位
/// （显示/隐藏时还会按内部缓存重写整个样式）。只要系统在某一帧里看到了带标题栏
/// 样式的窗口，DWM 就可能把原生标题栏（应用图标 + “Riffle”）合成进画面残留在圆角外。
/// 把非客户区样式位清掉、改成纯 `WS_POPUP` 后，系统不再绘制标题栏。
fn strip_native_frame_hwnd(hwnd: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let non_client =
            WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0;
        let cleaned = (style & !non_client) | WS_POPUP.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0;
        if cleaned != style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, cleaned as isize);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
            );
        }
    }
}

/// 直接用 Win32 显示/隐藏浮窗，绕过 tao 的 `show()` / `hide()`。
///
/// tao 的 `show()` 会在显示前把窗口样式重写回带 `WS_CAPTION` 的版本，随后再剥掉
/// 也已经晚了一帧：DWM 可能已经把原生标题栏合成进圆角外的残留区域，表现为偶尔
/// 闪现的“Riffle”或左上角灰色小方块。直接 `ShowWindow` 可让浮窗从创建到隐藏始终
/// 保持纯 `WS_POPUP` 样式。浮窗不使用 tao 的可见性标志（隐藏/显示/聚焦均由
/// `window.rs` 自己负责），因此不会与 tao 的缓存失同步。
fn raw_show(hwnd: HWND) {
    strip_native_frame_hwnd(hwnd);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
}

fn raw_hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// 供 `on_window_event` 失焦隐藏浮窗时调用，保持与 `raw_show` 一致的纯 `WS_POPUP` 样式。
pub fn hide_launcher_window(window: &tauri::Window) {
    if let Ok(hwnd) = window.hwnd() {
        raw_hide(HWND(hwnd.0));
    }
}

/// 读取注册表字符串值。
fn reg_string(root: HKEY, subkey: &str, value: &str) -> Option<String> {
    let sub = wide(subkey);
    let val = wide(value);
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    let err = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sub.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    if err.0 != 0 {
        return None;
    }
    Some(unsafe { from_wide_ptr(buf.as_ptr()) })
}

/// 读取注册表 DWORD 值。
fn reg_dword(root: HKEY, subkey: &str, value: &str) -> Option<u32> {
    let sub = wide(subkey);
    let val = wide(value);
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let err = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sub.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    if err.0 != 0 {
        None
    } else {
        Some(data)
    }
}

/// 系统是否处于深色模式（`AppsUseLightTheme == 0`）。
pub fn system_prefers_dark() -> bool {
    reg_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    )
    .map(|v| v == 0)
    .unwrap_or(true)
}

/// 按设置的颜色模式解析实际是否为深色。
pub fn is_dark(mode: ColorMode) -> bool {
    match mode {
        ColorMode::Dark => true,
        ColorMode::Light => false,
        ColorMode::System => system_prefers_dark(),
    }
}

/// Windows 11 判定：主版本构建号 >= 22000。
fn is_windows_11() -> bool {
    reg_string(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .and_then(|s| s.trim().parse::<u32>().ok())
    .map(|build| build >= 22000)
    .unwrap_or(false)
}

/// 给装饰窗口（设置窗口）设置深色/浅色标题栏。
///
/// 运行时切换深浅色时仅调用 `DwmSetWindowAttribute` 有时不会立即重绘标题栏，
/// 需要配合 `SWP_FRAMECHANGED` 强制刷新非客户区。
fn apply_title_bar(win: &WebviewWindow, dark: bool) {
    if let Ok(hwnd) = win.hwnd() {
        let value: i32 = if dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(hwnd.0),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &value as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let _ = SetWindowPos(
                HWND(hwnd.0),
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
            );
            let _ = RedrawWindow(
                Some(HWND(hwnd.0)),
                None,
                None,
                RDW_FRAME | RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
            );
        }
    }
    // Windows 10 上运行中切换深色模式时标题栏经常不重绘：仅在深浅色真正变化
    // 且设置窗口可见时，通过一次隐藏/显示强制重建非客户区。
    let desired: i8 = if dark { 1 } else { 0 };
    let previous = SETTINGS_DARK_STATE.swap(desired, Ordering::SeqCst);
    if previous != -1 && previous != desired && win.is_visible().unwrap_or(false) {
        let _ = win.hide();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

/// 浮窗的窗口级背景效果：
/// - `Flow · Windows 11`：Win11 使用 Mica（失败回退系统模糊）
/// - `Flow · Windows 10` / `macOS`：Windows 11 上用亚克力，Windows 10 上用经典模糊
///
/// 注意：Windows 10 不使用 `ACCENT_ENABLE_ACRYLICBLURBEHIND`（亚克力）——该效果
/// 与透明窗口 + `SetWindowRgn` 圆角组合时会出现 DWM 残影：窗口背后会一直显示
/// 一帧带原生标题栏（应用图标 + “Riffle”）和旧内容的“幽灵窗口”。改用
/// `ACCENT_ENABLE_BLURBEHIND` 后同样有系统级背景模糊，且没有残影问题；色调由
/// CSS 半透明背景负责。
///
/// `blur == false` 时关闭系统模糊，仅保留 CSS 半透明背景。
fn apply_launcher_backdrop(win: &WebviewWindow, skin: Skin, dark: bool, blur: bool) {
    let _ = window_vibrancy::clear_acrylic(win);
    let _ = window_vibrancy::clear_mica(win);
    let _ = window_vibrancy::clear_blur(win);

    if blur {
        let tint = |skin: Skin, dark: bool| -> (u8, u8, u8, u8) {
            match (skin, dark) {
                (Skin::Win11, true) => (32, 32, 32, 160),
                (Skin::Win11, false) => (249, 249, 249, 170),
                (Skin::Win10, true) => (16, 16, 16, 140),
                (Skin::Win10, false) => (243, 244, 248, 170),
                (Skin::Macos, true) => (30, 30, 34, 175),
                (Skin::Macos, false) => (248, 248, 250, 180),
            }
        };

        let win11 = is_windows_11();
        let result = match skin {
            Skin::Win11 if win11 => match window_vibrancy::apply_mica(win, Some(dark)) {
                Ok(()) => Ok(()),
                Err(e) => {
                    eprintln!("[window] Mica 不可用，回退系统模糊：{e}");
                    window_vibrancy::apply_blur(win, Some(tint(skin, dark)))
                }
            },
            _ if win11 => window_vibrancy::apply_acrylic(win, Some(tint(skin, dark))),
            _ => window_vibrancy::apply_blur(win, Some(tint(skin, dark))),
        };
        if let Err(e) = result {
            eprintln!("[window] 应用窗口背景失败，使用 CSS 回退背景：{e}");
        }
    }
    apply_round_region(win, skin);
}

/// 圆角半径（逻辑像素）：与 `themes/skins.css` 的 `--riffle-window-radius` 保持一致。
fn window_radius_css(skin: Skin) -> f32 {
    match skin {
        Skin::Win11 => 12.0,
        Skin::Win10 => 8.0,
        Skin::Macos => 22.0,
    }
}

/// 给无边框浮窗设置圆角窗口区域。
///
/// Windows 10 的亚克力背景会填满整个窗口矩形，仅靠 CSS `border-radius` 只能裁掉
/// WebView 内容、裁不掉系统背景；用 `SetWindowRgn` 把窗口区域本身裁成圆角后，
/// 三套皮肤都能得到真正圆角。窗口尺寸变化（自适应高度 / 宽度滑块）后需要重算。
fn apply_round_region(win: &WebviewWindow, skin: Skin) {
    let Ok(hwnd) = win.hwnd() else {
        return;
    };
    let Ok(size) = win.outer_size() else {
        return;
    };
    let scale = win.scale_factor().unwrap_or(1.0) as f32;
    apply_round_region_to(HWND(hwnd.0), size.width, size.height, scale, skin);
}

fn apply_round_region_to(hwnd: HWND, width: u32, height: u32, scale: f32, skin: Skin) {
    if width == 0 || height == 0 {
        return;
    }
    let radius = (window_radius_css(skin) * scale).round().max(1.0) as i32;
    unsafe {
        let region = CreateRoundRectRgn(
            0,
            0,
            width as i32 + 1,
            height as i32 + 1,
            radius * 2,
            radius * 2,
        );
        if !region.is_invalid() {
            // SetWindowRgn 成功后区域归系统所有，无需手动删除
            let _ = SetWindowRgn(hwnd, Some(region), true);
        }
    }
}

/// 浮窗尺寸变化时（自适应高度 / 宽度设置）刷新圆角窗口区域。
pub fn on_launcher_resized(window: &tauri::Window) {
    if window.label() != LAUNCHER_LABEL {
        return;
    }
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let Ok(size) = window.outer_size() else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0) as f32;
    let skin = skin_from_code(CURRENT_SKIN.load(Ordering::SeqCst));
    apply_round_region_to(HWND(hwnd.0), size.width, size.height, scale, skin);
}

/// 按皮肤与深浅色更新浮窗背景和设置窗口标题栏。
pub fn apply_theme(app: &AppHandle, skin: Skin, dark: bool, blur: bool) {
    CURRENT_SKIN.store(skin_to_code(skin), Ordering::SeqCst);
    if let Some(win) = app.get_webview_window(LAUNCHER_LABEL) {
        apply_launcher_backdrop(&win, skin, dark, blur);
    }
    if let Some(win) = app.get_webview_window(SETTINGS_LABEL) {
        apply_title_bar(&win, dark);
    }
}

/// 更新设置窗口标题（随界面语言切换）。
pub fn set_settings_title(app: &AppHandle, chinese: bool) {
    if let Some(win) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = win.set_title(if chinese {
            "Riffle 设置"
        } else {
            "Riffle Settings"
        });
    }
}

/// 定位并显示浮窗，然后发出 `launcher://shown` 事件让前端清空输入并聚焦搜索框。
///
/// 设置窗口若正开着会先被隐藏，避免较大的设置窗口从浮窗四周露出来。
pub fn show_launcher(app: &AppHandle) {
    let Some(win) = app.get_webview_window(LAUNCHER_LABEL) else {
        return;
    };
    if let Some(settings_win) = app.get_webview_window(SETTINGS_LABEL) {
        if settings_win.is_visible().unwrap_or(false) {
            let _ = settings_win.hide();
        }
    }
    let ws = app
        .try_state::<Arc<AppState>>()
        .map(|state| state.settings().window)
        .unwrap_or_default();
    LAST_SHOW_MS.store(now_ms(), Ordering::SeqCst);
    position_launcher(&win, &ws);
    if let Ok(hwnd) = win.hwnd() {
        let hwnd = HWND(hwnd.0);
        raw_show(hwnd);
        force_foreground(hwnd);
    }
    let _ = app.emit("launcher://shown", ());
}

/// 隐藏浮窗。
pub fn hide_launcher(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(LAUNCHER_LABEL) {
        if let Ok(hwnd) = win.hwnd() {
            raw_hide(HWND(hwnd.0));
        }
    }
}

/// 打开（或聚焦已存在的）设置窗口。
///
/// 设置窗口与浮窗一样由 `tauri.conf.json` 预先创建并保持隐藏（避免运行时创建
/// WebView 的时序问题）；浮窗是置顶窗口，打开设置后显式隐藏它以免遮挡。
pub fn open_settings(app: &AppHandle) -> Result<(), String> {
    let Some(win) = app.get_webview_window(SETTINGS_LABEL) else {
        return Err("ERR_WINDOW: 设置窗口不存在".to_string());
    };
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
    if let Ok(hwnd) = win.hwnd() {
        force_foreground(HWND(hwnd.0));
    }
    hide_launcher(app);
    Ok(())
}

/// 前端按窗口配置调整浮窗尺寸（逻辑像素）。
pub fn resize_launcher(app: &AppHandle, width: f64, height: f64) {
    let Some(win) = app.get_webview_window(LAUNCHER_LABEL) else {
        return;
    };
    let w = width.clamp(320.0, 1600.0);
    let h = height.clamp(120.0, 1600.0);
    let _ = win.set_size(Size::Logical(LogicalSize::new(w, h)));
}

/// 设置变更时应用浮窗宽度与固定高度（自适应高度由前端按结果行数实时调整）。
pub fn apply_launcher_layout(app: &AppHandle, ws: &WindowSettings) {
    let Some(win) = app.get_webview_window(LAUNCHER_LABEL) else {
        return;
    };
    let current_logical_h = win
        .outer_size()
        .ok()
        .map(|s| s.height as f64 / win.scale_factor().unwrap_or(1.0))
        .unwrap_or(480.0);
    let height = if ws.height_mode == "fixed" {
        ws.fixed_height as f64
    } else {
        current_logical_h
    };
    let _ = win.set_size(Size::Logical(LogicalSize::new(ws.width as f64, height)));
}

// ---------------------------------------------------------------------------
// 显示器枚举与定位
// ---------------------------------------------------------------------------

/// 返回给前端的显示器信息。
#[derive(Debug, Clone, Serialize)]
pub struct MonitorInfo {
    /// 设备 ID（如 `\\.\DISPLAY1`），用于保存"指定显示器"设置。
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub work_width: u32,
    pub work_height: u32,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
}

#[derive(Debug, Clone)]
struct RawMonitor {
    id: String,
    monitor: (i32, i32, u32, u32),
    work: (i32, i32, u32, u32),
    primary: bool,
}

unsafe extern "system" fn enum_monitor_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<RawMonitor>);
    let mut info: MONITORINFOEXW = std::mem::zeroed();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut MONITORINFO).as_bool() {
        let m = info.monitorInfo.rcMonitor;
        let w = info.monitorInfo.rcWork;
        list.push(RawMonitor {
            id: from_wide_ptr(info.szDevice.as_ptr()),
            monitor: (
                m.left,
                m.top,
                (m.right - m.left) as u32,
                (m.bottom - m.top) as u32,
            ),
            work: (
                w.left,
                w.top,
                (w.right - w.left) as u32,
                (w.bottom - w.top) as u32,
            ),
            primary: (info.monitorInfo.dwFlags & 1) != 0,
        });
    }
    BOOL(1)
}

fn raw_monitors() -> Vec<RawMonitor> {
    let mut list: Vec<RawMonitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitor_proc),
            LPARAM(&mut list as *mut Vec<RawMonitor> as isize),
        );
    }
    list
}

/// 列出全部显示器（供「窗口」设置页选择显示器）。
pub fn list_monitors() -> Vec<MonitorInfo> {
    raw_monitors()
        .into_iter()
        .map(|m| MonitorInfo {
            id: m.id,
            width: m.monitor.2,
            height: m.monitor.3,
            work_width: m.work.2,
            work_height: m.work.3,
            x: m.monitor.0,
            y: m.monitor.1,
            primary: m.primary,
        })
        .collect()
}

/// 按窗口设置解析目标显示器的工作区。
/// 按窗口设置解析目标显示器（主显示器 / 指定设备 ID / 鼠标所在显示器）。
fn select_monitor(ws: &WindowSettings) -> Option<RawMonitor> {
    let monitors = raw_monitors();
    if ws.monitor == "primary" {
        if let Some(m) = monitors.iter().find(|m| m.primary) {
            return Some(m.clone());
        }
    } else if ws.monitor != "cursor" && !ws.monitor.is_empty() {
        if let Some(m) = monitors
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(ws.monitor.as_str()))
        {
            return Some(m.clone());
        }
    }
    if let Some(pt) = cursor_pos() {
        if let Some(m) = monitors
            .iter()
            .find(|m| rect_contains(m.monitor, pt.x, pt.y))
        {
            return Some(m.clone());
        }
    }
    monitors
        .iter()
        .find(|m| m.primary)
        .cloned()
        .or_else(|| monitors.first().cloned())
}

fn cursor_pos() -> Option<POINT> {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        Some(pt)
    }
}

fn rect_contains(rect: (i32, i32, u32, u32), x: i32, y: i32) -> bool {
    let (left, top, width, height) = rect;
    x >= left && x < left + width as i32 && y >= top && y < top + height as i32
}

/// 按对齐方式 / 垂直百分比 / 偏移计算浮窗左上角物理坐标。
fn computed_position(
    ws: &WindowSettings,
    size: tauri::PhysicalSize<u32>,
    work: (i32, i32, u32, u32),
    scale: f64,
) -> (i32, i32) {
    let (left, top, width, height) = work;
    let ox = (ws.offset_x as f64 * scale).round() as i32;
    let oy = (ws.offset_y as f64 * scale).round() as i32;
    let margin = (24.0 * scale).round() as i32;

    let base_x = match ws.align_x.as_str() {
        "left" => left + margin,
        "right" => left + width as i32 - size.width as i32 - margin,
        _ => left + (width as i32 - size.width as i32) / 2,
    };
    let y = top + (height as f64 * ws.y_percent.clamp(0, 100) as f64 / 100.0).round() as i32 + oy;
    (base_x + ox, y)
}

fn position_launcher(win: &WebviewWindow, ws: &WindowSettings) {
    let Ok(size) = win.outer_size() else {
        return;
    };
    let Some(monitor) = select_monitor(ws) else {
        return;
    };
    let (left, top, width, height) = monitor.work;
    let scale = win.scale_factor().unwrap_or(1.0);

    // 开启"记住每块显示器上的位置"且该显示器有保存位置时，优先使用保存的位置
    let (x, y) = if ws.remember_position {
        match ws.saved_positions.get(&monitor.id) {
            Some(saved) => (
                left + (saved.x as f64 * scale).round() as i32,
                top + (saved.y as f64 * scale).round() as i32,
            ),
            None => computed_position(ws, size, monitor.work, scale),
        }
    } else {
        computed_position(ws, size, monitor.work, scale)
    };

    let max_x = (left + width as i32 - size.width as i32).max(left);
    let max_y = (top + height as i32 - size.height as i32).max(top);
    let _ = win.set_position(PhysicalPosition::new(
        x.clamp(left, max_x),
        y.clamp(top, max_y),
    ));
}

/// 进入系统原生窗口拖动循环（`WM_NCLBUTTONDOWN` + `HTCAPTION`），拖动结束后把浮窗
/// 夹紧到所在显示器工作区，并返回 `(显示器设备 ID, 相对工作区的逻辑 x, y)`。
pub fn drag_launcher(app: &AppHandle) -> Result<Option<(String, i32, i32)>, String> {
    let Some(win) = app.get_webview_window(LAUNCHER_LABEL) else {
        return Err("ERR_WINDOW: 浮窗不存在".to_string());
    };
    let hwnd = HWND(
        win.hwnd()
            .map_err(|e| format!("ERR_WINDOW: 无法获取浮窗句柄：{e}"))?
            .0,
    );
    unsafe {
        let _ = ReleaseCapture();
        SendMessageW(
            hwnd,
            WM_NCLBUTTONDOWN,
            Some(WPARAM(HTCAPTION as usize)),
            Some(LPARAM(0)),
        );
    }

    let Ok(pos) = win.outer_position() else {
        return Ok(None);
    };
    let Ok(size) = win.outer_size() else {
        return Ok(None);
    };
    let center_x = pos.x + size.width as i32 / 2;
    let center_y = pos.y + size.height as i32 / 2;
    let monitors = raw_monitors();
    let monitor = monitors
        .iter()
        .find(|m| rect_contains(m.monitor, center_x, center_y))
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first())
        .cloned();
    let Some(monitor) = monitor else {
        return Ok(None);
    };

    let (left, top, width, height) = monitor.work;
    let scale = win.scale_factor().unwrap_or(1.0);
    let max_x = (left + width as i32 - size.width as i32).max(left);
    let max_y = (top + height as i32 - size.height as i32).max(top);
    let x = pos.x.clamp(left, max_x);
    let y = pos.y.clamp(top, max_y);
    let _ = win.set_position(PhysicalPosition::new(x, y));

    let rel_x = ((x - left) as f64 / scale).round() as i32;
    let rel_y = ((y - top) as f64 / scale).round() as i32;
    Ok(Some((monitor.id, rel_x, rel_y)))
}

/// 强制把窗口带到前台并获取键盘焦点。
///
/// 通过全局热键或托盘唤出时，当前前台窗口属于其他进程，Windows 的前台锁定
/// 可能让普通的 `SetForegroundWindow` 静默失败；附加前台线程输入队列可绕过该限制。
fn force_foreground(hwnd: HWND) {
    unsafe {
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let current_thread = GetCurrentThreadId();
        let attached = fg_thread != 0
            && fg_thread != current_thread
            && AttachThreadInput(current_thread, fg_thread, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if attached {
            let _ = AttachThreadInput(current_thread, fg_thread, false);
        }
    }
}
