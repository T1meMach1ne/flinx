pub mod expander;
pub use expander::{
    expand_with_cursor, match_expander_buffer, start_text_expander, ExpanderConfig, ExpanderEntry,
};

use base64::Engine;
use chrono::{DateTime, Local, TimeZone, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::OnceLock;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ClipboardError {
    #[error("Clipboard error: {0}")]
    Arboard(String),
    #[error("Transform error: {0}")]
    Transform(String),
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

pub fn redact_with_custom_rules(input: &str, custom_rules: &[CustomRedactRule]) -> RedactResult {
    let mut output = input.to_string();
    let mut hit_count = 0;
    let mut matched_rules = Vec::new();

    for rule in builtin_rules() {
        let count = rule.pattern.find_iter(&output).count();
        if count > 0 {
            hit_count += count;
            matched_rules.push(rule.name.to_string());
            output = rule
                .pattern
                .replace_all(&output, rule.replacement)
                .into_owned();
        }
    }

    for custom in custom_rules {
        if custom.pattern.trim().is_empty() {
            continue;
        }
        if let Ok(re) = Regex::new(&custom.pattern) {
            let count = re.find_iter(&output).count();
            if count > 0 {
                hit_count += count;
                matched_rules.push(custom.name.clone());
                let repl = if custom.replacement.is_empty() {
                    "[REDACTED]"
                } else {
                    custom.replacement.as_str()
                };
                output = re.replace_all(&output, repl).into_owned();
            }
        }
    }

    RedactResult {
        redacted: output,
        hit_count,
        matched_rules,
    }
}

// ---- Quick Format Transforms ----

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TransformAction {
    JsonPretty,
    JsonMinify,
    Base64Encode,
    Base64Decode,
    UrlEncode,
    UrlDecode,
    TimestampToDate,
    DateToTimestamp,
    TrimLines,
    UniqueLines,
    RemoveBlankLines,
    Uppercase,
    Lowercase,
    Sha256,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformOption {
    pub action: TransformAction,
    pub label: String,
    pub recommended: bool,
}

pub fn detect_available_transforms(input: &str) -> Vec<TransformOption> {
    let trimmed = input.trim();
    let mut opts = Vec::new();

    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        if serde_json::from_str::<serde_json::Value>(trimmed).is_ok() {
            opts.push(TransformOption {
                action: TransformAction::JsonPretty,
                label: "JSON 美化".to_string(),
                recommended: true,
            });
            opts.push(TransformOption {
                action: TransformAction::JsonMinify,
                label: "JSON 压缩".to_string(),
                recommended: true,
            });
        }
    }

    if trimmed.len() >= 9 && trimmed.len() <= 13 && trimmed.chars().all(|c| c.is_ascii_digit()) {
        opts.push(TransformOption {
            action: TransformAction::TimestampToDate,
            label: "时间戳 → 日期".to_string(),
            recommended: true,
        });
    }

    if DateTime::parse_from_rfc3339(trimmed).is_ok()
        || chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S").is_ok()
    {
        opts.push(TransformOption {
            action: TransformAction::DateToTimestamp,
            label: "日期 → 时间戳".to_string(),
            recommended: true,
        });
    }

    if trimmed.contains('%') && trimmed.len() <= 4096 {
        opts.push(TransformOption {
            action: TransformAction::UrlDecode,
            label: "URL 解码".to_string(),
            recommended: true,
        });
    }

    if trimmed.len() >= 8
        && trimmed.len() % 4 == 0
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_'))
        && base64::engine::general_purpose::STANDARD
            .decode(trimmed)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .is_some()
    {
        opts.push(TransformOption {
            action: TransformAction::Base64Decode,
            label: "Base64 解码".to_string(),
            recommended: true,
        });
    }

    if input.contains('\n') {
        let mut seen = std::collections::HashSet::new();
        if input.lines().any(|line| !seen.insert(line)) {
            opts.push(TransformOption {
                action: TransformAction::UniqueLines,
                label: "按行去重".into(),
                recommended: true,
            });
        }
        if !trimmed.is_empty() && input.lines().any(|line| line.trim().is_empty()) {
            opts.push(TransformOption {
                action: TransformAction::RemoveBlankLines,
                label: "删除空行".into(),
                recommended: true,
            });
        }
    }

    // Always-available developer transforms
    opts.push(TransformOption {
        action: TransformAction::Base64Encode,
        label: "Base64 编码".to_string(),
        recommended: false,
    });
    opts.push(TransformOption {
        action: TransformAction::UrlEncode,
        label: "URL 编码".to_string(),
        recommended: false,
    });
    opts.push(TransformOption {
        action: TransformAction::TrimLines,
        label: "去首尾空格".to_string(),
        recommended: false,
    });
    opts.push(TransformOption {
        action: TransformAction::Sha256,
        label: "SHA-256".to_string(),
        recommended: false,
    });
    opts.push(TransformOption {
        action: TransformAction::Uppercase,
        label: "转大写".to_string(),
        recommended: false,
    });
    opts.push(TransformOption {
        action: TransformAction::Lowercase,
        label: "转小写".to_string(),
        recommended: false,
    });

    opts
}

pub fn transform_text(input: &str, action: TransformAction) -> Result<String, ClipboardError> {
    let trimmed = input.trim();
    match action {
        TransformAction::JsonPretty => {
            let val: serde_json::Value = serde_json::from_str(trimmed)
                .map_err(|e| ClipboardError::Transform(format!("无效 JSON: {e}")))?;
            serde_json::to_string_pretty(&val)
                .map_err(|e| ClipboardError::Transform(e.to_string()))
        }
        TransformAction::JsonMinify => {
            let val: serde_json::Value = serde_json::from_str(trimmed)
                .map_err(|e| ClipboardError::Transform(format!("无效 JSON: {e}")))?;
            serde_json::to_string(&val).map_err(|e| ClipboardError::Transform(e.to_string()))
        }
        TransformAction::Base64Encode => {
            Ok(base64::engine::general_purpose::STANDARD.encode(input.as_bytes()))
        }
        TransformAction::Base64Decode => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(trimmed)
                .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(trimmed))
                .map_err(|e| ClipboardError::Transform(format!("无效 Base64: {e}")))?;
            String::from_utf8(bytes)
                .map_err(|_| ClipboardError::Transform("Base64 解码结果不是有效 UTF-8".to_string()))
        }
        TransformAction::UrlEncode => Ok(percent_encode(input)),
        TransformAction::UrlDecode => percent_decode(input)
            .map_err(|e| ClipboardError::Transform(format!("URL 解码失败: {e}"))),
        TransformAction::TimestampToDate => {
            let num: i64 = trimmed
                .parse()
                .map_err(|_| ClipboardError::Transform("请输入整数 Unix 时间戳".to_string()))?;
            let dt_utc = if num.abs() >= 1_000_000_000_000 {
                Utc.timestamp_millis_opt(num).single()
            } else {
                Utc.timestamp_opt(num, 0).single()
            }
            .ok_or_else(|| ClipboardError::Transform("时间戳超出范围".to_string()))?;
            let dt_local: DateTime<Local> = dt_utc.into();
            Ok(format!(
                "Local: {}\nUTC:   {}",
                dt_local.format("%Y-%m-%d %H:%M:%S %z"),
                dt_utc.to_rfc3339()
            ))
        }
        TransformAction::DateToTimestamp => {
            if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
                return Ok(format!(
                    "Seconds: {}\nMillis:  {}",
                    dt.timestamp(),
                    dt.timestamp_millis()
                ));
            }
            if let Ok(naive) =
                chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S")
            {
                let local_dt = Local
                    .from_local_datetime(&naive)
                    .single()
                    .ok_or_else(|| ClipboardError::Transform("无法解析本地时间".to_string()))?;
                return Ok(format!(
                    "Seconds: {}\nMillis:  {}",
                    local_dt.timestamp(),
                    local_dt.timestamp_millis()
                ));
            }
            Err(ClipboardError::Transform(
                "支持 ISO-8601 或 YYYY-MM-DD HH:MM:SS 格式".to_string(),
            ))
        }
        TransformAction::TrimLines => Ok(input
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")),
        TransformAction::UniqueLines | TransformAction::RemoveBlankLines => {
            let mut seen = std::collections::HashSet::new();
            let mut output = String::with_capacity(input.len());
            for segment in input.split_inclusive('\n') {
                let line = segment.trim_end_matches(['\r', '\n']);
                let keep = if action == TransformAction::UniqueLines {
                    seen.insert(line)
                } else {
                    !line.trim().is_empty()
                };
                if keep {
                    output.push_str(segment);
                }
            }
            if !input.ends_with('\n') && output.ends_with('\n') {
                output.pop();
                if output.ends_with('\r') {
                    output.pop();
                }
            }
            Ok(output)
        }
        TransformAction::Uppercase => Ok(input.to_uppercase()),
        TransformAction::Lowercase => Ok(input.to_lowercase()),
        TransformAction::Sha256 => Ok(sha256_hex(input.as_bytes())),
    }
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn percent_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).map_err(|e| e.to_string())?;
            let val = u8::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
            out.push(val);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|e| e.to_string())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{:02x}", b)).collect()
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
    let collapsed: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut preview = String::new();
    for (idx, ch) in collapsed.chars().enumerate() {
        if idx >= max_chars {
            preview.push('…');
            break;
        }
        preview.push(ch);
    }
    preview
}

pub fn extract_color_hex(text: &str) -> Option<String> {
    static HEX_RE: OnceLock<Regex> = OnceLock::new();
    let re = HEX_RE.get_or_init(|| Regex::new(r"^#(?:[0-9a-fA-F]{6}|[0-9a-fA-F]{3})$").unwrap());
    let t = text.trim();
    if re.is_match(t) {
        Some(t.to_uppercase())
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

pub fn read_clipboard_text() -> Result<String, ClipboardError> {
    arboard::Clipboard::new().and_then(|mut cb| cb.get_text())
        .map_err(|e| ClipboardError::Arboard(e.to_string()))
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
        let mut buf = vec![0u16; 512];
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
    fn line_actions_preserve_indentation_order_and_endings() {
        use TransformAction::{RemoveBlankLines, UniqueLines};
        let input = "  甲\r\n乙\r\n  \r\n  甲";
        assert_eq!(transform_text(input, UniqueLines).unwrap(), "  甲\r\n乙\r\n  ");
        assert_eq!(transform_text(input, RemoveBlankLines).unwrap(), "  甲\r\n乙\r\n  甲");
        assert_eq!(transform_text("a\n a\na\n", UniqueLines).unwrap(), "a\n a\n");
        for action in [UniqueLines, RemoveBlankLines] {
            assert!(detect_available_transforms(input)
                .iter()
                .any(|opt| opt.action == action && opt.recommended));
            assert!(!detect_available_transforms("a\nb\n")
                .iter()
                .any(|opt| opt.action == action));
        }
    }

    #[test]
    fn transforms_json_base64_and_timestamp() {
        let pretty = transform_text(r#"{"a":1,"b":[2,3]}"#, TransformAction::JsonPretty).unwrap();
        assert!(pretty.contains('\n'));
        let mini = transform_text(&pretty, TransformAction::JsonMinify).unwrap();
        assert_eq!(mini, r#"{"a":1,"b":[2,3]}"#);

        let b64 = transform_text("hello flinx", TransformAction::Base64Encode).unwrap();
        assert_eq!(
            transform_text(&b64, TransformAction::Base64Decode).unwrap(),
            "hello flinx"
        );

        let dt = transform_text("1700000000", TransformAction::TimestampToDate).unwrap();
        assert!(dt.contains("2023-11-14"));

        let dt_ms = transform_text("1700000000000", TransformAction::TimestampToDate).unwrap();
        assert!(dt_ms.contains("2023-11-14"));

        let ts = transform_text("2023-11-14T22:13:20Z", TransformAction::DateToTimestamp).unwrap();
        assert!(ts.contains("1700000000"));

        let enc = transform_text("hello 世界 & a=1", TransformAction::UrlEncode).unwrap();
        assert_eq!(
            transform_text(&enc, TransformAction::UrlDecode).unwrap(),
            "hello 世界 & a=1"
        );

        let hash = transform_text("flinx", TransformAction::Sha256).unwrap();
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

    #[test]
    fn text_expander_matching_and_cursor_positioning() {
        let entries = vec![
            ExpanderEntry {
                id: 1,
                keyword: "mail".to_string(),
                body: "dev@flinx.app".to_string(),
            },
            ExpanderEntry {
                id: 2,
                keyword: ";sig".to_string(),
                body: "Best regards,\n{{cursor}} (Flinx)".to_string(),
            },
        ];

        // Prefixed keyword trigger
        let (len, matched) = match_expander_buffer("hello ;mail", ";", &entries).expect("match");
        assert_eq!(len, 5);
        assert_eq!(matched.id, 1);

        // Already-prefixed keyword trigger
        let (len2, matched2) = match_expander_buffer(";sig", ";", &entries).expect("match2");
        assert_eq!(len2, 4);
        assert_eq!(matched2.id, 2);

        // Must not trigger inside another word
        assert!(match_expander_buffer("foo;mail", ";", &entries).is_none());

        // Cursor marker & UUID expansion calculation
        let (expanded, left_steps) = expand_with_cursor(&matched2.body, None);
        assert_eq!(expanded, "Best regards,\n (Flinx)");
        assert_eq!(left_steps, 8);

        let (uuid_out, uuid_steps) = expand_with_cursor("id={{uuid}}", None);
        assert!(uuid_out.starts_with("id="));
        assert!(!uuid_out.contains("{{uuid}}"));
        assert_eq!(uuid_out.len(), 3 + 36);
        assert_eq!(uuid_steps, 0);
    }
}
