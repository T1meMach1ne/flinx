pub mod converters;
pub mod sources;
pub mod windows_integration;

pub use converters::{
    evaluate_smart_converters, script_expects_args, script_presets, substitute_script_args,
    ScriptPreset,
};
pub use sources::{
    open_ide_project, scan_browser_bookmarks, scan_ide_recent_projects, search_bookmarks,
    search_ide_projects, BookmarkEntry, IdeProject,
};
pub use windows_integration::{
    activate_window, builtin_system_commands, execute_system_command,
    get_foreground_hwnd_and_class, is_file_dialog_hwnd, jump_file_dialog_to_path,
    list_open_explorer_folders, list_open_windows, parse_timer_query, perform_window_action,
    search_open_windows, search_system_commands, show_windows_notification, ParsedTimerSpec,
    SystemCommandEntry, WindowEntry,
};

use base64::Engine;
use chrono::{Local, Utc};
use netstat2::{get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState};
use pinyin::ToPinyin;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use sysinfo::{Pid, ProcessesToUpdate, System};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum LauncherError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Process error: {0}")]
    Process(String),
    #[error("Network inspection error: {0}")]
    Network(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickUtilityResult {
    pub label: String,
    pub value: String,
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptRunResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
}

/// Execute a custom developer script silently (no flashing console window on Windows) and return output.
pub fn run_script_command(
    shell: &str,
    script: &str,
    working_dir: Option<&str>,
) -> Result<ScriptRunResult, LauncherError> {
    let start = std::time::Instant::now();
    #[cfg(target_os = "macos")]
    if !matches!(shell.to_ascii_lowercase().as_str(), "sh" | "python" | "py") {
        return Err(LauncherError::Process("此脚本需要 Windows，请改用 sh 或 Python 3".into()));
    }
    let mut cmd = match shell.to_lowercase().as_str() {
        "cmd" => {
            let mut c = Command::new("cmd");
            c.args(["/C", script]);
            c
        }
        "python" | "py" => {
            let mut c = Command::new(if cfg!(target_os = "macos") { "python3" } else { "python" });
            c.args(["-c", script]);
            c
        }
        _ => {
            #[cfg(windows)]
            {
                let mut c = Command::new("powershell");
                c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
                c
            }
            #[cfg(not(windows))]
            {
                let mut c = Command::new("sh");
                c.args(["-c", script]);
                c
            }
        }
    };

    if let Some(dir) = working_dir.map(str::trim).filter(|d| !d.is_empty()) {
        if Path::new(dir).is_dir() {
            cmd.current_dir(dir);
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output()?;
    let duration_ms = start.elapsed().as_millis();
    Ok(ScriptRunResult {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).trim_end().to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim_end().to_string(),
        duration_ms,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchEngine {
    pub keyword: String,
    pub name: String,
    pub url_template: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchMatch {
    pub engine_name: String,
    pub keyword: String,
    pub query: String,
    pub url: String,
}

pub fn default_web_search_engines() -> Vec<WebSearchEngine> {
    vec![
        WebSearchEngine {
            keyword: "gh".to_string(),
            name: "GitHub".to_string(),
            url_template: "https://github.com/search?q={query}".to_string(),
        },
        WebSearchEngine {
            keyword: "g".to_string(),
            name: "Google".to_string(),
            url_template: "https://www.google.com/search?q={query}".to_string(),
        },
        WebSearchEngine {
            keyword: "bd".to_string(),
            name: "百度".to_string(),
            url_template: "https://www.baidu.com/s?wd={query}".to_string(),
        },
        WebSearchEngine {
            keyword: "npm".to_string(),
            name: "npm".to_string(),
            url_template: "https://www.npmjs.com/search?q={query}".to_string(),
        },
        WebSearchEngine {
            keyword: "crates".to_string(),
            name: "crates.io".to_string(),
            url_template: "https://crates.io/search?q={query}".to_string(),
        },
        WebSearchEngine {
            keyword: "mdn".to_string(),
            name: "MDN".to_string(),
            url_template: "https://developer.mozilla.org/en-US/search?q={query}".to_string(),
        },
    ]
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn match_web_search_keyword(
    query: &str,
    engines: &[WebSearchEngine],
) -> Option<WebSearchMatch> {
    let trimmed = query.trim();
    let (kw, rest) = trimmed.split_once(char::is_whitespace)?;
    let rest_trimmed = rest.trim();
    if rest_trimmed.is_empty() {
        return None;
    }
    let kw_lower = kw.to_lowercase();
    let engine = engines
        .iter()
        .find(|e| e.keyword.to_lowercase() == kw_lower)?;
    let encoded = percent_encode_query(rest_trimmed);
    let url = engine.url_template.replace("{query}", &encoded);
    Some(WebSearchMatch {
        engine_name: engine.name.clone(),
        keyword: engine.keyword.clone(),
        query: rest_trimmed.to_string(),
        url,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortInfo {
    pub port: u16,
    pub protocol: String,
    pub local_addr: String,
    pub pid: u32,
    pub process_name: String,
    pub memory_mb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub memory_mb: f64,
    pub exe_path: Option<String>,
    pub cmd_preview: Option<String>,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub matched_indices: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilePreview {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_at: Option<i64>,
    pub kind: String,
    pub language: Option<String>,
    pub text_content: Option<String>,
    pub line_count: Option<usize>,
    pub truncated: bool,
    pub image_data_url: Option<String>,
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
    pub dir_entries: Vec<String>,
    pub dir_total_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub name: String,
    pub path: String,
    pub category: String,
    #[serde(default)]
    pub aliases: String,
    #[serde(default)]
    pub pinyin_full: String,
    #[serde(default)]
    pub pinyin_initials: String,
    #[serde(default)]
    pub icon_data_url: Option<String>,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub matched_indices: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitProject {
    pub name: String,
    pub path: String,
    pub parent: String,
    #[serde(default)]
    pub pinyin_full: String,
    #[serde(default)]
    pub pinyin_initials: String,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub matched_indices: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub parent: String,
    pub is_dir: bool,
    #[serde(default)]
    pub pinyin_full: String,
    #[serde(default)]
    pub pinyin_initials: String,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub matched_indices: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct MatchResult {
    pub score: i32,
    pub matched_indices: Vec<usize>,
}

/// Convert a string (may contain Chinese characters) into `(full_pinyin, initials)`.
pub fn compute_pinyin(text: &str) -> (String, String) {
    let mut full = String::with_capacity(text.len() * 2);
    let mut initials = String::with_capacity(text.len());
    for ch in text.chars() {
        if let Some(py) = ch.to_pinyin() {
            let plain = py.plain();
            full.push_str(plain);
            if let Some(first) = plain.chars().next() {
                initials.push(first);
            }
        } else if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                full.push(lc);
                initials.push(lc);
            }
        }
    }
    (full, initials)
}

/// Smart fuzzy matcher supporting exact, prefix, Chinese Pinyin initials (`wx` -> `微信`),
/// full Pinyin (`weixin` -> `微信`), English word initials (`vsc` -> `Visual Studio Code`),
/// aliases (`calc` -> `计算器`), substring, and ordered fuzzy subsequence with highlight indices.
pub fn smart_match(
    query: &str,
    name: &str,
    pinyin_full: &str,
    pinyin_initials: &str,
    aliases: &str,
) -> Option<MatchResult> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(MatchResult {
            score: 0,
            matched_indices: Vec::new(),
        });
    }

    let name_chars: Vec<char> = name.chars().collect();
    let lower_chars: Vec<char> = name_chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let lower_name: String = lower_chars.iter().collect();
    let q_chars: Vec<char> = q.chars().collect();

    // 1. Exact match on name
    if lower_name == q {
        return Some(MatchResult {
            score: 1200,
            matched_indices: (0..name_chars.len()).collect(),
        });
    }

    // 2. Prefix match on name
    if lower_name.starts_with(&q) {
        return Some(MatchResult {
            score: 1050 - ((name_chars.len() as i32 - q_chars.len() as i32) * 3).min(180),
            matched_indices: (0..q_chars.len()).collect(),
        });
    }

    // 3. Exact or prefix match on Chinese Pinyin initials (e.g. "wx" -> "微信", "jsq" -> "计算器")
    if !pinyin_initials.is_empty() {
        if pinyin_initials == q {
            return Some(MatchResult {
                score: 1020,
                matched_indices: map_pinyin_initial_indices(&name_chars, q_chars.len()),
            });
        }
        if pinyin_initials.starts_with(&q) {
            return Some(MatchResult {
                score: 940 - ((pinyin_initials.len() as i32 - q.len() as i32) * 4).min(120),
                matched_indices: map_pinyin_initial_indices(&name_chars, q_chars.len()),
            });
        }
    }

    // 4. Full Pinyin prefix or match (e.g. "weixin" -> "微信")
    if !pinyin_full.is_empty() {
        if pinyin_full == q {
            return Some(MatchResult {
                score: 1000,
                matched_indices: (0..name_chars.len()).collect(),
            });
        }
        if pinyin_full.starts_with(&q) {
            return Some(MatchResult {
                score: 910 - ((pinyin_full.len() as i32 - q.len() as i32) * 2).min(140),
                matched_indices: map_pinyin_full_indices(&name_chars, &q),
            });
        }
    }

    // 5. Word-boundary initials (e.g. "vsc" -> "Visual Studio Code", "wt" -> "Windows Terminal")
    let mut word_initials = Vec::new();
    let mut word_start_indices = Vec::new();
    let mut in_word = false;
    for (idx, &ch) in name_chars.iter().enumerate() {
        let is_alnum = ch.is_alphanumeric();
        let is_camel = in_word && ch.is_uppercase();
        if (is_alnum && !in_word) || is_camel {
            word_initials.push(ch.to_lowercase().next().unwrap_or(ch));
            word_start_indices.push(idx);
        }
        in_word = is_alnum;
    }
    let initials_str: String = word_initials.iter().collect();
    if !initials_str.is_empty() && initials_str.starts_with(&q) {
        return Some(MatchResult {
            score: 880 - ((initials_str.len() as i32 - q_chars.len() as i32) * 5).min(100),
            matched_indices: word_start_indices.into_iter().take(q_chars.len()).collect(),
        });
    }

    // 6. Alias exact / prefix match (e.g. "calc" -> "计算器", "wechat" -> "微信")
    if !aliases.is_empty() {
        for alias in aliases.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
            let a = alias.trim().to_lowercase();
            if a.is_empty() {
                continue;
            }
            if a == q {
                return Some(MatchResult {
                    score: 980,
                    matched_indices: Vec::new(),
                });
            }
            if a.starts_with(&q) {
                return Some(MatchResult {
                    score: 860 - ((a.len() as i32 - q.len() as i32) * 4).min(120),
                    matched_indices: Vec::new(),
                });
            }
        }
    }

    // 7. Substring match on name (word-start preferred)
    if let Some(byte_pos) = lower_name.find(&q) {
        let char_pos = lower_name[..byte_pos].chars().count();
        let prev_is_sep = char_pos == 0 || !lower_chars[char_pos - 1].is_alphanumeric();
        let base = if prev_is_sep { 800 } else { 640 };
        let indices = (char_pos..char_pos + q_chars.len()).collect();
        return Some(MatchResult {
            score: base - (char_pos as i32 * 4).min(160) - (name_chars.len() as i32 * 2).min(80),
            matched_indices: indices,
        });
    }

    // 8. Substring inside full Pinyin or Pinyin initials (e.g. "yinyue" in "网易云音乐")
    if !pinyin_initials.is_empty() && pinyin_initials.contains(&q) {
        return Some(MatchResult {
            score: 680,
            matched_indices: Vec::new(),
        });
    }
    if !pinyin_full.is_empty() && pinyin_full.contains(&q) {
        return Some(MatchResult {
            score: 620,
            matched_indices: Vec::new(),
        });
    }

    // 9. Ordered subsequence fuzzy match on name
    let mut score = 420i32;
    let mut indices = Vec::with_capacity(q_chars.len());
    let mut search_from = 0usize;
    let mut last_idx: Option<usize> = None;
    for &qc in &q_chars {
        let mut found = None;
        for (i, &nc) in lower_chars.iter().enumerate().skip(search_from) {
            if nc == qc {
                found = Some(i);
                break;
            }
        }
        let idx = found?;
        if let Some(prev) = last_idx {
            if idx == prev + 1 {
                score += 24;
            } else {
                score -= ((idx - prev) as i32 * 3).min(25);
            }
        } else if idx == 0 {
            score += 20;
        }
        indices.push(idx);
        last_idx = Some(idx);
        search_from = idx + 1;
    }

    Some(MatchResult {
        score: score.max(50),
        matched_indices: indices,
    })
}

fn map_pinyin_initial_indices(name_chars: &[char], count: usize) -> Vec<usize> {
    let mut out = Vec::with_capacity(count);
    for (idx, &ch) in name_chars.iter().enumerate() {
        if ch.to_pinyin().is_some() || ch.is_alphanumeric() {
            out.push(idx);
            if out.len() >= count {
                break;
            }
        }
    }
    out
}

fn map_pinyin_full_indices(name_chars: &[char], query: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut consumed = 0usize;
    for (idx, &ch) in name_chars.iter().enumerate() {
        if consumed >= query.len() {
            break;
        }
        if let Some(py) = ch.to_pinyin() {
            let plain = py.plain();
            out.push(idx);
            consumed += plain.len();
        } else if ch.is_alphanumeric() {
            out.push(idx);
            consumed += 1;
        }
    }
    out
}

pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let (py_full, py_init) = compute_pinyin(candidate);
    smart_match(query, candidate, &py_full, &py_init, "").map(|m| m.score)
}

pub fn generate_uuid_v4() -> QuickUtilityResult {
    QuickUtilityResult {
        label: "UUID v4".to_string(),
        value: Uuid::new_v4().to_string(),
        subtitle: Some("随机 128-bit 唯一标识".to_string()),
    }
}

pub fn current_unix_timestamp() -> QuickUtilityResult {
    let now = Utc::now();
    let local = Local::now();
    QuickUtilityResult {
        label: "Unix Timestamp".to_string(),
        value: now.timestamp().to_string(),
        subtitle: Some(format!(
            "ms: {} · {}",
            now.timestamp_millis(),
            local.format("%Y-%m-%d %H:%M:%S")
        )),
    }
}

pub fn generate_password(length: usize) -> QuickUtilityResult {
    const CHARSET: &[u8] =
        b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*-_";
    let len = length.clamp(8, 64);
    let mut out = String::with_capacity(len);
    let mut seed_bytes = Vec::with_capacity(len);
    while seed_bytes.len() < len {
        seed_bytes.extend_from_slice(Uuid::new_v4().as_bytes());
    }
    for b in seed_bytes.into_iter().take(len) {
        out.push(CHARSET[(b as usize) % CHARSET.len()] as char);
    }
    QuickUtilityResult {
        label: format!("强密码 ({len} 位)"),
        value: out,
        subtitle: Some("基于 CSPRNG UUIDv4 熵源生成".to_string()),
    }
}

pub fn local_ip_address() -> QuickUtilityResult {
    let ip = UdpSocket::bind("0.0.0.0:0")
        .and_then(|sock| {
            sock.connect("8.8.8.8:80")?;
            sock.local_addr()
        })
        .map(|addr| addr.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());
    QuickUtilityResult {
        label: "本机局域网 IP".to_string(),
        value: ip,
        subtitle: Some("Active outbound interface".to_string()),
    }
}

pub fn evaluate_inline_query(query: &str) -> Vec<QuickUtilityResult> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let lower = q.to_lowercase();
    let mut results = Vec::new();

    if lower == "uuid" || lower == "guid" {
        results.push(generate_uuid_v4());
    }
    if lower == "ts" || lower == "now" || lower == "time" || lower == "timestamp" {
        results.push(current_unix_timestamp());
    }
    if lower == "ip" || lower == "myip" {
        results.push(local_ip_address());
    }
    if lower == "pwd" || lower == "pass" || lower == "password" {
        results.push(generate_password(20));
    } else if let Some(rest) = lower.strip_prefix("pwd ").or_else(|| lower.strip_prefix("pass ")) {
        if let Ok(len) = rest.trim().parse::<usize>() {
            results.push(generate_password(len));
        }
    }

    if let Some(hex_res) = parse_color_query(q) {
        results.push(hex_res);
    }

    // Zero-prefix developer converters: Timestamp, Cron, JWT, Radix, Bytes, Units, px/rem
    results.extend(evaluate_smart_converters(q));

    if let Some(val) = eval_math_expression(q) {
        // Avoid duplicating bare hex literals already shown by radix converter
        let already_radix = (q.starts_with("0x") || q.starts_with("0X")) && !q.contains(' ');
        if !already_radix {
            let formatted = format_number(val);
            let subtitle = if (val - val.round()).abs() < 1e-10 && val >= 0.0 && val < 1e15 {
                Some(format!("HEX 0x{:X}", val.round() as u64))
            } else {
                None
            };
            results.push(QuickUtilityResult {
                label: format!("计算结果  {q}"),
                value: formatted,
                subtitle,
            });
        }
    }

    results
}

fn parse_color_query(q: &str) -> Option<QuickUtilityResult> {
    let s = q.trim().strip_prefix('#')?;
    let (r, g, b) = if s.len() == 6 {
        (
            u8::from_str_radix(&s[0..2], 16).ok()?,
            u8::from_str_radix(&s[2..4], 16).ok()?,
            u8::from_str_radix(&s[4..6], 16).ok()?,
        )
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()?;
        let g = u8::from_str_radix(&s[1..2], 16).ok()?;
        let b = u8::from_str_radix(&s[2..3], 16).ok()?;
        (r * 17, g * 17, b * 17)
    } else {
        return None;
    };

    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    let d = max - min;
    let (h, sat) = if d.abs() < f64::EPSILON {
        (0.0, 0.0)
    } else {
        let sat = d / (1.0 - (2.0 * l - 1.0).abs());
        let mut h = if (max - rf).abs() < f64::EPSILON {
            ((gf - bf) / d) % 6.0
        } else if (max - gf).abs() < f64::EPSILON {
            (bf - rf) / d + 2.0
        } else {
            (rf - gf) / d + 4.0
        };
        h *= 60.0;
        if h < 0.0 {
            h += 360.0;
        }
        (h, sat)
    };

    Some(QuickUtilityResult {
        label: format!("颜色转换 #{:02X}{:02X}{:02X}", r, g, b),
        value: format!("rgb({r}, {g}, {b})"),
        subtitle: Some(format!(
            "hsl({:.0}, {:.0}%, {:.0}%)",
            h,
            sat * 100.0,
            l * 100.0
        )),
    })
}

pub fn expand_snippet_template(body: &str, clipboard_text: Option<&str>) -> String {
    let now = Local::now();
    let mut out = body
        .replace("{{date}}", &now.format("%Y-%m-%d").to_string())
        .replace("{{time}}", &now.format("%H:%M:%S").to_string())
        .replace("{{datetime}}", &now.format("%Y-%m-%d %H:%M:%S").to_string())
        .replace("{{uuid}}", &Uuid::new_v4().to_string());

    if out.contains("{{clipboard}}") {
        out = out.replace("{{clipboard}}", clipboard_text.unwrap_or(""));
    }
    out
}

// ---- Port Inspector & Process Killer ----

pub fn list_listening_ports(filter: Option<&str>) -> Result<Vec<PortInfo>, LauncherError> {
    let af_flags = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
    let proto_flags = ProtocolFlags::TCP | ProtocolFlags::UDP;
    let sockets = get_sockets_info(af_flags, proto_flags)
        .map_err(|e| LauncherError::Network(format!("{e:?}")))?;

    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let filter_str = filter
        .map(|s| s.trim().trim_start_matches(':').to_lowercase())
        .unwrap_or_default();

    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for si in sockets {
        let (protocol, local_addr, port, is_listen) = match si.protocol_socket_info {
            ProtocolSocketInfo::Tcp(tcp) => (
                "TCP",
                tcp.local_addr.to_string(),
                tcp.local_port,
                tcp.state == TcpState::Listen,
            ),
            ProtocolSocketInfo::Udp(udp) => (
                "UDP",
                udp.local_addr.to_string(),
                udp.local_port,
                true,
            ),
        };

        if !is_listen {
            continue;
        }

        let pid = si.associated_pids.first().copied().unwrap_or(0);
        if pid == 0 {
            continue;
        }

        if !seen.insert((protocol, port, pid)) {
            continue;
        }

        let (process_name, memory_mb) = sys
            .process(Pid::from_u32(pid))
            .map(|p| {
                (
                    p.name().to_string_lossy().to_string(),
                    (p.memory() as f64) / (1024.0 * 1024.0),
                )
            })
            .unwrap_or_else(|| ("unknown".to_string(), 0.0));

        if !filter_str.is_empty() {
            let port_str = port.to_string();
            let pid_str = pid.to_string();
            let proc_lower = process_name.to_lowercase();
            if !port_str.contains(&filter_str)
                && !pid_str.contains(&filter_str)
                && !proc_lower.contains(&filter_str)
            {
                continue;
            }
        }

        results.push(PortInfo {
            port,
            protocol: protocol.to_string(),
            local_addr,
            pid,
            process_name,
            memory_mb: (memory_mb * 10.0).round() / 10.0,
        });
    }

    results.sort_by_key(|p| (p.port, p.pid));
    results.truncate(80);
    Ok(results)
}

pub fn kill_process_by_pid(pid: u32, expected_name: &str) -> Result<String, LauncherError> {
    if pid == 0 || pid == std::process::id() {
        return Err(LauncherError::Process("拒绝终止系统或 Flinx 自身进程".to_string()));
    }
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let proc_info = sys
        .process(Pid::from_u32(pid))
        .ok_or_else(|| LauncherError::Process(format!("未找到 PID {pid}")))?;
    let name = proc_info.name().to_string_lossy().to_string();
    if expected_name.is_empty() || !name.eq_ignore_ascii_case(expected_name) {
        return Err(LauncherError::Process("进程信息已变化，请刷新后重试".into()));
    }
    if proc_info.kill() {
        Ok(format!("已终止 {name} (PID {pid})"))
    } else {
        Err(LauncherError::Process(format!(
            "无法终止 {name} (PID {pid})，可能需要管理员权限"
        )))
    }
}

pub fn list_processes(filter: Option<&str>, limit: usize) -> Vec<ProcessEntry> {
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let self_pid = std::process::id();
    let q = filter.map(|s| s.trim()).unwrap_or("");
    let q_lower = q.to_lowercase();

    let mut out = Vec::new();
    for (pid, proc_info) in sys.processes() {
        let pid_u32 = pid.as_u32();
        if pid_u32 == 0 || pid_u32 == 4 || pid_u32 == self_pid {
            continue;
        }
        let name = proc_info.name().to_string_lossy().to_string();
        if name.is_empty() {
            continue;
        }
        let memory_mb =
            (((proc_info.memory() as f64) / (1024.0 * 1024.0)) * 10.0).round() / 10.0;
        let exe_path = proc_info.exe().map(|p| p.to_string_lossy().to_string());
        let cmd_args: Vec<String> = proc_info
            .cmd()
            .iter()
            .skip(1)
            .take(6)
            .map(|a| a.to_string_lossy().to_string())
            .filter(|a| !a.is_empty())
            .collect();
        let cmd_preview = if cmd_args.is_empty() {
            None
        } else {
            let joined = cmd_args.join(" ");
            let trimmed: String = joined.chars().take(140).collect();
            Some(trimmed)
        };

        let (score, matched_indices) = if q.is_empty() {
            (0, Vec::new())
        } else {
            let pid_str = pid_u32.to_string();
            let (py_full, py_init) = compute_pinyin(&name);
            if pid_str == q_lower {
                (1200, Vec::new())
            } else if let Some(m) = smart_match(q, &name, &py_full, &py_init, "") {
                (m.score, m.matched_indices)
            } else if pid_str.contains(&q_lower) {
                (700, Vec::new())
            } else if cmd_preview
                .as_deref()
                .is_some_and(|c| c.to_lowercase().contains(&q_lower))
            {
                (520, Vec::new())
            } else if exe_path
                .as_deref()
                .is_some_and(|p| p.to_lowercase().contains(&q_lower))
            {
                (420, Vec::new())
            } else {
                continue;
            }
        };

        out.push(ProcessEntry {
            pid: pid_u32,
            name,
            memory_mb,
            exe_path,
            cmd_preview,
            score,
            matched_indices,
        });
    }

    if q.is_empty() {
        out.sort_by(|a, b| {
            b.memory_mb
                .total_cmp(&a.memory_mb)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    } else {
        out.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| b.memory_mb.total_cmp(&a.memory_mb))
        });
    }
    out.truncate(limit);
    out
}

fn detect_preview_language(ext: &str) -> Option<&'static str> {
    match ext {
        "rs" => Some("Rust"),
        "ts" | "tsx" | "mts" | "cts" => Some("TypeScript"),
        "js" | "jsx" | "mjs" | "cjs" => Some("JavaScript"),
        "json" | "jsonc" => Some("JSON"),
        "toml" => Some("TOML"),
        "yml" | "yaml" => Some("YAML"),
        "md" | "markdown" => Some("Markdown"),
        "py" => Some("Python"),
        "java" => Some("Java"),
        "kt" | "kts" => Some("Kotlin"),
        "go" => Some("Go"),
        "c" | "h" => Some("C"),
        "cpp" | "cc" | "cxx" | "hpp" => Some("C++"),
        "cs" => Some("C#"),
        "css" | "scss" | "less" => Some("CSS"),
        "html" | "htm" => Some("HTML"),
        "xml" | "svg" | "plist" => Some("XML"),
        "sql" => Some("SQL"),
        "sh" | "bash" | "zsh" => Some("Shell"),
        "ps1" | "psm1" => Some("PowerShell"),
        "bat" | "cmd" => Some("Batch"),
        "ini" | "conf" | "cfg" | "env" | "properties" => Some("Config"),
        "txt" | "log" | "csv" | "gitignore" | "editorconfig" => Some("Text"),
        _ => None,
    }
}

pub fn preview_file(path: &str) -> Result<FilePreview, LauncherError> {
    use image::{GenericImageView, ImageFormat};
    use std::io::Read;

    let p = Path::new(path);
    let meta = std::fs::metadata(p)?;
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    let modified_at = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64);

    if meta.is_dir() {
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        let mut total = 0usize;
        if let Ok(rd) = std::fs::read_dir(p) {
            for entry in rd.flatten() {
                total += 1;
                if total <= 300 {
                    let ep = entry.path();
                    if let Some(n) = ep.file_name().and_then(|s| s.to_str()) {
                        if ep.is_dir() {
                            dirs.push(format!("{n}/"));
                        } else {
                            files.push(n.to_string());
                        }
                    }
                }
            }
        }
        dirs.sort_by_key(|s| s.to_lowercase());
        files.sort_by_key(|s| s.to_lowercase());
        dirs.extend(files);
        let truncated = total > 24;
        dirs.truncate(24);
        return Ok(FilePreview {
            path: path.to_string(),
            name,
            is_dir: true,
            size_bytes: 0,
            modified_at,
            kind: "dir".to_string(),
            language: None,
            text_content: None,
            line_count: None,
            truncated,
            image_data_url: None,
            image_width: None,
            image_height: None,
            dir_entries: dirs,
            dir_total_count: Some(total),
        });
    }

    let size_bytes = meta.len();
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    // Image preview (up to 15 MB)
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif")
        && size_bytes <= 15 * 1024 * 1024
    {
        if let Ok(raw) = std::fs::read(p) {
            if let Ok(img) = image::load_from_memory(&raw) {
                let (w, h) = img.dimensions();
                let thumb = if w > 520 || h > 520 {
                    img.resize(520, 520, image::imageops::FilterType::Triangle)
                } else {
                    img
                };
                let mut buf = Vec::new();
                if thumb
                    .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
                    .is_ok()
                {
                    let data_url = format!(
                        "data:image/png;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(buf)
                    );
                    return Ok(FilePreview {
                        path: path.to_string(),
                        name,
                        is_dir: false,
                        size_bytes,
                        modified_at,
                        kind: "image".to_string(),
                        language: Some(ext.to_uppercase()),
                        text_content: None,
                        line_count: None,
                        truncated: false,
                        image_data_url: Some(data_url),
                        image_width: Some(w),
                        image_height: Some(h),
                        dir_entries: Vec::new(),
                        dir_total_count: None,
                    });
                }
            }
        }
    }

    // Text / code preview (bounded to 32 KB & 120 lines)
    const MAX_READ: u64 = 32 * 1024;
    const MAX_LINES: usize = 120;
    let file = std::fs::File::open(p)?;
    let mut raw = Vec::new();
    file.take(MAX_READ).read_to_end(&mut raw)?;

    let known_lang = detect_preview_language(&ext);
    let check_len = raw.len().min(4096);
    let has_nul = raw[..check_len].contains(&0);

    if !has_nul {
        let decoded = match std::str::from_utf8(&raw) {
            Ok(s) => Some(s.to_string()),
            Err(e) if e.error_len().is_none() => {
                // Cut cleanly inside a multi-byte UTF-8 char at MAX_READ boundary
                std::str::from_utf8(&raw[..e.valid_up_to()])
                    .ok()
                    .map(|s| s.to_string())
            }
            Err(_) if known_lang.is_some() => Some(String::from_utf8_lossy(&raw).into_owned()),
            Err(_) => None,
        };

        if let Some(full_text) = decoded {
            let all_lines: Vec<&str> = full_text.lines().collect();
            let hit_line_cap = all_lines.len() > MAX_LINES;
            let hit_byte_cap = size_bytes > raw.len() as u64;
            let preview_lines = if hit_line_cap {
                &all_lines[..MAX_LINES]
            } else {
                &all_lines[..]
            };
            let line_count = preview_lines.len();
            let text_content = preview_lines.join("\n");
            return Ok(FilePreview {
                path: path.to_string(),
                name,
                is_dir: false,
                size_bytes,
                modified_at,
                kind: "text".to_string(),
                language: known_lang
                    .map(|s| s.to_string())
                    .or_else(|| if ext.is_empty() { Some("Text".to_string()) } else { Some(ext.to_uppercase()) }),
                text_content: Some(text_content),
                line_count: Some(line_count),
                truncated: hit_line_cap || hit_byte_cap,
                image_data_url: None,
                image_width: None,
                image_height: None,
                dir_entries: Vec::new(),
                dir_total_count: None,
            });
        }
    }

    Ok(FilePreview {
        path: path.to_string(),
        name,
        is_dir: false,
        size_bytes,
        modified_at,
        kind: "binary".to_string(),
        language: if ext.is_empty() {
            None
        } else {
            Some(ext.to_uppercase())
        },
        text_content: None,
        line_count: None,
        truncated: false,
        image_data_url: None,
        image_width: None,
        image_height: None,
        dir_entries: Vec::new(),
        dir_total_count: None,
    })
}

// ---- Multi-source Windows App Indexer + Native Icon Extractor ----

fn make_app_entry(name: String, path: String, category: &str, aliases: &str) -> AppEntry {
    let (pinyin_full, pinyin_initials) = compute_pinyin(&name);
    let mut extra_aliases = aliases.to_string();
    let lower = name.to_lowercase();
    if lower.contains("visual studio code") {
        extra_aliases.push_str(" vscode code vsc");
    } else if lower.contains("google chrome") {
        extra_aliases.push_str(" chrome google liulanqi");
    } else if lower.contains("microsoft edge") {
        extra_aliases.push_str(" edge msedge");
    } else if lower.contains("wechat") || lower.contains("微信") {
        extra_aliases.push_str(" wx wechat weixin 微信");
    } else if lower.contains("windows terminal") {
        extra_aliases.push_str(" wt terminal zhongduan");
    } else if lower.contains("powershell") {
        extra_aliases.push_str(" ps pwsh powershell");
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
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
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
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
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
                // Avoid duplicate if Start Menu already has an entry pointing to the same exe
                if !out.values().any(|e| e.path.eq_ignore_ascii_case(&exe_path)) {
                    out.entry(dedup_key).or_insert_with(|| {
                        make_app_entry(stem.clone(), exe_path, "app", &key_name)
                    });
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
                    for px in bgra.chunks_exact_mut(4) {
                        px.swap(0, 2);
                        if px[3] != 0 {
                            has_alpha = true;
                        }
                    }
                    if !has_alpha {
                        for px in bgra.chunks_exact_mut(4) {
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
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        return Err(LauncherError::Process("以管理员身份启动仅支持 Windows".into()));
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

// ---- Multi-Drive Local File & Folder Indexer ----

#[derive(Debug, Clone)]
pub struct IndexedFile {
    pub name: String,
    pub lower_name: String,
    pub path: String,
    pub lower_path: String,
    pub parent: String,
    pub is_dir: bool,
    pub pinyin_initials: String,
}

pub struct FileIndex {
    entries: RwLock<Vec<IndexedFile>>,
    indexing: AtomicBool,
    count: AtomicUsize,
    last_scan_ms: AtomicU64,
}

impl Default for FileIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl FileIndex {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(Vec::new()),
            indexing: AtomicBool::new(false),
            count: AtomicUsize::new(0),
            last_scan_ms: AtomicU64::new(0),
        }
    }

    pub fn is_indexing(&self) -> bool {
        self.indexing.load(Ordering::Relaxed)
    }

    pub fn len(&self) -> usize {
        self.count.load(Ordering::Relaxed)
    }

    pub fn last_scan_ms(&self) -> u64 {
        self.last_scan_ms.load(Ordering::Relaxed)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Load a previously saved file index snapshot from disk (<50ms cold start for 130k+ files).
    pub fn load_snapshot(&self, cache_path: &Path) -> usize {
        let Ok(raw) = std::fs::read_to_string(cache_path) else {
            return 0;
        };
        let mut loaded = Vec::with_capacity(65_536);
        for line in raw.lines() {
            let mut parts = line.splitn(4, '\t');
            let Some(flag) = parts.next() else { continue };
            let Some(name) = parts.next() else { continue };
            let Some(py) = parts.next() else { continue };
            let Some(path) = parts.next() else { continue };
            if name.is_empty() || path.is_empty() {
                continue;
            }
            let is_dir = flag == "D";
            let parent = Path::new(path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            loaded.push(IndexedFile {
                name: name.to_string(),
                lower_name: name.to_lowercase(),
                path: path.to_string(),
                lower_path: path.to_lowercase(),
                parent,
                is_dir,
                pinyin_initials: py.to_string(),
            });
        }
        let n = loaded.len();
        if n > 0 {
            if let Ok(mut guard) = self.entries.write() {
                *guard = loaded;
                self.count.store(n, Ordering::Relaxed);
            }
        }
        n
    }

    /// Persist the current file index snapshot atomically to disk.
    pub fn save_snapshot(&self, cache_path: &Path) {
        let Ok(guard) = self.entries.read() else {
            return;
        };
        if guard.is_empty() {
            return;
        }
        let mut buf = String::with_capacity(guard.len() * 64);
        for item in guard.iter() {
            let flag = if item.is_dir { 'D' } else { 'F' };
            // Strip any rare tab/newline in filenames
            if item.path.contains('\t') || item.path.contains('\n') {
                continue;
            }
            buf.push(flag);
            buf.push('\t');
            buf.push_str(&item.name);
            buf.push('\t');
            buf.push_str(&item.pinyin_initials);
            buf.push('\t');
            buf.push_str(&item.path);
            buf.push('\n');
        }
        let tmp = cache_path.with_extension("cache.tmp");
        if std::fs::write(&tmp, buf).is_ok() {
            let _ = std::fs::rename(&tmp, cache_path);
        }
    }

    /// Spawn a two-stage background indexer:
    /// Stage 1 (<200ms): User profile folders + configured workspace roots.
    /// Stage 2 (background): All fixed local drives (C:\, D:\, ...) skipping noisy system/build dirs.
    pub fn start_background_scan(
        self: &Arc<Self>,
        workspace_roots: Vec<String>,
        cache_path: Option<PathBuf>,
    ) {
        if self.indexing.swap(true, Ordering::SeqCst) {
            return; // already indexing
        }
        let idx = Arc::clone(self);
        std::thread::spawn(move || {
            let scan_start = std::time::Instant::now();
            let mut seen = HashSet::with_capacity(16_384);
            let mut collected = Vec::with_capacity(16_384);

            // Stage 1: Priority user folders + workspace roots (publish after each root for instant search)
            let mut priority_roots: Vec<(PathBuf, usize)> = Vec::new();
            if let Ok(profile) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
                let base = PathBuf::from(profile);
                for (sub, depth) in [
                    ("Desktop", 4),
                    ("Downloads", 3),
                    ("Documents", 4),
                    ("Pictures", 2),
                    ("Videos", 2),
                    ("Music", 2),
                ] {
                    let p = base.join(sub);
                    if p.is_dir() {
                        priority_roots.push((p, depth));
                    }
                }
            }
            for wr in &workspace_roots {
                let p = PathBuf::from(wr.trim());
                if p.is_dir() {
                    priority_roots.push((p, 5));
                }
            }

            let had_snapshot = idx.len() > 0;
            let publish = |idx: &Arc<FileIndex>, items: &Vec<IndexedFile>| {
                if let Ok(mut guard) = idx.entries.write() {
                    *guard = items.clone();
                    idx.count.store(guard.len(), Ordering::Relaxed);
                }
            };

            for (root, depth) in priority_roots {
                walk_files_iterative(&root, depth, 50_000, &mut seen, &mut collected, |cur| {
                    if !had_snapshot {
                        publish(&idx, cur);
                    }
                });
                if !had_snapshot {
                    publish(&idx, &collected);
                }
            }

            // Stage 2: Scan all fixed local drives (C:\, D:\, E:\, ...)
            let drives = enumerate_fixed_drives();
            const MAX_TOTAL_FILES: usize = 220_000;
            for drive in drives {
                if collected.len() >= MAX_TOTAL_FILES {
                    break;
                }
                walk_files_iterative(&drive, 6, MAX_TOTAL_FILES, &mut seen, &mut collected, |cur| {
                    if !had_snapshot {
                        publish(&idx, cur);
                    }
                });
                if !had_snapshot {
                    publish(&idx, &collected);
                }
            }

            // Final atomic swap & save snapshot for next 0.1s cold start
            publish(&idx, &collected);
            if let Some(ref cp) = cache_path {
                idx.save_snapshot(cp);
            }

            idx.last_scan_ms
                .store(scan_start.elapsed().as_millis() as u64, Ordering::Relaxed);
            idx.indexing.store(false, Ordering::Relaxed);
        });
    }

    pub fn upsert_path(&self, path: &Path) {
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
            return;
        };
        let lower_name = name.to_lowercase();
        let is_dir = path.is_dir();
        if is_dir && is_skipped_dir_name(&lower_name) {
            return;
        }
        if !is_dir
            && (lower_name == "desktop.ini"
                || lower_name == "thumbs.db"
                || lower_name.ends_with(".lnk")
                || lower_name.ends_with(".tmp"))
        {
            return;
        }
        // Skip paths inside noisy directories
        let full = path.to_string_lossy().to_string();
        let lower_path = full.to_lowercase();
        #[cfg(target_os = "macos")]
        if path.ancestors().skip(1).any(|parent| {
            parent.file_name().and_then(|name| name.to_str())
                .is_some_and(|name| is_skipped_dir_name(&name.to_lowercase()))
        }) {
            return;
        }
        if lower_path.contains("\\node_modules\\")
            || lower_path.contains("\\.git\\")
            || lower_path.contains("\\target\\")
        {
            return;
        }

        let parent = path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let pinyin_initials = if name.is_ascii() {
            String::new()
        } else {
            compute_pinyin(&name).1
        };

        let entry = IndexedFile {
            name,
            lower_name,
            path: full,
            lower_path: lower_path.clone(),
            parent,
            is_dir,
            pinyin_initials,
        };

        if let Ok(mut guard) = self.entries.write() {
            if let Some(existing) = guard.iter_mut().find(|e| e.lower_path == lower_path) {
                *existing = entry;
            } else {
                guard.push(entry);
                self.count.store(guard.len(), Ordering::Relaxed);
            }
        }
    }

    pub fn remove_path(&self, path: &Path) {
        let lower_path = path.to_string_lossy().to_lowercase();
        if let Ok(mut guard) = self.entries.write() {
            let before = guard.len();
            guard.retain(|e| e.lower_path != lower_path);
            if guard.len() != before {
                self.count.store(guard.len(), Ordering::Relaxed);
            }
        }
    }

    /// Start a background filesystem watcher (`notify`) for Desktop, Downloads, Documents, and workspace roots
    /// so newly downloaded or created files appear in search results in real time.
    pub fn start_live_watcher(self: &Arc<Self>, workspace_roots: Vec<String>) {
        let idx = Arc::clone(self);
        std::thread::spawn(move || {
            use notify::{EventKind, RecursiveMode, Watcher};
            let idx_cb = Arc::clone(&idx);
            let Ok(mut watcher) = notify::recommended_watcher(
                move |res: Result<notify::Event, notify::Error>| {
                    let Ok(event) = res else { return };
                    match event.kind {
                        EventKind::Create(_) | EventKind::Modify(notify::event::ModifyKind::Name(_)) => {
                            for p in event.paths {
                                if p.exists() {
                                    idx_cb.upsert_path(&p);
                                } else {
                                    idx_cb.remove_path(&p);
                                }
                            }
                        }
                        EventKind::Remove(_) => {
                            for p in event.paths {
                                idx_cb.remove_path(&p);
                            }
                        }
                        _ => {}
                    }
                },
            ) else {
                return;
            };

            let mut watch_dirs = Vec::new();
            if let Ok(profile) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
                let base = PathBuf::from(profile);
                for sub in ["Desktop", "Downloads", "Documents"] {
                    let p = base.join(sub);
                    if p.is_dir() {
                        watch_dirs.push(p);
                    }
                }
            }
            for wr in workspace_roots {
                let p = PathBuf::from(wr.trim());
                if p.is_dir() {
                    watch_dirs.push(p);
                }
            }

            for dir in watch_dirs {
                let _ = watcher.watch(&dir, RecursiveMode::Recursive);
            }

            // Keep watcher alive for the lifetime of the application
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        });
    }

    /// Search local files & folders with multi-token, Pinyin initials, and direct path browsing.
    pub fn search(&self, query: &str, limit: usize) -> Vec<FileEntry> {
        let q = query.trim();
        if q.is_empty() {
            return Vec::new();
        }

        // Direct path navigation (e.g., "D:\", "D:\JavaProject\", "C:\Users\")
        if let Some(path) = direct_path(q, cfg!(windows), std::env::var_os("HOME").as_deref().map(Path::new)) {
            return browse_directory_path(&path, limit);
        }

        let lower = q.to_lowercase();
        let mut extensions = Vec::new();
        let mut directories = None;
        let mut tokens = Vec::new();
        for word in lower.split_whitespace() {
            match word {
                "type:dir" | "type:folder" => directories = Some(true),
                "type:file" => directories = Some(false),
                _ if word.starts_with("ext:") && word.len() > 4 => {
                    extensions.extend(word[4..].split(',').map(|s| s.trim_start_matches('.')).filter(|s| !s.is_empty()));
                }
                _ => tokens.push(word),
            }
        }
        if tokens.is_empty() && directories.is_none() && extensions.is_empty() {
            return Vec::new();
        }
        let phrase = tokens.join(" ");

        let Ok(guard) = self.entries.read() else {
            return Vec::new();
        };

        let mut scored: Vec<(i32, &IndexedFile, Vec<usize>)> = Vec::with_capacity(64);

        for item in guard.iter() {
            if directories.is_some_and(|dir| dir != item.is_dir) {
                continue;
            }
            if !extensions.is_empty() {
                if item.is_dir || !item.lower_name.rsplit_once('.').is_some_and(|(name, ext)| {
                    !name.is_empty() && extensions.contains(&ext)
                }) {
                    continue;
                }
            }
            // Fast path pre-filter: every token must match name, path, or pinyin initials
            let mut all_match = true;
            let mut score = 0i32;
            let mut matched_indices = Vec::new();

            if tokens.is_empty() {
                score = 500;
            } else if tokens.len() == 1 {
                let tok = tokens[0];
                if item.lower_name == tok {
                    score = 1150;
                    matched_indices = (0..item.name.chars().count()).collect();
                } else if !item.is_dir && item.lower_name.rsplit_once('.').is_some_and(|(stem, _)| stem == tok) {
                    score = 1080;
                    matched_indices = (0..tok.chars().count()).collect();
                } else if item.lower_name.starts_with(tok) {
                    let tok_chars = tok.chars().count();
                    score = 1000 - ((item.name.chars().count() as i32 - tok_chars as i32) * 2).min(150);
                    matched_indices = (0..tok_chars).collect();
                } else if !item.pinyin_initials.is_empty() && item.pinyin_initials.starts_with(tok) {
                    score = 920;
                    let name_chars: Vec<char> = item.name.chars().collect();
                    matched_indices = map_pinyin_initial_indices(&name_chars, tok.chars().count());
                } else if let Some(byte_pos) = item.lower_name.find(tok) {
                    let char_pos = item.lower_name[..byte_pos].chars().count();
                    score = 780 - (char_pos as i32 * 3).min(140) - (item.name.len() as i32).min(80);
                    matched_indices = (char_pos..char_pos + tok.chars().count()).collect();
                } else if !item.pinyin_initials.is_empty() && item.pinyin_initials.contains(tok) {
                    score = 650;
                } else if tok.len() >= 3 && item.lower_path.contains(tok) {
                    score = 450;
                } else {
                    all_match = false;
                }
            } else {
                // Multi-token search (e.g. "flinx cargo" or "2026 pdf")
                for &tok in &tokens {
                    if let Some(pos) = item.lower_name.find(tok) {
                        score += if pos == 0 { 410 } else { 360 };
                        let start = item.lower_name[..pos].chars().count();
                        matched_indices.extend(start..start + tok.chars().count());
                    } else if !item.pinyin_initials.is_empty() && item.pinyin_initials.contains(tok) {
                        score += 300;
                    } else if item.lower_path.contains(tok) {
                        score += 200;
                    } else {
                        all_match = false;
                        break;
                    }
                }
                if all_match {
                    matched_indices.sort_unstable();
                    matched_indices.dedup();
                    score = score * 2 / tokens.len() as i32;
                    if item.lower_name == phrase {
                        score = 1150;
                    } else if item.lower_name.starts_with(&phrase) {
                        score = 1000;
                    }
                }
            }

            if !all_match {
                continue;
            }

            // Slight boost for directories & shallower paths
            if item.is_dir {
                score += 25;
            }
            let depth_penalty = (item.path.matches(['\\', '/']).count() as i32 * 8).min(64);
            score -= depth_penalty;

            scored.push((score, item, matched_indices));
        }

        let rank = |a: &(i32, &IndexedFile, Vec<usize>), b: &(i32, &IndexedFile, Vec<usize>)| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.name.len().cmp(&b.1.name.len()))
                .then_with(|| a.1.lower_path.cmp(&b.1.lower_path))
                .then_with(|| a.1.path.cmp(&b.1.path))
        };
        if scored.len() > limit {
            scored.select_nth_unstable_by(limit, rank);
            scored.truncate(limit);
        }
        scored.sort_unstable_by(rank);

        scored
            .into_iter()
            .map(|(score, f, matched_indices)| FileEntry {
                name: f.name.clone(),
                path: f.path.clone(),
                parent: f.parent.clone(),
                is_dir: f.is_dir,
                pinyin_full: String::new(),
                pinyin_initials: f.pinyin_initials.clone(),
                score,
                matched_indices,
            })
            .collect()
    }
}

fn direct_path(q: &str, windows: bool, home: Option<&Path>) -> Option<String> {
    if !windows {
        if q == "~" || q.starts_with("~/") {
            let base = home?.to_str()?.trim_end_matches('/');
            return Some(format!("{base}/{}", q.strip_prefix("~/").unwrap_or("")));
        }
        return q.starts_with('/').then(|| q.to_owned());
    }
    looks_like_windows_path(q).then(|| {
        if q.len() == 2 { format!("{q}\\") } else { q.replace('/', "\\") }
    })
}

fn looks_like_windows_path(q: &str) -> bool {
    let bytes = q.as_bytes();
    bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes.len() == 2 || bytes[2] == b'\\' || bytes[2] == b'/')
}

fn browse_directory_path(raw: &str, limit: usize) -> Vec<FileEntry> {
    let p = Path::new(raw);
    let (dir, prefix) = if raw.ends_with(std::path::MAIN_SEPARATOR) && p.is_dir() {
        (p.to_path_buf(), String::new())
    } else if let Some(parent) = p.parent() {
        let file_part = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        (parent.to_path_buf(), file_part)
    } else {
        return Vec::new();
    };

    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for entry in rd.flatten() {
        let ep = entry.path();
        let Some(name) = ep.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
            continue;
        };
        let lower = name.to_lowercase();
        let is_dir = ep.is_dir();
        let (mut score, matched_indices) = if prefix.is_empty() {
            (if is_dir { 1000 } else { 900 }, Vec::new())
        } else if lower.starts_with(&prefix) {
            (
                if is_dir { 1200 } else { 1100 },
                (0..prefix.chars().count()).collect(),
            )
        } else if let Some(bp) = lower.find(&prefix) {
            let cp = lower[..bp].chars().count();
            (
                if is_dir { 1000 } else { 900 },
                (cp..cp + prefix.chars().count()).collect(),
            )
        } else {
            let (py_full, py_init) = compute_pinyin(&name);
            if let Some(m) = smart_match(&prefix, &name, &py_full, &py_init, "") {
                (m.score + if is_dir { 50 } else { 0 }, m.matched_indices)
            } else {
                continue;
            }
        };
        if is_dir && prefix.is_empty() {
            score += 50;
        }
        out.push(FileEntry {
            name,
            path: ep.to_string_lossy().to_string(),
            parent: dir.to_string_lossy().to_string(),
            is_dir,
            pinyin_full: String::new(),
            pinyin_initials: String::new(),
            score,
            matched_indices,
        });
    }

    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.is_dir.cmp(&a.is_dir))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out.truncate(limit);
    out
}

fn enumerate_fixed_drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut drives = Vec::new();
        for letter in b'C'..=b'Z' {
            let root = format!("{}:\\", letter as char);
            if Path::new(&root).is_dir() {
                drives.push(PathBuf::from(root));
            }
        }
        drives
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            vec![PathBuf::from(home)]
        } else {
            Vec::new()
        }
    }
}

fn is_skipped_dir_name(lower: &str) -> bool {
    #[cfg(target_os = "macos")]
    if lower.starts_with('.') || lower == "library" || lower.ends_with(".app") {
        return true;
    }
    const SKIP: &[&str] = &[
        "windows",
        "$recycle.bin",
        "system volume information",
        "programdata",
        "appdata",
        "node_modules",
        ".git",
        "target",
        ".venv",
        "venv",
        "__pycache__",
        ".cache",
        ".cargo",
        ".rustup",
        ".gradle",
        ".m2",
        ".npm",
        ".pnpm-store",
        "winsxs",
        "perflogs",
        "recovery",
        "msocache",
        "config.msi",
        "$winreagent",
        "program files",
        "program files (x86)",
    ];
    lower.starts_with('.') || SKIP.contains(&lower)
}

fn walk_files_iterative<F: Fn(&Vec<IndexedFile>)>(
    root: &Path,
    max_depth: usize,
    max_total: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<IndexedFile>,
    on_batch: F,
) {
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    let mut last_published = out.len();

    while let Some((dir, depth)) = stack.pop() {
        if depth > max_depth || out.len() >= max_total {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let parent_str = dir.to_string_lossy().to_string();

        for entry in rd.flatten() {
            if out.len() >= max_total {
                break;
            }
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(|s| s.to_string())
            else {
                continue;
            };
            let lower_name = name.to_lowercase();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let is_dir = ft.is_dir();

            if is_dir && is_skipped_dir_name(&lower_name) {
                continue;
            }
            if !is_dir
                && (lower_name == "desktop.ini"
                    || lower_name == "thumbs.db"
                    || lower_name.ends_with(".lnk")
                    || lower_name.ends_with(".tmp"))
            {
                continue;
            }

            let full = path.to_string_lossy().to_string();
            if !seen.insert(full.clone()) {
                continue;
            }

            let pinyin_initials = if name.is_ascii() {
                String::new()
            } else {
                compute_pinyin(&name).1
            };

            let lower_path = full.to_lowercase();
            out.push(IndexedFile {
                name,
                lower_name,
                path: full,
                lower_path,
                parent: parent_str.clone(),
                is_dir,
                pinyin_initials,
            });

            if out.len() - last_published >= 2500 {
                last_published = out.len();
                on_batch(out);
            }

            if is_dir && depth < max_depth {
                stack.push((path, depth + 1));
            }
        }
    }
}

pub fn scan_quick_files() -> Vec<FileEntry> {
    Vec::new()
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

    results.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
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

// ---- Pure Rust Math Expression Evaluator ----

pub fn eval_math_expression(input: &str) -> Option<f64> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > 160 {
        return None;
    }
    let has_math_cue = trimmed.contains('+')
        || trimmed.contains('-')
        || trimmed.contains('*')
        || trimmed.contains('/')
        || trimmed.contains('^')
        || trimmed.contains('%')
        || trimmed.contains('(')
        || trimmed.starts_with("0x")
        || trimmed.starts_with("0X");
    if !has_math_cue {
        return None;
    }

    let tokens = tokenize_math(trimmed)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = MathParser { tokens, pos: 0 };
    let val = parser.parse_expr()?;
    if parser.pos != parser.tokens.len() || !val.is_finite() {
        return None;
    }
    Some(val)
}

#[derive(Debug, Clone)]
enum MathTok {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn tokenize_math(s: &str) -> Option<Vec<MathTok>> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '0' && i + 1 < chars.len() && (chars[i + 1] == 'x' || chars[i + 1] == 'X') {
            i += 2;
            let start = i;
            while i < chars.len() && chars[i].is_ascii_hexdigit() {
                i += 1;
            }
            if i == start {
                return None;
            }
            let hex: String = chars[start..i].iter().collect();
            let v = u64::from_str_radix(&hex, 16).ok()? as f64;
            out.push(MathTok::Num(v));
            continue;
        }
        if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num_str: String = chars[start..i].iter().collect();
            let v: f64 = num_str.parse().ok()?;
            out.push(MathTok::Num(v));
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect::<String>().to_lowercase();
            out.push(MathTok::Ident(ident));
            continue;
        }
        match c {
            '+' => out.push(MathTok::Plus),
            '-' => out.push(MathTok::Minus),
            '*' => out.push(MathTok::Star),
            '/' => out.push(MathTok::Slash),
            '%' => out.push(MathTok::Percent),
            '^' => out.push(MathTok::Caret),
            '(' => out.push(MathTok::LParen),
            ')' => out.push(MathTok::RParen),
            _ => return None,
        }
        i += 1;
    }
    Some(out)
}

struct MathParser {
    tokens: Vec<MathTok>,
    pos: usize,
}

impl MathParser {
    fn peek(&self) -> Option<&MathTok> {
        self.tokens.get(self.pos)
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut left = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                MathTok::Plus => {
                    self.pos += 1;
                    left += self.parse_term()?;
                }
                MathTok::Minus => {
                    self.pos += 1;
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut left = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                MathTok::Star => {
                    self.pos += 1;
                    left *= self.parse_power()?;
                }
                MathTok::Slash => {
                    self.pos += 1;
                    let right = self.parse_power()?;
                    if right == 0.0 {
                        return None;
                    }
                    left /= right;
                }
                MathTok::Percent => {
                    self.pos += 1;
                    let right = self.parse_power()?;
                    if right == 0.0 {
                        return None;
                    }
                    left %= right;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(MathTok::Caret)) {
            self.pos += 1;
            let exp = self.parse_power()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(MathTok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(MathTok::Minus) => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()?.clone() {
            MathTok::Num(v) => {
                self.pos += 1;
                Some(v)
            }
            MathTok::LParen => {
                self.pos += 1;
                let v = self.parse_expr()?;
                if !matches!(self.peek(), Some(MathTok::RParen)) {
                    return None;
                }
                self.pos += 1;
                Some(v)
            }
            MathTok::Ident(name) => {
                self.pos += 1;
                match name.as_str() {
                    "pi" => Some(std::f64::consts::PI),
                    "e" => Some(std::f64::consts::E),
                    func => {
                        if !matches!(self.peek(), Some(MathTok::LParen)) {
                            return None;
                        }
                        self.pos += 1;
                        let arg = self.parse_expr()?;
                        if !matches!(self.peek(), Some(MathTok::RParen)) {
                            return None;
                        }
                        self.pos += 1;
                        match func {
                            "sqrt" => Some(arg.sqrt()),
                            "abs" => Some(arg.abs()),
                            "round" => Some(arg.round()),
                            "floor" => Some(arg.floor()),
                            "ceil" => Some(arg.ceil()),
                            "sin" => Some(arg.sin()),
                            "cos" => Some(arg.cos()),
                            "ln" => Some(arg.ln()),
                            "log" | "log10" => Some(arg.log10()),
                            _ => None,
                        }
                    }
                }
            }
            _ => None,
        }
    }
}

fn format_number(val: f64) -> String {
    if (val - val.round()).abs() < 1e-10 && val.abs() < 1e15 {
        format!("{}", val.round() as i64)
    } else {
        let s = format!("{:.6}", val);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_filters_and_ranking() {
        let index = FileIndex::new();
        for (parent, name, is_dir) in [
            ("z", "报表.xlsx", false), ("a", "报表.xlsx", false),
            ("a", "报表新版.xlsx", false), ("a", "报表.xls", false),
            ("a", "报表.xlsx", true), ("a", "年度 报表.txt", false),
            ("a", "年度报表.txt", false),
        ] {
            let path = format!("{parent}/{name}");
            index.entries.write().unwrap().push(IndexedFile {
                name: name.into(), lower_name: name.to_lowercase(),
                lower_path: path.to_lowercase(), path, parent: parent.into(),
                is_dir, pinyin_initials: String::new(),
            });
        }
        let files = index.search("报表 ext:.XLSX", 2);
        assert_eq!(files[0].path, "a/报表.xlsx");
        assert_eq!(files[1].path, "z/报表.xlsx");
        assert_eq!(index.search("ext:xls,xlsx", 10).len(), 4);
        assert_eq!(index.search("报表 type:dir", 10).len(), 1);
        assert_eq!(index.search("type:file", 10).len(), 6);
        assert!(index.search("type:dir ext:xlsx", 10).is_empty());
        let phrase = index.search("年度 报表", 10);
        assert_eq!(phrase[0].name, "年度 报表.txt");
        assert_eq!(phrase[0].matched_indices, [0, 1, 3, 4]);
    }

    #[test]
    fn direct_navigation_preserves_platform_separators_and_home() {
        let home = Some(Path::new("/Users/test user"));
        assert_eq!(direct_path("~/代码/", false, home).as_deref(), Some("/Users/test user/代码/"));
        assert_eq!(direct_path("~", false, home).as_deref(), Some("/Users/test user/"));
        assert_eq!(direct_path("/tmp/", false, None).as_deref(), Some("/tmp/"));
        assert_eq!(direct_path("~/", false, None), None);
        assert_eq!(direct_path("D:", true, None).as_deref(), Some("D:\\"));
        assert_eq!(direct_path("D:/dev", true, None).as_deref(), Some("D:\\dev"));
        assert_eq!(direct_path("word", false, home), None);
    }

    #[test]
    fn evaluates_math_expressions() {
        assert_eq!(eval_math_expression("(128 * 4) + 2^10"), Some(1536.0));
        assert_eq!(eval_math_expression("sqrt(144) + 3"), Some(15.0));
        assert_eq!(eval_math_expression("0xff + 1"), Some(256.0));
        assert_eq!(eval_math_expression("plain text"), None);
    }

    #[test]
    fn expands_snippet_variables() {
        let out = expand_snippet_template("Hi {{clipboard}} {{uuid}}", Some("Flinx"));
        assert!(out.starts_with("Hi Flinx "));
        assert!(!out.contains("{{uuid}}"));
    }

    #[test]
    fn parses_hex_color() {
        let res = parse_color_query("#f59e0b").unwrap();
        assert_eq!(res.value, "rgb(245, 158, 11)");
    }

    #[test]
    fn smart_pinyin_and_fuzzy_ranking() {
        let (py_wx, init_wx) = compute_pinyin("微信");
        let m_wx = smart_match("wx", "微信", &py_wx, &init_wx, "wechat").unwrap();
        assert!(m_wx.score >= 1000);
        assert_eq!(m_wx.matched_indices, vec![0, 1]);

        let m_weixin = smart_match("weixin", "微信", &py_wx, &init_wx, "wechat").unwrap();
        assert!(m_weixin.score >= 950);

        let (py_jsq, init_jsq) = compute_pinyin("计算器");
        let m_jsq = smart_match("jsq", "计算器", &py_jsq, &init_jsq, "calc").unwrap();
        assert!(m_jsq.score >= 1000);

        let exact = fuzzy_score("flinx", "Flinx").unwrap();
        let prefix = fuzzy_score("flinx", "Flinx Desktop").unwrap();
        let initials = fuzzy_score("vsc", "Visual Studio Code").unwrap();
        let word = fuzzy_score("code", "Visual Studio Code").unwrap();
        let sub = fuzzy_score("code", "Encoder Tool").unwrap();
        assert!(exact > prefix);
        assert!(initials > 800);
        assert!(word > sub);
        assert_eq!(fuzzy_score("xyz", "Visual Studio Code"), None);
    }

    #[test]
    fn math_edge_cases_and_live_system_scanners() {
        assert_eq!(eval_math_expression("2 + 3 * 4^2"), Some(50.0));
        assert_eq!(eval_math_expression("-10 + (20 / 4)"), Some(-5.0));
        assert_eq!(eval_math_expression("10 / 0"), None);
        assert_eq!(eval_math_expression("((1+2)"), None);

        let ports = list_listening_ports(None).expect("list ports");
        assert!(!ports.is_empty());

        let apps = scan_installed_apps();
        assert!(!apps.is_empty());
        assert!(apps.iter().any(|a| a.name == "计算器"));
        assert!(!apps.iter().any(|a| a.name.to_lowercase().contains("uninstall")));

        // Custom web search keyword matching
        let engines = default_web_search_engines();
        let m = match_web_search_keyword("gh tauri v2", &engines).expect("gh match");
        assert_eq!(m.engine_name, "GitHub");
        assert!(m.url.contains("github.com/search?q=tauri+v2"));

        // Incremental FileIndex upsert/remove + snapshot persistence roundtrip
        let idx = FileIndex::new();
        let p = PathBuf::from(r"D:\Temp\flinx_live_watch_test.md");
        idx.upsert_path(&p);
        assert_eq!(idx.len(), 1);
        assert_eq!(idx.search("flinx_live_watch", 5).len(), 1);

        let snap = std::env::temp_dir().join(format!("flinx_snap_{}.cache", std::process::id()));
        idx.save_snapshot(&snap);
        let idx2 = FileIndex::new();
        assert_eq!(idx2.load_snapshot(&snap), 1);
        assert_eq!(idx2.search("flinx_live_watch", 5).len(), 1);
        let _ = std::fs::remove_file(&snap);

        idx.remove_path(&p);
        assert_eq!(idx.len(), 0);

        // Script command execution
        #[cfg(not(windows))]
        let run = run_script_command("sh", "printf flinx-ok", None).expect("run sh");
        #[cfg(windows)]
        let run = run_script_command("powershell", "Write-Output 'flinx-ok'", None).expect("run ps");
        assert_eq!(run.exit_code, 0);
        assert_eq!(run.stdout, "flinx-ok");
    }

    #[test]
    fn smart_converters_and_direction_a_c_parsers() {
        // 1. Timestamp bidirectional
        let ts_res = evaluate_smart_converters("1700000000");
        assert_eq!(ts_res.len(), 1);
        assert!(ts_res[0].value.contains("2023-11-"));

        let date_res = evaluate_smart_converters("2026-12-27 19:00:00");
        assert_eq!(date_res.len(), 1);
        assert!(date_res[0].value.chars().all(|c| c.is_ascii_digit()));

        // 2. Cron parser
        let cron_res = evaluate_smart_converters("cron 0 9 * * 1-5");
        assert_eq!(cron_res.len(), 1);
        assert!(cron_res[0].value.contains("09:00"));
        assert!(cron_res[0].subtitle.as_deref().unwrap().contains("接下来 5 次"));

        // 3. Radix / Bytes / CSS px-rem / Temp
        let hex_res = evaluate_smart_converters("255 to hex");
        assert_eq!(hex_res[0].value, "0xFF");

        let byte_res = evaluate_smart_converters("128mb to kb");
        assert_eq!(byte_res[0].value, "131072 KB");

        let css_res = evaluate_smart_converters("24px to rem");
        assert_eq!(css_res[0].value, "1.5rem");

        let temp_res = evaluate_smart_converters("0c to f");
        assert_eq!(temp_res[0].value, "32 °F");

        // 4. Local JWT decoding
        let sample_jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkZsaW54IiwiZXhwIjoxOTk5OTk5OTk5fQ.sig1234567890";
        let jwt_res = evaluate_smart_converters(sample_jwt);
        assert_eq!(jwt_res.len(), 1);
        assert!(jwt_res[0].value.contains("\"name\": \"Flinx\""));
        assert!(jwt_res[0].subtitle.as_deref().unwrap().contains("alg=HS256"));

        // 5. Parameterized script substitution
        assert!(script_expects_args("ping -n 4 {{arg}}"));
        assert_eq!(
            substitute_script_args("ping -n {{1}} {{2}}", "4 8.8.8.8"),
            "ping -n 4 8.8.8.8"
        );
        assert_eq!(
            substitute_script_args("ping -n 4 {{arg}}", "github.com"),
            "ping -n 4 github.com"
        );

        // 6. Timer query parsing (including Unicode safety) & system commands search
        let t = parse_timer_query("timer 15m 喝水").expect("timer parse");
        assert_eq!(t.seconds, 900);
        assert_eq!(t.label, "喝水");
        // Must not panic on Unicode characters whose lowercase expands in UTF-8 byte length
        let t_uni = parse_timer_query("TIMER 5m İstanbul").expect("unicode timer");
        assert_eq!(t_uni.seconds, 300);
        assert_eq!(t_uni.label, "İstanbul");

        // Sensible Unix timestamp bounds (reject 0000123456)
        assert!(evaluate_smart_converters("0000123456").is_empty());

        let cmds = search_system_commands("suoping");
        assert_eq!(cmds.iter().any(|c| c.id == "lock"), cfg!(windows));
        #[cfg(not(windows))]
        {
            assert!(execute_system_command("lock").is_err());
            assert_eq!(sources::parse_file_uri_to_path("file:///Users/Test%20User/dev").as_deref(), Some("/Users/Test User/dev"));
        }

        // 7. File URI parser for VS Code / Cursor
        #[cfg(windows)]
        {
            let p = sources::parse_file_uri_to_path("file:///d%3A/JavaProject/flinx").unwrap();
            assert_eq!(p, r"D:\JavaProject\flinx");
        }
    }

    #[test]
    fn lists_processes_and_previews_files_safely() {
        // Process listing returns live system processes sorted by memory descending
        let procs = list_processes(None, 15);
        assert!(!procs.is_empty());
        assert!(procs.windows(2).all(|w| w[0].memory_mb >= w[1].memory_mb));
        let self_pid = std::process::id();
        assert!(procs.iter().all(|p| p.pid != self_pid && p.pid != 0));

        // File & directory preview (text, truncation, binary, dir)
        let dir = std::env::temp_dir().join(format!("flinx_preview_{}", Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();

        let rs_file = dir.join("main.rs");
        let lines = (1..=150)
            .map(|i| format!("let x_{i} = \"你好世界\";"))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&rs_file, &lines).unwrap();

        let p_text = preview_file(&rs_file.to_string_lossy()).unwrap();
        assert_eq!(p_text.kind, "text");
        assert_eq!(p_text.language.as_deref(), Some("Rust"));
        assert_eq!(p_text.line_count, Some(120));
        assert!(p_text.truncated);
        assert!(p_text.text_content.as_deref().unwrap().contains("你好世界"));

        let bin_file = dir.join("blob.bin");
        std::fs::write(&bin_file, b"\x00\x01\x02\xffbinary").unwrap();
        let p_bin = preview_file(&bin_file.to_string_lossy()).unwrap();
        assert_eq!(p_bin.kind, "binary");
        assert!(p_bin.text_content.is_none());

        let p_dir = preview_file(&dir.to_string_lossy()).unwrap();
        assert_eq!(p_dir.kind, "dir");
        assert_eq!(p_dir.dir_total_count, Some(3));
        assert_eq!(p_dir.dir_entries[0], "sub/");

        // Browse directory with prefix & pinyin matching
        let dir_q = format!("{}{}", dir.to_string_lossy(), std::path::MAIN_SEPARATOR);
        let browsed = browse_directory_path(&dir_q, 20);
        assert_eq!(browsed.len(), 3);
        assert!(browsed[0].is_dir);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
