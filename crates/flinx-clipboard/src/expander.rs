#[cfg(windows)]
use crate::{
    get_foreground_app_name, read_system_clipboard, sha256_hex, simulate_paste,
    write_text_to_clipboard, CapturedClipboard,
};
use chrono::Local;
use std::sync::{Arc, Mutex, RwLock};
#[cfg(windows)]
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ExpanderEntry {
    pub id: i64,
    pub keyword: String,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct ExpanderConfig {
    pub enabled: bool,
    pub prefix: String,
    pub ignored_apps: Vec<String>,
    pub entries: Vec<ExpanderEntry>,
}

impl Default for ExpanderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            prefix: ";".to_string(),
            ignored_apps: vec![
                "flinx.exe".to_string(),
                "1password.exe".to_string(),
                "bitwarden.exe".to_string(),
                "keepass.exe".to_string(),
                "keepassxc.exe".to_string(),
                "lastpass.exe".to_string(),
            ],
            entries: Vec::new(),
        }
    }
}

/// Expand snippet variables (`{{date}}`, `{{time}}`, `{{datetime}}`, `{{uuid}}`, `{{clipboard}}`, `{{cursor}}`).
/// Returns `(expanded_text_without_cursor_marker, cursor_left_steps)`.
pub fn expand_with_cursor(body: &str, clipboard_text: Option<&str>) -> (String, usize) {
    let now = Local::now();
    let mut text = body
        .replace("{{date}}", &now.format("%Y-%m-%d").to_string())
        .replace("{{time}}", &now.format("%H:%M:%S").to_string())
        .replace("{{datetime}}", &now.format("%Y-%m-%d %H:%M:%S").to_string());

    if text.contains("{{uuid}}") {
        text = text.replace("{{uuid}}", &Uuid::new_v4().to_string());
    }

    if text.contains("{{clipboard}}") {
        text = text.replace("{{clipboard}}", clipboard_text.unwrap_or(""));
    }

    if let Some(pos) = text.find("{{cursor}}") {
        let before = &text[..pos];
        let after = &text[pos + "{{cursor}}".len()..];
        let left_steps = after.chars().count();
        (format!("{before}{after}"), left_steps)
    } else {
        (text, 0)
    }
}

/// Match the tail of the typed buffer (right before Space/Tab delimiter) against configured snippets.
/// Returns `(chars_to_erase_excluding_delimiter, matched_entry)`.
pub fn match_expander_buffer(
    buffer: &str,
    prefix: &str,
    entries: &[ExpanderEntry],
) -> Option<(usize, ExpanderEntry)> {
    if buffer.is_empty() {
        return None;
    }
    let clean_prefix = if prefix.trim().is_empty() {
        ";"
    } else {
        prefix.trim()
    };

    // Match longest trigger first to avoid prefix shadowing
    let mut best: Option<(usize, &ExpanderEntry)> = None;
    for entry in entries {
        let kw = entry.keyword.trim();
        if kw.is_empty() {
            continue;
        }
        let first_ch = kw.chars().next().unwrap_or('a');
        let trigger = if matches!(first_ch, ';' | '/' | '!' | ':' | '@' | '\\') {
            kw.to_string()
        } else {
            format!("{clean_prefix}{kw}")
        };

        if buffer.ends_with(&trigger) {
            let start_idx = buffer.len() - trigger.len();
            // Ensure trigger begins at start of buffer or right after whitespace/delimiter
            let boundary_ok = start_idx == 0
                || buffer[..start_idx]
                    .chars()
                    .next_back()
                    .map(|c| c.is_whitespace() || matches!(c, '(' | '[' | '{' | ',' | '.'))
                    .unwrap_or(true);
            if boundary_ok {
                let char_len = trigger.chars().count();
                if best.map(|(l, _)| char_len > l).unwrap_or(true) {
                    best = Some((char_len, entry));
                }
            }
        }
    }

    best.map(|(len, e)| (len, e.clone()))
}

#[cfg(windows)]
mod win_hook {
    use super::*;
    use std::sync::OnceLock;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_LEFT, VK_LSHIFT, VK_MENU, VK_RETURN, VK_RSHIFT,
        VK_SHIFT, VK_SPACE, VK_TAB,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
        KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
    };

    struct HookGlobals {
        config: Arc<RwLock<ExpanderConfig>>,
        ignore_hash: Arc<Mutex<Option<String>>>,
        buffer: Mutex<String>,
        on_expanded: Arc<dyn Fn(i64, String) + Send + Sync>,
    }

    static GLOBALS: OnceLock<HookGlobals> = OnceLock::new();

    fn is_vk_down(vk: VIRTUAL_KEY) -> bool {
        unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
    }

    fn vk_to_ascii(vk: u32, shift: bool) -> Option<char> {
        match vk {
            0x30..=0x39 => {
                let digits = b"0123456789";
                let shifted = b")!@#$%^&*(";
                let i = (vk - 0x30) as usize;
                Some(if shift { shifted[i] } else { digits[i] } as char)
            }
            0x41..=0x5A => {
                let base = (vk - 0x41) as u8;
                Some((if shift { b'A' + base } else { b'a' + base }) as char)
            }
            0xBA => Some(if shift { ':' } else { ';' }), // VK_OEM_1
            0xBF => Some(if shift { '?' } else { '/' }), // VK_OEM_2
            0xBD => Some(if shift { '_' } else { '-' }), // VK_OEM_MINUS
            0xBE => Some(if shift { '>' } else { '.' }), // VK_OEM_PERIOD
            0xBC => Some(if shift { '<' } else { ',' }), // VK_OEM_COMMA
            0xDC => Some(if shift { '|' } else { '\\' }), // VK_OEM_5
            _ => None,
        }
    }

    fn send_vk_repeat(vk: VIRTUAL_KEY, count: usize) {
        if count == 0 {
            return;
        }
        let mut inputs = Vec::with_capacity(count * 2);
        for _ in 0..count {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: Default::default(),
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }
        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    unsafe extern "system" fn ll_keyboard_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0 && (wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN) {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            // Ignore our own or other injected keystrokes
            if (kb.flags.0 & LLKHF_INJECTED.0) == 0 {
                if let Some(g) = GLOBALS.get() {
                    let ctrl = is_vk_down(VK_CONTROL);
                    let alt = is_vk_down(VK_MENU);
                    let shift = is_vk_down(VK_SHIFT)
                        || is_vk_down(VK_LSHIFT)
                        || is_vk_down(VK_RSHIFT);

                    if ctrl || alt {
                        if let Ok(mut b) = g.buffer.lock() {
                            b.clear();
                        }
                    } else {
                        let vk = kb.vkCode;
                        if vk == VK_BACK.0 as u32 {
                            if let Ok(mut b) = g.buffer.lock() {
                                b.pop();
                            }
                        } else if vk == VK_SPACE.0 as u32 || vk == VK_TAB.0 as u32 {
                            let snapshot = g
                                .buffer
                                .lock()
                                .map(|mut b| {
                                    let s = b.clone();
                                    b.clear();
                                    s
                                })
                                .unwrap_or_default();

                            if !snapshot.is_empty() {
                                if let Ok(cfg) = g.config.read() {
                                    if cfg.enabled {
                                        if let Some((erase_len, entry)) = match_expander_buffer(
                                            &snapshot,
                                            &cfg.prefix,
                                            &cfg.entries,
                                        ) {
                                            let ignored = cfg.ignored_apps.clone();
                                            let ig_hash = Arc::clone(&g.ignore_hash);
                                            let cb = Arc::clone(&g.on_expanded);
                                            std::thread::spawn(move || {
                                                // Skip Flinx itself and password managers
                                                if let Some(fg) = get_foreground_app_name() {
                                                    let lower = fg.to_lowercase();
                                                    if lower == "flinx.exe"
                                                        || ignored
                                                            .iter()
                                                            .any(|ig| ig.to_lowercase() == lower)
                                                    {
                                                        return;
                                                    }
                                                }
                                                std::thread::sleep(Duration::from_millis(22));
                                                // Erase typed trigger + Space/Tab delimiter
                                                send_vk_repeat(VK_BACK, erase_len + 1);
                                                std::thread::sleep(Duration::from_millis(18));

                                                let prev_clip = match read_system_clipboard() {
                                                    Ok(Some(CapturedClipboard::Text(t))) => Some(t),
                                                    _ => None,
                                                };
                                                let (expanded, left_steps) =
                                                    expand_with_cursor(&entry.body, prev_clip.as_deref());
                                                let h = sha256_hex(expanded.as_bytes());
                                                if let Ok(mut guard) = ig_hash.lock() {
                                                    *guard = Some(h);
                                                }
                                                if write_text_to_clipboard(&expanded).is_ok() {
                                                    std::thread::sleep(Duration::from_millis(12));
                                                    let _ = simulate_paste();
                                                    if left_steps > 0 && left_steps <= 120 {
                                                        std::thread::sleep(Duration::from_millis(25));
                                                        send_vk_repeat(VK_LEFT, left_steps);
                                                    }
                                                    cb(entry.id, entry.keyword);

                                                    // Restore previous system clipboard text without polluting history
                                                    if let Some(orig) = prev_clip {
                                                        std::thread::sleep(Duration::from_millis(180));
                                                        let orig_hash = sha256_hex(orig.as_bytes());
                                                        if let Ok(mut guard) = ig_hash.lock() {
                                                            *guard = Some(orig_hash);
                                                        }
                                                        let _ = write_text_to_clipboard(&orig);
                                                    }
                                                }
                                            });
                                        }
                                    }
                                }
                            }
                        } else if vk == VK_RETURN.0 as u32 || vk == 0x1B || (0x21..=0x28).contains(&vk)
                        {
                            // Enter, Esc, Arrows, Home/End/PgUp/PgDn clear buffer
                            if let Ok(mut b) = g.buffer.lock() {
                                b.clear();
                            }
                        } else if let Some(ch) = vk_to_ascii(vk, shift) {
                            if let Ok(mut b) = g.buffer.lock() {
                                b.push(ch);
                                if b.len() > 48 {
                                    let drain = b.len() - 48;
                                    b.drain(..drain);
                                }
                            }
                        }
                    }
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    pub fn start(
        config: Arc<RwLock<ExpanderConfig>>,
        ignore_hash: Arc<Mutex<Option<String>>>,
        on_expanded: Arc<dyn Fn(i64, String) + Send + Sync>,
    ) {
        if GLOBALS
            .set(HookGlobals {
                config,
                ignore_hash,
                buffer: Mutex::new(String::with_capacity(64)),
                on_expanded,
            })
            .is_err()
        {
            return; // already started
        }

        std::thread::spawn(|| unsafe {
            let hmod = GetModuleHandleW(None).ok();
            let Ok(hook) = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(ll_keyboard_proc),
                hmod.map(|m| m.into()),
                0,
            ) else {
                return;
            };
            let _keep_hook = hook;
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }
}

pub fn start_text_expander(
    config: Arc<RwLock<ExpanderConfig>>,
    ignore_hash: Arc<Mutex<Option<String>>>,
    on_expanded: Arc<dyn Fn(i64, String) + Send + Sync>,
) {
    #[cfg(windows)]
    win_hook::start(config, ignore_hash, on_expanded);
    #[cfg(not(windows))]
    {
        let _ = (config, ignore_hash, on_expanded);
    }
}
