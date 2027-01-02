use crate::{compute_pinyin, smart_match, LauncherError};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::path::Path;
#[cfg(windows)]
use std::process::Command;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowEntry {
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub pid: u32,
    pub is_topmost: bool,
    pub is_minimized: bool,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub matched_indices: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemCommandEntry {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub keywords: String,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub matched_indices: Vec<usize>,
}

const SYSTEM_COMMANDS: &[(&str, &str, &str, &str)] = &[
    (
        "lock",
        "锁定电脑 (Lock Screen)",
        "立即锁定当前 Windows 会话",
        "lock screen suoping sp 锁屏 锁定",
    ),
    (
        "screen_off",
        "关闭显示器 (熄屏)",
        "保持后台运行并立即关闭屏幕背光",
        "screen off sleep display monitor xiping xp 熄屏 关屏",
    ),
    (
        "empty_trash",
        "清空回收站 (Empty Recycle Bin)",
        "静默清空系统回收站并释放磁盘空间",
        "empty trash recycle bin qingkong huishouzhan hsz 清空回收站 垃圾桶",
    ),
    (
        "toggle_system_theme",
        "切换 Windows 深色 / 浅色模式",
        "一键反转系统与应用深浅色主题",
        "dark light theme mode qiehuan shense qianse 深色 浅色 暗黑模式",
    ),
    (
        "flush_dns",
        "刷新 DNS 缓存 (Flush DNS)",
        "执行 ipconfig /flushdns 清理本地域名缓存",
        "flush dns ipconfig network shuaxin 刷新dns 网络",
    ),
    (
        "vol_mute",
        "切换系统静音 (Mute)",
        "一键静音或恢复系统音量",
        "mute audio sound volume jingyin jy 静音 音量",
    ),
    (
        "vol_up",
        "调高系统音量 (+Volume)",
        "增加系统主音量",
        "volume up louder yinliang 音量增加 调大音量",
    ),
    (
        "vol_down",
        "调低系统音量 (-Volume)",
        "降低系统主音量",
        "volume down quieter yinliang 音量降低 调小音量",
    ),
];

pub fn builtin_system_commands() -> Vec<SystemCommandEntry> {
    if !cfg!(windows) {
        return Vec::new();
    }
    SYSTEM_COMMANDS
        .iter()
        .map(|&(id, title, subtitle, keywords)| SystemCommandEntry {
            id: id.to_string(),
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            keywords: keywords.to_string(),
            score: 0,
            matched_indices: Vec::new(),
        })
        .collect()
}

fn cached_system_commands() -> &'static [(SystemCommandEntry, String, String)] {
    static CACHE: OnceLock<Vec<(SystemCommandEntry, String, String)>> = OnceLock::new();
    CACHE.get_or_init(|| {
        builtin_system_commands()
            .into_iter()
            .map(|cmd| {
                let (py_full, py_init) = compute_pinyin(&cmd.title);
                (cmd, py_full, py_init)
            })
            .collect()
    })
}

pub fn search_system_commands(query: &str) -> Vec<SystemCommandEntry> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<SystemCommandEntry> = cached_system_commands()
        .iter()
        .filter_map(|(cmd, py_full, py_init)| {
            let m = smart_match(q, &cmd.title, py_full, py_init, &cmd.keywords)?;
            let mut matched = cmd.clone();
            matched.score = m.score;
            matched.matched_indices = m.matched_indices;
            Some(matched)
        })
        .collect();
    scored.sort_by_key(|b| std::cmp::Reverse(b.score));
    scored.truncate(6);
    scored
}

pub fn execute_system_command(cmd_id: &str) -> Result<String, LauncherError> {
    if !cfg!(windows) {
        return Err(LauncherError::Process("此系统命令仅支持 Windows".into()));
    }
    match cmd_id {
        "lock" => {
            #[cfg(windows)]
            unsafe {
                windows::Win32::System::Shutdown::LockWorkStation()
                    .map_err(|e| LauncherError::Process(format!("锁屏失败: {e}")))?;
            }
            Ok("已锁定电脑".to_string())
        }
        "screen_off" => {
            #[cfg(windows)]
            {
                use windows::Win32::Foundation::{LPARAM, WPARAM};
                use windows::Win32::UI::WindowsAndMessaging::{
                    PostMessageW, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND,
                };
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND_BROADCAST),
                            WM_SYSCOMMAND,
                            WPARAM(SC_MONITORPOWER as usize),
                            LPARAM(2),
                        );
                    }
                });
            }
            Ok("正在关闭显示器".to_string())
        }
        "empty_trash" => {
            #[cfg(windows)]
            unsafe {
                use windows::core::PCWSTR;
                use windows::Win32::UI::Shell::{
                    SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
                };
                let _ = SHEmptyRecycleBinW(
                    None,
                    PCWSTR::null(),
                    SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
                );
            }
            Ok("已清空回收站".to_string())
        }
        "toggle_system_theme" => {
            #[cfg(windows)]
            {
                let next_mode = toggle_windows_dark_mode()?;
                Ok(format!("已切换 Windows 系统为{next_mode}模式"))
            }
            #[cfg(not(windows))]
            Ok("仅 Windows 支持系统深浅色一键切换".to_string())
        }
        "flush_dns" => {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let out = Command::new("ipconfig")
                    .arg("/flushdns")
                    .creation_flags(0x08000000)
                    .output()?;
                if out.status.success() {
                    Ok("DNS 缓存已刷新".to_string())
                } else {
                    Err(LauncherError::Process("刷新 DNS 失败".to_string()))
                }
            }
            #[cfg(not(windows))]
            Ok("DNS 刷新仅在 Windows 上执行".to_string())
        }
        "vol_mute" => {
            send_media_vk(0xAD); // VK_VOLUME_MUTE
            Ok("已切换静音状态".to_string())
        }
        "vol_up" => {
            send_media_vk(0xAF); // VK_VOLUME_UP
            send_media_vk(0xAF);
            Ok("已调高系统音量".to_string())
        }
        "vol_down" => {
            send_media_vk(0xAE); // VK_VOLUME_DOWN
            send_media_vk(0xAE);
            Ok("已调低系统音量".to_string())
        }
        _ => Err(LauncherError::Process(format!("未知系统命令: {cmd_id}"))),
    }
}

#[cfg(windows)]
fn send_media_vk(vk: u16) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    };
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: Default::default(),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
fn send_media_vk(_vk: u16) {}

#[cfg(windows)]
fn toggle_windows_dark_mode() -> Result<&'static str, LauncherError> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_READ, KEY_WRITE, REG_DWORD, REG_VALUE_TYPE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

    let subkey: Vec<u16> =
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
            .encode_utf16()
            .collect();
    let apps_val: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let sys_val: Vec<u16> = "SystemUsesLightTheme\0".encode_utf16().collect();

    unsafe {
        let mut hkey = HKEY::default();
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_READ | KEY_WRITE,
            &mut hkey,
        )
        .ok()
        .map_err(|e| LauncherError::Process(format!("打开主题注册表失败: {e}")))?;

        let mut cur: u32 = 0;
        let mut val_type = REG_VALUE_TYPE(0);
        let mut size = std::mem::size_of::<u32>() as u32;
        let _ = RegQueryValueExW(
            hkey,
            PCWSTR(apps_val.as_ptr()),
            None,
            Some(&mut val_type),
            Some(&mut cur as *mut u32 as *mut u8),
            Some(&mut size),
        );

        let next: u32 = if cur == 0 { 1 } else { 0 };
        let bytes = next.to_le_bytes();
        let _ = RegSetValueExW(hkey, PCWSTR(apps_val.as_ptr()), Some(0), REG_DWORD, Some(&bytes));
        let _ = RegSetValueExW(hkey, PCWSTR(sys_val.as_ptr()), Some(0), REG_DWORD, Some(&bytes));
        let _ = RegCloseKey(hkey);

        let param: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(param.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            1000,
            None,
        );

        Ok(if next == 0 { "深色" } else { "浅色" })
    }
}

// ---- Window Switcher & Lightweight Window Snap/Tiling ----

#[cfg(windows)]
pub fn list_open_windows() -> Vec<WindowEntry> {
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST,
    };

    struct CollectCtx {
        self_pid: u32,
        entries: Vec<WindowEntry>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut CollectCtx);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return BOOL(1);
        }

        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return BOOL(1);
        }
        let mut title_buf = vec![0u16; (len as usize) + 2];
        let copied = GetWindowTextW(hwnd, &mut title_buf);
        if copied <= 0 {
            return BOOL(1);
        }
        let title = String::from_utf16_lossy(&title_buf[..copied as usize])
            .trim()
            .to_string();
        if title.is_empty() || title == "Program Manager" || title == "Windows Input Experience" {
            return BOOL(1);
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == ctx.self_pid {
            return BOOL(1);
        }

        let mut process_name = String::new();
        if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut pbuf = [0u16; 512];
            let mut plen = pbuf.len() as u32;
            if QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(pbuf.as_mut_ptr()),
                &mut plen,
            )
            .is_ok()
                && plen > 0
            {
                let full = String::from_utf16_lossy(&pbuf[..plen as usize]);
                if let Some(name) = Path::new(&full).file_name() {
                    process_name = name.to_string_lossy().to_string();
                }
            }
            let _ = CloseHandle(handle);
        }

        let lower_proc = process_name.to_lowercase();
        if lower_proc == "textinputhost.exe"
            || lower_proc == "applicationframehost.exe" && title == "Settings"
        {
            return BOOL(1);
        }

        ctx.entries.push(WindowEntry {
            hwnd: hwnd.0 as isize,
            title,
            process_name,
            pid,
            is_topmost: (ex_style & WS_EX_TOPMOST.0) != 0,
            is_minimized: IsIconic(hwnd).as_bool(),
            score: 0,
            matched_indices: Vec::new(),
        });
        BOOL(1)
    }

    let mut ctx = CollectCtx {
        self_pid: std::process::id(),
        entries: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut CollectCtx as isize));
    }
    ctx.entries
}

#[cfg(not(windows))]
pub fn list_open_windows() -> Vec<WindowEntry> {
    Vec::new()
}

pub fn search_open_windows(query: &str, limit: usize) -> Vec<WindowEntry> {
    let all = list_open_windows();
    let q = query.trim();
    if q.is_empty() {
        return all.into_iter().take(limit).collect();
    }
    let mut scored: Vec<WindowEntry> = all
        .into_iter()
        .filter_map(|mut w| {
            let (py_full, py_init) = compute_pinyin(&w.title);
            let proc_alias = w.process_name.strip_suffix(".exe").unwrap_or(&w.process_name);
            let m = smart_match(q, &w.title, &py_full, &py_init, proc_alias)?;
            w.score = m.score;
            w.matched_indices = m.matched_indices;
            Some(w)
        })
        .collect();
    scored.sort_by_key(|b| std::cmp::Reverse(b.score));
    scored.truncate(limit);
    scored
}

#[cfg(windows)]
pub fn activate_window(hwnd_raw: isize) -> Result<(), LauncherError> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn activate_window(_hwnd_raw: isize) -> Result<(), LauncherError> {
    Err(LauncherError::Process("窗口切换仅支持 Windows".into()))
}

#[cfg(windows)]
pub fn perform_window_action(hwnd_raw: isize, action: &str) -> Result<String, LauncherError> {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, PostMessageW, SetForegroundWindow, SetWindowPos, ShowWindow, GWL_EXSTYLE,
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_MAXIMIZE,
        SW_RESTORE, WM_CLOSE, WS_EX_TOPMOST,
    };

    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        match action {
            "activate" => {
                activate_window(hwnd_raw)?;
                Ok("已切换至目标窗口".to_string())
            }
            "topmost" => {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                let was_top = (ex & WS_EX_TOPMOST.0) != 0;
                let flag = if was_top { HWND_NOTOPMOST } else { HWND_TOPMOST };
                let _ = SetWindowPos(hwnd, Some(flag), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                Ok(if was_top {
                    "已取消窗口置顶".to_string()
                } else {
                    "已将窗口置顶 (Always on Top)".to_string()
                })
            }
            "maximize" => {
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                let _ = SetForegroundWindow(hwnd);
                Ok("已最大化窗口".to_string())
            }
            "left" | "right" | "center" => {
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                    return Err(LauncherError::Process("无法获取显示器工作区".to_string()));
                }
                let rc = info.rcWork;
                let w = rc.right - rc.left;
                let h = rc.bottom - rc.top;
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let (x, y, nw, nh) = match action {
                    "left" => (rc.left, rc.top, w / 2, h),
                    "right" => (rc.left + w / 2, rc.top, w - w / 2, h),
                    _ => {
                        let cw = (w as f64 * 0.80) as i32;
                        let ch = (h as f64 * 0.82) as i32;
                        (rc.left + (w - cw) / 2, rc.top + (h - ch) / 2, cw, ch)
                    }
                };
                let _ = SetWindowPos(hwnd, None, x, y, nw, nh, SWP_NOZORDER);
                let _ = SetForegroundWindow(hwnd);
                Ok(match action {
                    "left" => "已贴靠至左半屏".to_string(),
                    "right" => "已贴靠至右半屏".to_string(),
                    _ => "已居中调整窗口".to_string(),
                })
            }
            "close" => {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                Ok("已发送关闭窗口指令".to_string())
            }
            _ => Err(LauncherError::Process(format!("未知窗口动作: {action}"))),
        }
    }
}

#[cfg(not(windows))]
pub fn perform_window_action(_hwnd_raw: isize, _action: &str) -> Result<String, LauncherError> {
    Err(LauncherError::Process("窗口管理仅支持 Windows".into()))
}

// ---- File Dialog Quick Switch (Ctrl+G) ----

#[cfg(windows)]
pub fn get_foreground_hwnd_and_class() -> Option<(isize, String)> {
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut buf = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut buf);
        let cls = if n > 0 {
            String::from_utf16_lossy(&buf[..n as usize])
        } else {
            String::new()
        };
        Some((hwnd.0 as isize, cls))
    }
}

#[cfg(not(windows))]
pub fn get_foreground_hwnd_and_class() -> Option<(isize, String)> {
    None
}

#[cfg(windows)]
pub fn is_file_dialog_hwnd(hwnd_raw: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, IsWindow};
    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let mut buf = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut buf);
        if n <= 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..n as usize]);
        cls == "#32770"
    }
}

#[cfg(not(windows))]
pub fn is_file_dialog_hwnd(_hwnd_raw: isize) -> bool {
    false
}

/// Query currently open Windows Explorer folder paths via Shell.Application COM.
#[cfg(windows)]
pub fn list_open_explorer_folders() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    let ps = r#"
        $shell = New-Object -ComObject Shell.Application
        foreach ($w in $shell.Windows()) {
            try {
                $p = $w.Document.Folder.Self.Path
                if ($p -and (Test-Path -LiteralPath $p)) { Write-Output $p }
            } catch {}
        }
    "#;
    let Ok(out) = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(0x08000000)
        .output()
    else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let p = line.trim();
        if !p.is_empty() && Path::new(p).is_dir() && !dirs.iter().any(|x| x == p) {
            dirs.push(p.to_string());
        }
    }
    dirs
}

#[cfg(not(windows))]
pub fn list_open_explorer_folders() -> Vec<String> {
    Vec::new()
}

/// Inject a directory path directly into a Windows Open/Save file dialog (`#32770`).
#[cfg(windows)]
pub fn jump_file_dialog_to_path(dialog_hwnd_raw: isize, raw_path: &str) -> Result<String, LauncherError> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GetClassNameW, GetDlgItem, SendMessageW, SetForegroundWindow,
        WM_COMMAND, WM_SETTEXT,
    };

    let p = Path::new(raw_path.trim());
    let target_dir = if p.is_dir() {
        p.to_path_buf()
    } else if let Some(parent) = p.parent() {
        parent.to_path_buf()
    } else {
        return Err(LauncherError::Process("目标路径无效".to_string()));
    };
    let dir_str = target_dir.to_string_lossy().to_string();

    if !is_file_dialog_hwnd(dialog_hwnd_raw) {
        return Err(LauncherError::Process(
            "未检测到活动的系统「打开/保存」文件对话框".to_string(),
        ));
    }

    let dialog = HWND(dialog_hwnd_raw as *mut std::ffi::c_void);

    unsafe extern "system" fn find_edit_cb(child: HWND, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam.0 as *mut Option<HWND>);
        let mut cls = [0u16; 64];
        let n = GetClassNameW(child, &mut cls);
        if n > 0 && String::from_utf16_lossy(&cls[..n as usize]).eq_ignore_ascii_case("Edit") {
            *out = Some(child);
            return BOOL(0); // stop
        }
        BOOL(1)
    }

    unsafe {
        let mut edit_hwnd: Option<HWND> = None;
        // Standard File Name ComboBoxEx32 (id 1148) -> child Edit
        if let Ok(combo) = GetDlgItem(Some(dialog), 1148) {
            let mut cls = [0u16; 64];
            let n = GetClassNameW(combo, &mut cls);
            if n > 0 && String::from_utf16_lossy(&cls[..n as usize]).eq_ignore_ascii_case("Edit") {
                edit_hwnd = Some(combo);
            } else {
                let _ = EnumChildWindows(
                    Some(combo),
                    Some(find_edit_cb),
                    LPARAM(&mut edit_hwnd as *mut Option<HWND> as isize),
                );
            }
        }
        // Fallback: enumerate all children of dialog for Edit control
        if edit_hwnd.is_none() {
            let _ = EnumChildWindows(
                Some(dialog),
                Some(find_edit_cb),
                LPARAM(&mut edit_hwnd as *mut Option<HWND> as isize),
            );
        }

        let edit = edit_hwnd.ok_or_else(|| {
            LauncherError::Process("未能定位文件对话框的路径输入框".to_string())
        })?;

        let _ = SetForegroundWindow(dialog);
        std::thread::sleep(std::time::Duration::from_millis(60));

        let wide: Vec<u16> = dir_str.encode_utf16().chain(std::iter::once(0)).collect();
        SendMessageW(edit, WM_SETTEXT, Some(WPARAM(0)), Some(LPARAM(wide.as_ptr() as isize)));
        std::thread::sleep(std::time::Duration::from_millis(35));

        // Send a single IDOK command to navigate the #32770 dialog into `dir_str` without double-submitting
        let _ = SendMessageW(dialog, WM_COMMAND, Some(WPARAM(1)), Some(LPARAM(0)));
    }

    Ok(format!("已将文件对话框跳转至 {dir_str}"))
}

#[cfg(not(windows))]
pub fn jump_file_dialog_to_path(
    _dialog_hwnd_raw: isize,
    _raw_path: &str,
) -> Result<String, LauncherError> {
    Err(LauncherError::Process("仅 Windows 支持文件对话框跳转".to_string()))
}
