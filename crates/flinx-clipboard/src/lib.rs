use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ClipboardError {
    #[error("Clipboard error: {0}")]
    Arboard(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomRedactRule {
    pub name: String,
    pub pattern: String,
    pub replacement: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactResult {
    pub redacted: String,
    pub hit_count: usize,
    pub matched_rules: Vec<String>,
}

struct RedactRule {
    name: &'static str,
    pattern: Regex,
    replacement: &'static str,
}

fn builtin_rules() -> &'static [RedactRule] {
    static RULES: OnceLock<Vec<RedactRule>> = OnceLock::new();
    RULES.get_or_init(|| {
        vec![
            RedactRule {
                name: "Private Key Block",
                pattern: Regex::new(
                    r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----",
                )
                .unwrap(),
                replacement: "[REDACTED_PRIVATE_KEY]",
            },
            RedactRule {
                name: "API Key (sk-/ghp_/AIza/AKIA/xox)",
                pattern: Regex::new(
                    r"\b(?:sk-(?:proj-|ant-|live-|test-)?[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|AIza[0-9A-Za-z_-]{35}|AKIA[0-9A-Z]{16}|xox[baprs]-[0-9A-Za-z-]{10,})\b",
                )
                .unwrap(),
                replacement: "[REDACTED_API_KEY]",
            },
            RedactRule {
                name: "JWT Token",
                pattern: Regex::new(
                    r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b",
                )
                .unwrap(),
                replacement: "[REDACTED_JWT]",
            },
            RedactRule {
                name: "Bearer Token",
                pattern: Regex::new(r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{16,}\b").unwrap(),
                replacement: "Bearer [REDACTED_TOKEN]",
            },
            RedactRule {
                name: "Database / Auth URL",
                pattern: Regex::new(
                    r"\b(?:postgres(?:ql)?|mysql|mariadb|mongodb(?:\+srv)?|redis|amqp)://[^:\s/@]+:[^@\s/]+@",
                )
                .unwrap(),
                replacement: "[REDACTED_DB_AUTH]@",
            },
            RedactRule {
                name: "Private IPv4",
                pattern: Regex::new(
                    r"\b(?:10\.\d{1,3}\.\d{1,3}\.\d{1,3}|172\.(?:1[6-9]|2\d|3[0-1])\.\d{1,3}\.\d{1,3}|192\.168\.\d{1,3}\.\d{1,3})\b",
                )
                .unwrap(),
                replacement: "[REDACTED_IP]",
            },
            RedactRule {
                name: "Email",
                pattern: Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b").unwrap(),
                replacement: "[REDACTED_EMAIL]",
            },
            RedactRule {
                name: "CN Mobile",
                pattern: Regex::new(r"\b1[3-9]\d{9}\b").unwrap(),
                replacement: "[REDACTED_PHONE]",
            },
        ]
    })
}

/// Redact common secrets and PII before pasting into AI tools or chat.
pub fn redact_sensitive(input: &str) -> RedactResult {
    redact_with_custom_rules(input, &[])
}

fn cached_custom_regex(pattern: &str) -> Option<Regex> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Regex>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut map) = cache.lock() {
        if let Some(existing) = map.get(pattern) {
            return existing.clone();
        }
        let compiled = Regex::new(pattern).ok();
        if map.len() >= 128 {
            map.clear();
        }
        map.insert(pattern.to_string(), compiled.clone());
        return compiled;
    }
    Regex::new(pattern).ok()
}

pub fn redact_with_custom_rules(input: &str, custom_rules: &[CustomRedactRule]) -> RedactResult {
    let mut output = input.to_string();
    let mut hit_count = 0;
    let mut matched_rules = Vec::new();

    for rule in builtin_rules() {
        let mut count = 0usize;
        let replaced = rule.pattern.replace_all(&output, |_: &regex::Captures| {
            count += 1;
            rule.replacement
        });
        if count > 0 {
            hit_count += count;
            matched_rules.push(rule.name.to_string());
            let next = replaced.into_owned();
            output = next;
        }
    }

    for custom in custom_rules {
        if custom.pattern.trim().is_empty() {
            continue;
        }
        if let Some(re) = cached_custom_regex(&custom.pattern) {
            let repl = if custom.replacement.is_empty() {
                "[REDACTED]"
            } else {
                custom.replacement.as_str()
            };
            let mut count = 0usize;
            let replaced = re.replace_all(&output, |_: &regex::Captures| {
                count += 1;
                repl
            });
            if count > 0 {
                hit_count += count;
                matched_rules.push(custom.name.clone());
                let next = replaced.into_owned();
                output = next;
            }
        }
    }

    RedactResult {
        redacted: output,
        hit_count,
        matched_rules,
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

pub fn classify_text(text: &str) -> &'static str {
    let t = text.trim();
    if (t.starts_with('{') && t.ends_with('}')) || (t.starts_with('[') && t.ends_with(']')) {
        return "code";
    }
    let code_markers = [
        "fn ", "pub fn ", "const ", "let ", "import ", "export ", "class ", "def ", "SELECT ",
        "INSERT ", "CREATE TABLE", "```", "=>", "->", "#include", "package ", "func ",
    ];
    if code_markers.iter().any(|m| t.contains(m)) {
        "code"
    } else {
        "text"
    }
}

pub fn make_preview(text: &str, max_chars: usize) -> String {
    let mut preview = String::with_capacity(max_chars.min(text.len()));
    let mut count = 0usize;
    let mut need_space = false;

    for word in text.split_whitespace() {
        if need_space {
            if count >= max_chars {
                preview.push('…');
                return preview;
            }
            preview.push(' ');
            count += 1;
        }
        for ch in word.chars() {
            if count >= max_chars {
                preview.push('…');
                return preview;
            }
            preview.push(ch);
            count += 1;
        }
        need_space = true;
    }
    preview
}

pub fn extract_color_hex(text: &str) -> Option<String> {
    let t = text.trim();
    let b = t.as_bytes();
    if b.first() == Some(&b'#')
        && (b.len() == 4 || b.len() == 7)
        && b[1..].iter().all(|c| c.is_ascii_hexdigit())
    {
        Some(t.to_ascii_uppercase())
    } else {
        None
    }
}

// ---- Native System Clipboard & Paste Helpers ----

#[derive(Debug)]
pub enum CapturedClipboard {
    Text(String),
    Image {
        width: usize,
        height: usize,
        png_bytes: Vec<u8>,
    },
}

#[cfg(target_os = "windows")]
pub fn clipboard_sequence_number() -> u32 {
    #[link(name = "user32")]
    extern "system" {
        fn GetClipboardSequenceNumber() -> u32;
    }
    unsafe { GetClipboardSequenceNumber() }
}

pub fn read_system_clipboard() -> Result<Option<CapturedClipboard>, ClipboardError> {
    let mut cb = arboard::Clipboard::new().map_err(|e| ClipboardError::Arboard(e.to_string()))?;

    if let Ok(text) = cb.get_text() {
        if !text.trim().is_empty() {
            return Ok(Some(CapturedClipboard::Text(text)));
        }
    }

    if let Ok(img) = cb.get_image() {
        let width = img.width;
        let height = img.height;
        if width > 0 && height > 0 {
            let rgba = image::RgbaImage::from_raw(width as u32, height as u32, img.bytes.into_owned())
                .ok_or_else(|| ClipboardError::Arboard("Invalid RGBA buffer".to_string()))?;
            let mut png_bytes = Vec::new();
            let mut cursor = std::io::Cursor::new(&mut png_bytes);
            image::DynamicImage::ImageRgba8(rgba)
                .write_to(&mut cursor, image::ImageFormat::Png)?;
            return Ok(Some(CapturedClipboard::Image {
                width,
                height,
                png_bytes,
            }));
        }
    }

    Ok(None)
}

pub fn write_text_to_clipboard(text: &str) -> Result<(), ClipboardError> {
    let mut cb = arboard::Clipboard::new().map_err(|e| ClipboardError::Arboard(e.to_string()))?;
    cb.set_text(text.to_string())
        .map_err(|e| ClipboardError::Arboard(e.to_string()))
}

pub fn write_image_file_to_clipboard(path: impl AsRef<Path>) -> Result<(), ClipboardError> {
    let dyn_img = image::open(path)?;
    let rgba = dyn_img.to_rgba8();
    write_rgba_to_clipboard(rgba)
}

pub fn write_rgba_to_clipboard(rgba: image::RgbaImage) -> Result<(), ClipboardError> {
    let (width, height) = rgba.dimensions();
    let img_data = arboard::ImageData {
        width: width as usize,
        height: height as usize,
        bytes: std::borrow::Cow::Owned(rgba.into_raw()),
    };
    let mut cb = arboard::Clipboard::new().map_err(|e| ClipboardError::Arboard(e.to_string()))?;
    cb.set_image(img_data)
        .map_err(|e| ClipboardError::Arboard(e.to_string()))
}

/// Detect the executable name of the current foreground window (Windows).
#[cfg(windows)]
pub fn get_foreground_app_name() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let path_str = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&path_str)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
    }
}

#[cfg(not(windows))]
pub fn get_foreground_app_name() -> Option<String> {
    None
}

/// Simulate Ctrl+V into the currently focused window (Windows Win32 SendInput).
#[cfg(windows)]
pub fn simulate_paste() -> Result<(), ClipboardError> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_V,
    };

    let make_key = |vk: u16, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };

    let inputs = [
        make_key(VK_CONTROL.0, Default::default()),
        make_key(VK_V.0, Default::default()),
        make_key(VK_V.0, KEYEVENTF_KEYUP),
        make_key(VK_CONTROL.0, KEYEVENTF_KEYUP),
    ];

    unsafe {
        let sent = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        if sent != inputs.len() as u32 {
            return Err(ClipboardError::Arboard(
                "SendInput failed to inject Ctrl+V".to_string(),
            ));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn simulate_paste() -> Result<(), ClipboardError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_secrets_and_custom_rules() {
        let sample = "OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890 postgres://admin:secret123@10.0.1.5:5432/db dev@example.com 13812345678";
        let res = redact_sensitive(sample);
        assert!(res.hit_count >= 5);
        assert!(res.redacted.contains("[REDACTED_API_KEY]"));
        assert!(res.redacted.contains("[REDACTED_DB_AUTH]@"));
        assert!(res.redacted.contains("[REDACTED_IP]"));
        assert!(res.redacted.contains("[REDACTED_EMAIL]"));
        assert!(res.redacted.contains("[REDACTED_PHONE]"));

        let custom = vec![CustomRedactRule {
            name: "Internal Ticket".to_string(),
            pattern: r"PROJ-\d+".to_string(),
            replacement: "[TICKET]".to_string(),
        }];
        let res2 = redact_with_custom_rules("Fix PROJ-4092 now", &custom);
        assert_eq!(res2.redacted, "Fix [TICKET] now");
        assert_eq!(res2.hit_count, 1);
    }

    #[test]
    fn sha256_preview_and_invalid_custom_regex_safety() {
        let hash = sha256_hex(b"flinx");
        assert_eq!(hash.len(), 64);

        // Invalid custom regex must not panic
        let bad_custom = vec![CustomRedactRule {
            name: "Bad".to_string(),
            pattern: "[unclosed".to_string(),
            replacement: "[X]".to_string(),
        }];
        let safe = redact_with_custom_rules("normal text", &bad_custom);
        assert_eq!(safe.hit_count, 0);

        // CJK + emoji preview truncation must not split UTF-8 char boundaries
        let long_cjk = "🔥".repeat(200) + "中文测试内容";
        let preview = make_preview(&long_cjk, 30);
        assert!(preview.ends_with('…'));
    }
}
