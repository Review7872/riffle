//! 启动子系统（架构书 §11）。
//!
//! - 快捷方式 / 可执行程序 / 文件：`ShellExecuteExW("open", ...)`
//! - UWP：`IApplicationActivationManager::ActivateApplication`
//! - 打开所在位置：`explorer.exe /select,"<path>"`

use crate::util::{wide, ComGuard};
use riffle_core::{Item, ItemKind};
use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::core::PCWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_LOCAL_SERVER};
use windows::Win32::UI::Shell::AO_NONE;
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, ShellExecuteExW,
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// 启动条目；失败返回以 `ERR_LAUNCH_FAILED` 开头的可读错误。
pub fn launch(item: &Item) -> Result<(), String> {
    match item.kind {
        ItemKind::Uwp => launch_uwp(item),
        ItemKind::Shortcut | ItemKind::Executable | ItemKind::File => launch_shell(item),
    }
}

fn launch_shell(item: &Item) -> Result<(), String> {
    let _com = ComGuard::new();

    let verb = wide("open");
    let file = wide(&item.target);

    // 快捷方式由 Shell 自行应用 .lnk 中保存的参数与工作目录，这里不重复传递
    let (params_wide, dir_wide) = if item.kind == ItemKind::Shortcut {
        (None, None)
    } else {
        (
            item.args
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(wide),
            item.working_dir
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(wide),
        )
    };

    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
    info.lpVerb = PCWSTR(verb.as_ptr());
    info.lpFile = PCWSTR(file.as_ptr());
    info.lpParameters = params_wide
        .as_ref()
        .map(|v| PCWSTR(v.as_ptr()))
        .unwrap_or(PCWSTR::null());
    info.lpDirectory = dir_wide
        .as_ref()
        .map(|v| PCWSTR(v.as_ptr()))
        .unwrap_or(PCWSTR::null());
    info.nShow = SW_SHOWNORMAL.0;

    match unsafe { ShellExecuteExW(&mut info) } {
        Ok(()) => {
            if !info.hProcess.is_invalid() {
                unsafe {
                    let _ = CloseHandle(info.hProcess);
                }
            }
            Ok(())
        }
        Err(e) => Err(format!(
            "ERR_LAUNCH_FAILED: 无法启动「{}」：{}",
            item.names.original, e
        )),
    }
}

fn launch_uwp(item: &Item) -> Result<(), String> {
    let _com = ComGuard::new();
    unsafe {
        let manager: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)
                .map_err(|e| format!("ERR_LAUNCH_FAILED: 无法创建应用激活管理器：{e}"))?;
        let aumid = wide(&item.target);
        let args = wide(item.args.as_deref().unwrap_or(""));
        manager
            .ActivateApplication(PCWSTR(aumid.as_ptr()), PCWSTR(args.as_ptr()), AO_NONE)
            .map_err(|e| {
                format!(
                    "ERR_LAUNCH_FAILED: 无法启动「{}」：{}",
                    item.names.original, e
                )
            })?;
        Ok(())
    }
}

/// 在资源管理器中定位条目所在位置。
pub fn open_containing_folder(item: &Item) -> Result<(), String> {
    if item.kind == ItemKind::Uwp {
        return Err("ERR_UNSUPPORTED: UWP 应用不支持打开所在位置".to_string());
    }
    let target = if !item.target.trim().is_empty() && std::path::Path::new(&item.target).exists() {
        item.target.clone()
    } else if !item.location.trim().is_empty() && std::path::Path::new(&item.location).exists() {
        item.location.clone()
    } else {
        return Err("ERR_PATH_NOT_FOUND: 文件位置不存在".to_string());
    };

    // explorer 的 /select,"path" 语法必须作为原始参数传递，避免被再次转义
    Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{target}\""))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("ERR_LAUNCH_FAILED: 无法打开资源管理器：{e}"))
}

// 保留 c_void 引用以免在非 Windows 目标下导入告警（当前仅支持 Windows）。
#[allow(dead_code)]
fn _unused(_: *mut c_void) {}
