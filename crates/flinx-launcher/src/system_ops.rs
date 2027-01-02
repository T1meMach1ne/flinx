use crate::{compute_pinyin, AppEntry, GitProject, LauncherError};
#[cfg(windows)]
use base64::Engine;
use std::collections::{HashMap, HashSet};
#[cfg(windows)]
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

// ---- Multi-source Windows App Indexer + Native Icon Extractor ----

const APP_ALIAS_RULES: &[(&[&str], &str)] = &[
    (&["visual studio code"], " vscode code vsc"),
    (&["google chrome"], " chrome google liulanqi"),
    (&["microsoft edge"], " edge msedge"),
    (&["wechat", "微信"], " wx wechat weixin 微信"),
    (&["windows terminal"], " wt terminal zhongduan"),
    (&["powershell"], " ps pwsh powershell"),
];

fn make_app_entry(name: String, path: String, category: &str, aliases: &str) -> AppEntry {
    let (pinyin_full, pinyin_initials) = compute_pinyin(&name);
    let mut extra_aliases = aliases.to_string();
    let lower = name.to_lowercase();
    if let Some(&(_, extra)) = APP_ALIAS_RULES
        .iter()
        .find(|&&(needles, _)| needles.iter().any(|n| lower.contains(n)))
    {
        extra_aliases.push_str(extra);
    }

    AppEntry {
        name,
        path,
        category: category.to_string(),
        aliases: extra_aliases.trim().to_string(),
        pinyin_full,
        pinyin_initials,
        icon_data_url: None,
        score: 0,
        matched_indices: Vec::new(),
    }
}

pub fn scan_installed_apps() -> Vec<AppEntry> {
    let mut entries = HashMap::<String, AppEntry>::new();

    #[cfg(windows)]
    {
        // 1. Built-in Windows system utilities (instant Pinyin + English search)
        let system_tools = [
            ("计算器", "calc.exe", "calc calculator jsq jisuanqi"),
            ("记事本", "notepad.exe", "notepad jsb jishiben"),
            ("画图", "mspaint.exe", "paint mspaint huatu ht"),
            ("任务管理器", "taskmgr.exe", "taskmgr task manager rwglq"),
            ("控制面板", "control.exe", "control panel kzmb"),
            ("系统设置", "ms-settings:", "settings shezhi sz xitongshezhi"),
            ("截图工具", "ms-screenclip:", "snipping screenshot jietu jt"),
            ("注册表编辑器", "regedit.exe", "regedit registry zcb"),
            ("文件资源管理器", "explorer.exe", "explorer files ziyuanguanliqi"),
            ("命令提示符", "cmd.exe", "cmd terminal command minglin"),
            ("Windows Terminal", "wt.exe", "wt terminal zhongduan"),
        ];
        for (name, path, aliases) in system_tools {
            entries.insert(
                name.to_lowercase(),
                make_app_entry(name.to_string(), path.to_string(), "system", aliases),
            );
        }

        // 2. Start Menu & Desktop shortcuts
        let mut dirs = Vec::new();
        if let Ok(pd) = std::env::var("ProgramData") {
            dirs.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        if let Ok(ad) = std::env::var("APPDATA") {
            dirs.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            dirs.push(PathBuf::from(profile).join("Desktop"));
        }
        if let Ok(public) = std::env::var("PUBLIC") {
            dirs.push(PathBuf::from(public).join("Desktop"));
        }
        for dir in dirs {
            collect_shortcuts(&dir, 0, 3, &mut entries);
        }

        // 3. Windows Registry App Paths (HKLM & HKCU)
        collect_registry_app_paths(&mut entries);
    }

    #[cfg(target_os = "macos")]
    {
        let mut roots = vec![
            PathBuf::from("/System/Applications"),
            PathBuf::from("/System/Applications/Utilities"),
            PathBuf::from("/Applications"),
            PathBuf::from("/Applications/Utilities"),
        ];
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(home).join("Applications"));
        }
        for dir in roots {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("app") {
                        if let Some(name) = path.file_stem().map(|s| s.to_string_lossy().to_string()) {
                            entries.insert(
                                name.to_lowercase(),
                                make_app_entry(
                                    name,
                                    path.to_string_lossy().to_string(),
                                    "app",
                                    "",
                                ),
                            );
                        }
                    }
                }
            }
        }
    }

    let mut list: Vec<AppEntry> = entries.into_values().collect();
    list.sort_by_cached_key(|a| a.name.to_lowercase());
    list
}

#[cfg(windows)]
fn is_noisy_shortcut(lower_name: &str) -> bool {
    const NOISE_KEYWORDS: &[&str] = &[
        "uninstall",
        "卸载",
        "help",
        "帮助",
        "readme",
        "说明",
        "manual",
        "手册",
        "documentation",
        "release notes",
        "license",
        "website",
        "官网",
        "changelog",
        "credits",
        "setup",
        "verifier",
        "report a bug",
        "visit ",
        "check for updates",
    ];
    NOISE_KEYWORDS.iter().any(|kw| lower_name.contains(kw))
}

#[cfg(windows)]
fn collect_shortcuts(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    out: &mut HashMap<String, AppEntry>,
) {
    if depth > max_depth {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_shortcuts(&path, depth + 1, max_depth, out);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("exe") {
                if let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().to_string()) {
                    let lower = stem.to_lowercase();
                    if is_noisy_shortcut(&lower) {
                        continue;
                    }
                    out.entry(lower).or_insert_with(|| {
                        make_app_entry(stem, path.to_string_lossy().to_string(), "app", "")
                    });
                }
            }
        }
    }
}

#[cfg(windows)]
fn collect_registry_app_paths(out: &mut HashMap<String, AppEntry>) {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
        HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
    };

    let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\0"
        .encode_utf16()
        .collect();
    let mut existing_paths: HashSet<String> =
        out.values().map(|e| e.path.to_lowercase()).collect();

    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut hkey = HKEY::default();
        let ok = unsafe {
            RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), Some(0), KEY_READ, &mut hkey).is_ok()
        };
        if !ok {
            continue;
        }

        let mut idx = 0u32;
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let status = unsafe {
                RegEnumKeyExW(
                    hkey,
                    idx,
                    Some(PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status.is_err() {
                break;
            }
            idx += 1;

            let key_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let lower_key = key_name.to_lowercase();
            if is_noisy_shortcut(&lower_key) {
                continue;
            }

            let mut sub_hkey = HKEY::default();
            let sub_w: Vec<u16> = key_name.encode_utf16().chain(std::iter::once(0)).collect();
            if unsafe {
                RegOpenKeyExW(hkey, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut sub_hkey)
                    .is_err()
            } {
                continue;
            }

            let mut val_type = REG_VALUE_TYPE(0);
            let mut val_buf = [0u8; 1024];
            let mut val_len = val_buf.len() as u32;
            let q_ok = unsafe {
                RegQueryValueExW(
                    sub_hkey,
                    PCWSTR::null(),
                    None,
                    Some(&mut val_type),
                    Some(val_buf.as_mut_ptr()),
                    Some(&mut val_len),
                )
                .is_ok()
            };
            unsafe {
                let _ = RegCloseKey(sub_hkey);
            }

            if q_ok && (val_type == REG_SZ || val_type == REG_EXPAND_SZ) && val_len >= 2 {
                let u16_slice: Vec<u16> = val_buf[..val_len as usize]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&c| u16::from_le_bytes(c))
                    .take_while(|&w| w != 0)
                    .collect();
                let exe_path = String::from_utf16_lossy(&u16_slice)
                    .trim()
                    .trim_matches('"')
                    .to_string();
                if exe_path.is_empty() || !Path::new(&exe_path).exists() {
                    continue;
                }
                let stem = key_name
                    .strip_suffix(".exe")
                    .or_else(|| key_name.strip_suffix(".EXE"))
                    .unwrap_or(&key_name)
                    .to_string();
                let dedup_key = stem.to_lowercase();
                let exe_lower = exe_path.to_lowercase();
                // Avoid duplicate if Start Menu already has an entry pointing to the same exe
                if !existing_paths.contains(&exe_lower) && !out.contains_key(&dedup_key) {
                    existing_paths.insert(exe_lower);
                    out.insert(
                        dedup_key,
                        make_app_entry(stem.clone(), exe_path, "app", &key_name),
                    );
                }
            }
        }

        unsafe {
            let _ = RegCloseKey(hkey);
        }
    }
}

/// Extract a native 32x32 Windows shell icon as a PNG data URL for any `.lnk` or `.exe` path.
#[cfg(windows)]
pub fn extract_file_icon_data_url(path: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, SelectObject, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    if path.starts_with("ms-") || !Path::new(path).exists() {
        return None;
    }

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut shfi = SHFILEINFOW::default();

    unsafe {
        let res = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || shfi.hIcon.is_invalid() {
            return None;
        }

        let mut icon_info = ICONINFO::default();
        if GetIconInfo(shfi.hIcon, &mut icon_info).is_err() {
            let _ = DestroyIcon(shfi.hIcon);
            return None;
        }

        let mut bmp = BITMAP::default();
        let got_obj = windows::Win32::Graphics::Gdi::GetObjectW(
            icon_info.hbmColor.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut std::ffi::c_void),
        );

        let mut result_url = None;
        if got_obj > 0 && bmp.bmWidth > 0 && bmp.bmHeight > 0 {
            let w = bmp.bmWidth as u32;
            let h = bmp.bmHeight as u32;
            let hdc = CreateCompatibleDC(None);
            if !hdc.is_invalid() {
                let old = SelectObject(hdc, icon_info.hbmColor.into());
                let mut bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w as i32,
                        biHeight: -(h as i32), // top-down DIB
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bgra = vec![0u8; (w * h * 4) as usize];
                let lines = GetDIBits(
                    hdc,
                    icon_info.hbmColor,
                    0,
                    h,
                    Some(bgra.as_mut_ptr() as *mut std::ffi::c_void),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                SelectObject(hdc, old);
                let _ = DeleteDC(hdc);

                if lines > 0 {
                    // Convert BGRA -> RGBA
                    let mut has_alpha = false;
                    for px in bgra.as_chunks_mut::<4>().0 {
                        px.swap(0, 2);
                        if px[3] != 0 {
                            has_alpha = true;
                        }
                    }
                    if !has_alpha {
                        for px in bgra.as_chunks_mut::<4>().0 {
                            px[3] = 255;
                        }
                    }
                    if let Some(rgba) = image::RgbaImage::from_raw(w, h, bgra) {
                        let mut png_bytes = Vec::new();
                        if image::DynamicImage::ImageRgba8(rgba)
                            .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
                            .is_ok()
                        {
                            result_url = Some(format!(
                                "data:image/png;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(png_bytes)
                            ));
                        }
                    }
                }
            }
        }

        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(icon_info.hbmColor.into());
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(icon_info.hbmMask.into());
        }
        let _ = DestroyIcon(shfi.hIcon);
        result_url
    }
}

#[cfg(not(windows))]
pub fn extract_file_icon_data_url(_path: &str) -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
pub fn mac_open(options: &[&str], target: &str) -> Result<(), LauncherError> {
    let result = Command::new("/usr/bin/open")
        .args(options)
        .arg("--")
        .arg(target)
        .output()?;
    if !result.status.success() {
        return Err(LauncherError::Process(format!(
            "无法打开 {target} ({}) {}", result.status, String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn shell_execute(verb: Option<&str>, target: &str) -> Result<(), LauncherError> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb_h = verb.map(HSTRING::from);
    let verb_ptr = verb_h
        .as_ref()
        .map(|h| PCWSTR(h.as_ptr()))
        .unwrap_or(PCWSTR::null());
    let target_h = HSTRING::from(target);

    let res = unsafe {
        ShellExecuteW(
            None,
            verb_ptr,
            PCWSTR(target_h.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = res.0 as isize;
    if code <= 32 {
        return Err(LauncherError::Process(format!(
            "无法打开 {target} (ShellExecute 错误码 {code})"
        )));
    }
    Ok(())
}

pub fn launch_path(target: &str) -> Result<(), LauncherError> {
    #[cfg(windows)]
    {
        shell_execute(Some("open"), target)?;
    }
    #[cfg(target_os = "macos")]
    {
        mac_open(&[], target)?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(target).spawn()?;
    }
    Ok(())
}

pub fn launch_as_admin(target: &str) -> Result<(), LauncherError> {
    #[cfg(windows)]
    {
        shell_execute(Some("runas"), target)?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Err(LauncherError::Process("以管理员身份启动仅支持 Windows".into()))
    }
}

pub fn open_path_in_terminal(target: &str) -> Result<(), LauncherError> {
    let p = Path::new(target);
    let dir = if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().map(|d| d.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
    };
    open_project_with(&dir.to_string_lossy(), "terminal")
}


// ---- Git Workspace Indexer ----

pub fn scan_git_projects(roots: &[String]) -> Vec<GitProject> {
    let mut results = Vec::new();
    let mut seen = HashSet::new();

    for root in roots {
        let p = Path::new(root.trim());
        if !p.exists() || !p.is_dir() {
            continue;
        }
        collect_git_repos(p, 0, 2, &mut seen, &mut results);
    }

    results.sort_by_cached_key(|a| a.name.to_lowercase());
    results.truncate(120);
    results
}

fn collect_git_repos(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<GitProject>,
) {
    if depth > max_depth {
        return;
    }
    if dir.join(".git").exists() {
        let full = dir.to_string_lossy().to_string();
        if seen.insert(full.clone()) {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| full.clone());
            let parent = dir
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let (pinyin_full, pinyin_initials) = compute_pinyin(&name);
            out.push(GitProject {
                name,
                path: full,
                parent,
                pinyin_full,
                pinyin_initials,
                score: 0,
                matched_indices: Vec::new(),
            });
        }
        return;
    }
    if depth == max_depth {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if name.starts_with('.') || name == "node_modules" || name == "target" {
                continue;
            }
        }
        collect_git_repos(&path, depth + 1, max_depth, seen, out);
    }
}

pub fn open_project_with(path: &str, tool: &str) -> Result<(), LauncherError> {
    match tool {
        "vscode" => {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                Command::new("cmd")
                    .args(["/C", "code", path])
                    .creation_flags(0x08000000)
                    .spawn()?;
            }
            #[cfg(target_os = "macos")]
            mac_open(&["-a", "Visual Studio Code"], path)?;
            #[cfg(not(any(windows, target_os = "macos")))]
            Command::new("code").arg(path).spawn()?;
        }
        "cursor" => {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                Command::new("cmd")
                    .args(["/C", "cursor", path])
                    .creation_flags(0x08000000)
                    .spawn()?;
            }
            #[cfg(target_os = "macos")]
            mac_open(&["-a", "Cursor"], path)?;
            #[cfg(not(any(windows, target_os = "macos")))]
            Command::new("cursor").arg(path).spawn()?;
        }
        "terminal" => {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                if Command::new("wt").args(["-d", path]).spawn().is_err() {
                    Command::new("cmd")
                        .args([
                            "/C",
                            "start",
                            "powershell",
                            "-NoExit",
                            "-Command",
                            &format!("Set-Location '{}'", path),
                        ])
                        .creation_flags(0x08000000)
                        .spawn()?;
                }
            }
            #[cfg(target_os = "macos")]
            mac_open(&["-a", "Terminal"], path)?;
            #[cfg(all(unix, not(target_os = "macos")))]
            Command::new("x-terminal-emulator").current_dir(path).spawn()?;
        }
        _ => {
            launch_path(path)?;
        }
    }
    Ok(())
}
