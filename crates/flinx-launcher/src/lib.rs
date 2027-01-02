pub mod converters;
pub mod sources;
pub mod windows_integration;
pub mod everything;
pub mod file_index;
pub mod grep;
pub mod math;
pub mod plugins;
pub mod preview;
pub mod script_filter;
pub mod system_ops;

pub use everything::{parse_everything_lines, resolve_everything_cli, search_with_everything};
pub use file_index::{scan_quick_files, FileIndex, IndexedFile};
#[cfg(test)]
pub(crate) use file_index::{browse_directory_path, direct_path};
pub use grep::{grep_in_roots, GrepMatch};
pub use math::eval_math_expression;
pub(crate) use math::format_number;
pub use plugins::{
    load_local_plugins, scaffold_sample_plugin, scan_local_plugins, LocalPlugin,
    LocalPluginsScanResult, PluginLoadError, PluginLoadErrorKind, PluginManifest,
};
pub use preview::preview_file;
pub use script_filter::{
    execute_script_filter, parse_script_filter_output, ScriptFilterItem, ScriptFilterResult,
};
pub use system_ops::{
    extract_file_icon_data_url, launch_as_admin, launch_path, open_path_in_terminal,
    open_project_with, scan_git_projects, scan_installed_apps,
};
#[cfg(target_os = "macos")]
pub use system_ops::mac_open;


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

use chrono::{Local, Utc};
use netstat2::{get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState};
use pinyin::ToPinyin;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::UdpSocket;
use std::path::Path;
use std::process::Command;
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
            let subtitle = if (val - val.round()).abs() < 1e-10 && (0.0..1e15).contains(&val) {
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


#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
        assert!(script_expects_args("echo {{query}}"));
        assert_eq!(
            substitute_script_args("ping -n {{1}} {{2}}", "4 8.8.8.8"),
            "ping -n 4 8.8.8.8"
        );
        assert_eq!(
            substitute_script_args("ping -n 4 {{arg}}", "github.com"),
            "ping -n 4 github.com"
        );
        assert_eq!(
            substitute_script_args("q='{{query}}' a='{{arg}}'", "hello"),
            "q='hello' a='hello'"
        );
        assert_eq!(
            substitute_script_args("q='{{query}}' a='{{arg}}' s='{{args}}'", "   "),
            "q='' a='' s=''"
        );
        let presets = script_presets();
        assert!(presets.iter().any(|p| p.keyword == "ssh" && p.mode == "script_filter"));
        assert!(presets.iter().any(|p| p.keyword == "gitb" && p.mode == "script_filter"));
        assert!(presets.iter().any(|p| p.keyword == "dockerps" && p.mode == "script_filter"));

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
