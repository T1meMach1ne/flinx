pub mod converters;
pub mod sources;
pub mod windows_integration;
pub mod everything;
pub mod file_index;
pub mod grep;
pub mod math;
pub mod preview;
pub mod system_ops;

pub use everything::{parse_everything_lines, resolve_everything_cli, search_with_everything};
pub use file_index::{FileIndex, IndexedFile};
#[cfg(test)]
pub(crate) use file_index::{browse_directory_path, direct_path};
pub use grep::{grep_in_roots, GrepMatch};
pub use math::eval_math_expression;
pub(crate) use math::format_number;
pub use preview::preview_file;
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
    list_open_explorer_folders, list_open_windows, perform_window_action,
    search_open_windows, search_system_commands, SystemCommandEntry, WindowEntry,
};

use chrono::{Local, Utc};
use pinyin::ToPinyin;
use serde::{Deserialize, Serialize};
use std::net::UdpSocket;
use std::path::Path;
use std::process::Command;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum LauncherError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Process error: {0}")]
    Process(String),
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

const DEFAULT_WEB_SEARCH_ENGINES: &[(&str, &str, &str)] = &[
    ("gh", "GitHub", "https://github.com/search?q={query}"),
    ("g", "Google", "https://www.google.com/search?q={query}"),
    ("bd", "百度", "https://www.baidu.com/s?wd={query}"),
    ("npm", "npm", "https://www.npmjs.com/search?q={query}"),
    ("crates", "crates.io", "https://crates.io/search?q={query}"),
    ("mdn", "MDN", "https://developer.mozilla.org/en-US/search?q={query}"),
];

pub fn default_web_search_engines() -> Vec<WebSearchEngine> {
    DEFAULT_WEB_SEARCH_ENGINES
        .iter()
        .map(|&(keyword, name, url_template)| WebSearchEngine {
            keyword: keyword.to_string(),
            name: name.to_string(),
            url_template: url_template.to_string(),
        })
        .collect()
}

fn percent_encode_query(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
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

fn match_aliases(aliases: &str, q: &str) -> Option<MatchResult> {
    if aliases.is_empty() {
        return None;
    }
    let q_is_ascii = q.is_ascii();
    let qb = q.as_bytes();
    for alias in aliases.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        let a_trimmed = alias.trim();
        if a_trimmed.is_empty() {
            continue;
        }
        if q_is_ascii && a_trimmed.is_ascii() {
            let ab = a_trimmed.as_bytes();
            if ab.len() == qb.len() && ab.eq_ignore_ascii_case(qb) {
                return Some(MatchResult {
                    score: 980,
                    matched_indices: Vec::new(),
                });
            }
            if ab.len() > qb.len() && ab[..qb.len()].eq_ignore_ascii_case(qb) {
                return Some(MatchResult {
                    score: 860 - ((ab.len() as i32 - qb.len() as i32) * 4).min(120),
                    matched_indices: Vec::new(),
                });
            }
        } else {
            let a = a_trimmed.to_lowercase();
            if a == q {
                return Some(MatchResult {
                    score: 980,
                    matched_indices: Vec::new(),
                });
            }
            if a.starts_with(q) {
                return Some(MatchResult {
                    score: 860 - ((a.len() as i32 - q.len() as i32) * 4).min(120),
                    matched_indices: Vec::new(),
                });
            }
        }
    }
    None
}

trait MatchUnit: Copy + PartialEq {
    fn to_lower(self) -> Self;
    fn is_alnum(self) -> bool;
    fn is_upper(self) -> bool;
}

impl MatchUnit for u8 {
    #[inline]
    fn to_lower(self) -> Self { self.to_ascii_lowercase() }
    #[inline]
    fn is_alnum(self) -> bool { self.is_ascii_alphanumeric() }
    #[inline]
    fn is_upper(self) -> bool { self.is_ascii_uppercase() }
}

impl MatchUnit for char {
    #[inline]
    fn to_lower(self) -> Self { self.to_lowercase().next().unwrap_or(self) }
    #[inline]
    fn is_alnum(self) -> bool { self.is_alphanumeric() }
    #[inline]
    fn is_upper(self) -> bool { self.is_uppercase() }
}

fn find_ci<U: MatchUnit>(haystack: &[U], lower_needle: &[U]) -> Option<usize> {
    if lower_needle.is_empty() {
        return Some(0);
    }
    if lower_needle.len() > haystack.len() {
        return None;
    }
    let first = lower_needle[0];
    let rest = &lower_needle[1..];
    for i in 0..=(haystack.len() - lower_needle.len()) {
        if haystack[i].to_lower() == first
            && haystack[i + 1..i + lower_needle.len()]
                .iter()
                .zip(rest.iter())
                .all(|(&h, &n)| h.to_lower() == n)
        {
            return Some(i);
        }
    }
    None
}

fn smart_match_slice<U: MatchUnit>(
    name_units: &[U],
    q_units: &[U],
    q: &str,
    meta: (&str, &str, &str),
    map_initials: impl FnOnce(usize) -> Vec<usize>,
    map_full: impl FnOnce() -> Vec<usize>,
) -> Option<MatchResult> {
    let (pinyin_full, pinyin_initials, aliases) = meta;
    let nlen = name_units.len();
    let qlen = q_units.len();

    // 1. Exact match on name
    if nlen == qlen && name_units.iter().zip(q_units).all(|(&a, &b)| a.to_lower() == b) {
        return Some(MatchResult { score: 1200, matched_indices: (0..nlen).collect() });
    }

    // 2. Prefix match on name
    if nlen > qlen && name_units[..qlen].iter().zip(q_units).all(|(&a, &b)| a.to_lower() == b) {
        return Some(MatchResult {
            score: 1050 - ((nlen as i32 - qlen as i32) * 3).min(180),
            matched_indices: (0..qlen).collect(),
        });
    }

    // 3. Pinyin initials
    if !pinyin_initials.is_empty() {
        if pinyin_initials == q {
            return Some(MatchResult { score: 1020, matched_indices: map_initials(qlen) });
        }
        if pinyin_initials.starts_with(q) {
            return Some(MatchResult {
                score: 940 - ((pinyin_initials.len() as i32 - q.len() as i32) * 4).min(120),
                matched_indices: map_initials(qlen),
            });
        }
    }

    // 4. Full Pinyin
    if !pinyin_full.is_empty() {
        if pinyin_full == q {
            return Some(MatchResult { score: 1000, matched_indices: (0..nlen).collect() });
        }
        if pinyin_full.starts_with(q) {
            return Some(MatchResult {
                score: 910 - ((pinyin_full.len() as i32 - q.len() as i32) * 2).min(140),
                matched_indices: map_full(),
            });
        }
    }

    // 5. Word-boundary initials (streaming, zero intermediate allocations)
    let mut matched_indices = Vec::with_capacity(qlen);
    let mut total_initials = 0usize;
    let mut prefix_ok = true;
    let mut in_word = false;
    for (idx, &u) in name_units.iter().enumerate() {
        let is_alnum = u.is_alnum();
        if (is_alnum && !in_word) || (in_word && u.is_upper()) {
            if total_initials < qlen {
                if u.to_lower() == q_units[total_initials] {
                    matched_indices.push(idx);
                } else {
                    prefix_ok = false;
                    break;
                }
            }
            total_initials += 1;
        }
        in_word = is_alnum;
    }
    if prefix_ok && total_initials >= qlen {
        return Some(MatchResult {
            score: 880 - ((total_initials as i32 - qlen as i32) * 5).min(100),
            matched_indices,
        });
    }

    // 6. Alias exact / prefix match
    if let Some(res) = match_aliases(aliases, q) {
        return Some(res);
    }

    // 7. Substring match on name (word-start preferred)
    if let Some(pos) = find_ci(name_units, q_units) {
        let base = if pos == 0 || !name_units[pos - 1].is_alnum() { 800 } else { 640 };
        return Some(MatchResult {
            score: base - (pos as i32 * 4).min(160) - (nlen as i32 * 2).min(80),
            matched_indices: (pos..pos + qlen).collect(),
        });
    }

    // 8. Substring inside full Pinyin or Pinyin initials
    if !pinyin_initials.is_empty() && pinyin_initials.contains(q) {
        return Some(MatchResult { score: 680, matched_indices: Vec::new() });
    }
    if !pinyin_full.is_empty() && pinyin_full.contains(q) {
        return Some(MatchResult { score: 620, matched_indices: Vec::new() });
    }

    // 9. Ordered subsequence fuzzy match on name
    let mut score = 420i32;
    let mut indices = Vec::with_capacity(qlen);
    let mut search_from = 0usize;
    let mut last_idx: Option<usize> = None;
    for &qc in q_units {
        let idx = name_units
            .iter()
            .enumerate()
            .skip(search_from)
            .find_map(|(i, &nc)| (nc.to_lower() == qc).then_some(i))?;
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

    Some(MatchResult { score: score.max(50), matched_indices: indices })
}

fn map_ascii_alnum_indices(name_bytes: &[u8], count: usize) -> Vec<usize> {
    name_bytes
        .iter()
        .enumerate()
        .filter_map(|(idx, &b)| b.is_ascii_alphanumeric().then_some(idx))
        .take(count)
        .collect()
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
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Some(MatchResult { score: 0, matched_indices: Vec::new() });
    }
    let q = if trimmed.is_ascii() {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_lowercase()
    };

    if name.is_ascii() && q.is_ascii() {
        let nb = name.as_bytes();
        let qb = q.as_bytes();
        return smart_match_slice(
            nb,
            qb,
            &q,
            (pinyin_full, pinyin_initials, aliases),
            |count| map_ascii_alnum_indices(nb, count),
            || map_ascii_alnum_indices(nb, qb.len()),
        );
    }

    let name_chars: Vec<char> = name.chars().collect();
    let q_chars: Vec<char> = q.chars().collect();
    smart_match_slice(
        &name_chars,
        &q_chars,
        &q,
        (pinyin_full, pinyin_initials, aliases),
        |count| map_pinyin_initial_indices(&name_chars, count),
        || map_pinyin_full_indices(&name_chars, &q),
    )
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
    if !body.contains("{{") {
        return body.to_string();
    }
    let mut out = body.to_string();
    if out.contains("{{date}}") || out.contains("{{time}}") || out.contains("{{datetime}}") {
        let now = Local::now();
        if out.contains("{{date}}") {
            out = out.replace("{{date}}", &now.format("%Y-%m-%d").to_string());
        }
        if out.contains("{{time}}") {
            out = out.replace("{{time}}", &now.format("%H:%M:%S").to_string());
        }
        if out.contains("{{datetime}}") {
            out = out.replace("{{datetime}}", &now.format("%Y-%m-%d %H:%M:%S").to_string());
        }
    }
    if out.contains("{{uuid}}") {
        out = out.replace("{{uuid}}", &Uuid::new_v4().to_string());
    }
    if out.contains("{{clipboard}}") {
        out = out.replace("{{clipboard}}", clipboard_text.unwrap_or(""));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
        let (py_full, py_init) = compute_pinyin(candidate);
        smart_match(query, candidate, &py_full, &py_init, "").map(|m| m.score)
    }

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
        assert!(presets.iter().any(|p| p.keyword == "ping" && p.mode == "text"));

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
    fn previews_files_safely() {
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
