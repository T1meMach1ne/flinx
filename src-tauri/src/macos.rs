use std::ffi::{c_char, c_long, CStr};
use std::sync::atomic::{AtomicI32, Ordering};
use tauri::{AppHandle, Manager};

extern "C" {
    fn flint_frontmost(bundle: *mut c_char, capacity: usize) -> i32;
    fn flint_clipboard_change() -> c_long;
    fn flint_can_post() -> i32;
    fn flint_paste(pid: i32, change: c_long) -> i32;
}

static PREVIOUS: AtomicI32 = AtomicI32::new(0);

fn frontmost() -> i32 {
    unsafe { flint_frontmost(std::ptr::null_mut(), 0) }
}

pub fn remember_target() {
    let pid = frontmost();
    if pid != std::process::id() as i32 {
        PREVIOUS.store(pid, Ordering::Release);
    }
}

pub fn source() -> Option<String> {
    let mut buf = [0 as c_char; 512];
    // The bridge writes a terminated identifier on success only.
    if unsafe { flint_frontmost(buf.as_mut_ptr(), buf.len()) } == 0 {
        return None;
    }
    unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().ok().map(String::from)
}

pub fn change() -> c_long {
    unsafe { flint_clipboard_change() }
}

pub fn target() -> Result<i32, String> {
    if unsafe { flint_can_post() } == 0 {
        return Err("自动粘贴需要在系统设置的隐私与安全性中允许 Flint 使用辅助功能，可改用复制".into());
    }
    let pid = frontmost();
    let target = if pid == std::process::id() as i32 {
        PREVIOUS.load(Ordering::Acquire)
    } else { pid };
    if target <= 0 {
        return Err("没有可确认的粘贴目标，请先从目标应用唤出 Flint 或使用复制".into());
    }
    Ok(target)
}

pub fn paste(app: &AppHandle, pid: i32) -> Result<(), String> {
    let generation = change();
    if let Some(window) = app.get_webview_window("main") {
        window.hide().map_err(|e| e.to_string())?;
    }
    // Allow the window server to return focus; never paste into a different app.
    for _ in 0..20 {
        let active = frontmost();
        if active == pid {
            if unsafe { flint_paste(pid, generation) } != 0 {
                return Ok(());
            }
            break;
        }
        if active != std::process::id() as i32 && active != 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    super::show_main_window(app, None);
    Err("目标应用、剪贴板或辅助功能权限已变化，未发送粘贴指令".into())
}
