use crate::{compute_pinyin, smart_match, LauncherError};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "macos"))]
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdeProject {
    pub name: String,
    pub path: String,
    pub parent: String,
    /// "vscode" | "cursor" | "jetbrains"
    pub ide: String,
    pub ide_label: String,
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
pub struct BookmarkEntry {
    pub title: String,
    pub url: String,
    pub browser: String,
    pub folder: String,
    #[serde(default)]
    pub pinyin_full: String,
    #[serde(default)]
    pub pinyin_initials: String,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub matched_indices: Vec<usize>,
}

/// Scan VS Code, Cursor, and JetBrains IDEs' recent projects read-only from local user config.
fn application_data(variable: &str) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os(variable).map(PathBuf::from)
    }
}

pub fn scan_ide_recent_projects() -> Vec<IdeProject> {
    let mut results = Vec::new();
    let mut seen = HashSet::<String>::new();

    if let Some(base) = application_data("APPDATA") {
        // 1. VS Code & Cursor state.vscdb
        for (folder, ide, label) in [
            ("Code", "vscode", "VS Code"),
            ("Cursor", "cursor", "Cursor"),
        ] {
            let db_path = base.join(folder).join("User").join("globalStorage").join("state.vscdb");
            if db_path.is_file() {
                collect_vscdb_recent(&db_path, ide, label, &mut seen, &mut results);
            }
        }

        // 2. JetBrains IDEs (%APPDATA%\JetBrains\*\options\recentProjects.xml)
        let jb_root = base.join("JetBrains");
        if jb_root.is_dir() {
            collect_jetbrains_recent(&jb_root, &mut seen, &mut results);
        }
    }

    results.truncate(120);
    results
}

fn collect_vscdb_recent(
    db_path: &Path,
    ide: &str,
    ide_label: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<IdeProject>,
) {
    let Ok(conn) = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return;
    };

    let raw: Result<String, _> = conn.query_row(
        "SELECT value FROM ItemTable WHERE key = 'history.recentlyOpenedPathsList'",
        [],
        |r| r.get(0),
    );
    let Ok(json_str) = raw else {
        return;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&json_str) else {
        return;
    };
    let Some(entries) = val.get("entries").and_then(|e| e.as_array()) else {
        return;
    };

    for entry in entries {
        let uri = entry
            .get("folderUri")
            .and_then(|v| v.as_str())
            .or_else(|| {
                entry
                    .get("workspace")
                    .and_then(|w| w.get("configPath"))
                    .and_then(|v| v.as_str())
            });
        let Some(uri_str) = uri else { continue };
        let Some(local_path) = parse_file_uri_to_path(uri_str) else {
            continue;
        };
        if !Path::new(&local_path).exists() {
            continue;
        }
        let dedup_key = format!("{ide}:{}", local_path.to_lowercase());
        if !seen.insert(dedup_key) {
            continue;
        }
        push_ide_project(local_path, ide, ide_label, out);
    }
}

fn collect_jetbrains_recent(
    jb_root: &Path,
    seen: &mut HashSet<String>,
    out: &mut Vec<IdeProject>,
) {
    let user_home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default()
        .replace('\\', "/");

    let Ok(rd) = std::fs::read_dir(jb_root) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    // Newer versions sort higher alphabetically (e.g. IntelliJIdea2025.1 > 2024.3)
    dirs.sort();
    dirs.reverse();

    for prod_dir in dirs {
        let xml_path = prod_dir.join("options").join("recentProjects.xml");
        if !xml_path.is_file() {
            continue;
        }
        let Ok(xml) = std::fs::read_to_string(&xml_path) else {
            continue;
        };
        let prod_name = prod_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("JetBrains");
        let ide_label = simplify_jetbrains_label(prod_name);

        for raw_key in extract_xml_attr_values(&xml, "key=\"") {
            let expanded = raw_key.replace("$USER_HOME$", &user_home);
            #[cfg(windows)]
            let expanded = expanded.replace('/', "\\");
            let p = Path::new(&expanded);
            if !p.is_dir() {
                continue;
            }
            let dedup_key = format!("jb:{}", expanded.to_lowercase());
            if !seen.insert(dedup_key) {
                continue;
            }
            push_ide_project(expanded, "jetbrains", &ide_label, out);
        }
    }
}

fn simplify_jetbrains_label(folder_name: &str) -> String {
    let lower = folder_name.to_lowercase();
    if lower.starts_with("intellijidea") {
        "IntelliJ IDEA".to_string()
    } else if lower.starts_with("webstorm") {
        "WebStorm".to_string()
    } else if lower.starts_with("pycharm") {
        "PyCharm".to_string()
    } else if lower.starts_with("goland") {
        "GoLand".to_string()
    } else if lower.starts_with("rustrover") {
        "RustRover".to_string()
    } else if lower.starts_with("clion") {
        "CLion".to_string()
    } else if lower.starts_with("datagrip") {
        "DataGrip".to_string()
    } else if lower.starts_with("rider") {
        "Rider".to_string()
    } else {
        folder_name.to_string()
    }
}

fn extract_xml_attr_values(xml: &str, marker: &str) -> Vec<String> {
    let mut vals = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find(marker) {
        rest = &rest[pos + marker.len()..];
        if let Some(end) = rest.find('"') {
            let v = &rest[..end];
            if v.contains('/') || v.contains('\\') || v.starts_with("$USER_HOME$") {
                vals.push(v.to_string());
            }
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    vals
}

fn push_ide_project(path: String, ide: &str, ide_label: &str, out: &mut Vec<IdeProject>) {
    let p = Path::new(&path);
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.clone());
    let parent = p
        .parent()
        .map(|d| d.to_string_lossy().to_string())
        .unwrap_or_default();
    let (pinyin_full, pinyin_initials) = compute_pinyin(&name);
    out.push(IdeProject {
        name,
        path,
        parent,
        ide: ide.to_string(),
        ide_label: ide_label.to_string(),
        pinyin_full,
        pinyin_initials,
        score: 0,
        matched_indices: Vec::new(),
    });
}

pub fn parse_file_uri_to_path(uri: &str) -> Option<String> {
    let stripped = uri.strip_prefix("file:///")?;
    let decoded = percent_decode_utf8(stripped)?;
    #[cfg(windows)]
    {
        let normalized = decoded.replace('/', "\\");
        // Capitalize drive letter (e.g., d:\foo -> D:\foo)
        let mut chars = normalized.chars();
        if let (Some(d), Some(':')) = (chars.next(), chars.next()) {
            return Some(format!("{}:{}", d.to_ascii_uppercase(), chars.as_str()));
        }
        Some(normalized)
    }
    #[cfg(not(windows))]
    {
        Some(format!("/{decoded}"))
    }
}

fn percent_decode_utf8(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            let val = u8::from_str_radix(hex, 16).ok()?;
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn open_ide_project(
    path: &str,
    ide: &str,
    ide_label: Option<&str>,
) -> Result<(), LauncherError> {
    match ide {
        "vscode" => crate::open_project_with(path, "vscode"),
        "cursor" => crate::open_project_with(path, "cursor"),
        "jetbrains" => {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x08000000;

                // Prioritize the exact JetBrains IDE matching the project's source product
                let label_lower = ide_label.unwrap_or("").to_lowercase();
                let mut candidates: Vec<&str> = Vec::new();
                if label_lower.contains("webstorm") {
                    candidates.extend(["webstorm64.exe", "webstorm"]);
                } else if label_lower.contains("pycharm") {
                    candidates.extend(["pycharm64.exe", "pycharm"]);
                } else if label_lower.contains("goland") {
                    candidates.extend(["goland64.exe", "goland"]);
                } else if label_lower.contains("rustrover") {
                    candidates.extend(["rustrover64.exe", "rustrover"]);
                } else if label_lower.contains("clion") {
                    candidates.extend(["clion64.exe", "clion"]);
                } else if label_lower.contains("rider") {
                    candidates.extend(["rider64.exe", "rider"]);
                } else if label_lower.contains("datagrip") {
                    candidates.extend(["datagrip64.exe", "datagrip"]);
                }
                for fallback in [
                    "idea64.exe",
                    "idea",
                    "webstorm64.exe",
                    "webstorm",
                    "pycharm64.exe",
                    "pycharm",
                    "goland64.exe",
                    "goland",
                    "rustrover64.exe",
                    "rustrover",
                ] {
                    if !candidates.contains(&fallback) {
                        candidates.push(fallback);
                    }
                }

                for bin in candidates {
                    let found = Command::new("where")
                        .arg(bin)
                        .creation_flags(CREATE_NO_WINDOW)
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false);
                    if found {
                        Command::new("cmd")
                            .args(["/C", bin, path])
                            .creation_flags(CREATE_NO_WINDOW)
                            .spawn()?;
                        return Ok(());
                    }
                }
                crate::launch_path(path)
            }
            #[cfg(target_os = "macos")]
            {
                crate::mac_open(&["-a", ide_label.unwrap_or("IntelliJ IDEA")], path)
            }
            #[cfg(not(any(windows, target_os = "macos")))]
            {
                let _ = ide_label;
                crate::launch_path(path)
            }
        }
        _ => crate::open_project_with(path, "vscode"),
    }
}

// ---- Chrome / Edge / Brave Browser Bookmarks Scanner ----

pub fn scan_browser_bookmarks() -> Vec<BookmarkEntry> {
    let mut out = Vec::new();
    let mut seen_urls = HashSet::<String>::new();

    if let Some(base) = application_data("LOCALAPPDATA") {
        #[cfg(target_os = "macos")]
        let candidates = [
            ("Chrome", base.join("Google/Chrome/Default/Bookmarks")),
            ("Edge", base.join("Microsoft Edge/Default/Bookmarks")),
            ("Brave", base.join("BraveSoftware/Brave-Browser/Default/Bookmarks")),
        ];
        #[cfg(not(target_os = "macos"))]
        let candidates = [
            ("Chrome", base.join(r"Google\Chrome\User Data\Default\Bookmarks")),
            ("Edge", base.join(r"Microsoft\Edge\User Data\Default\Bookmarks")),
            ("Brave", base.join(r"BraveSoftware\Brave-Browser\User Data\Default\Bookmarks")),
        ];

        for (browser, path) in candidates {
            if !path.is_file() {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            if let Some(roots) = val.get("roots").and_then(|r| r.as_object()) {
                for (root_name, node) in roots {
                    walk_bookmark_node(node, browser, root_name, &mut seen_urls, &mut out);
                }
            }
        }
    }

    out.truncate(1500);
    out
}

fn walk_bookmark_node(
    node: &serde_json::Value,
    browser: &str,
    folder: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<BookmarkEntry>,
) {
    let kind = node.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if kind == "url" {
        let title = node
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let url = node
            .get("url")
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty()
            || url.is_empty()
            || !(url.starts_with("http://") || url.starts_with("https://"))
        {
            return;
        }
        if !seen.insert(url.clone()) {
            return;
        }
        let (pinyin_full, pinyin_initials) = compute_pinyin(&title);
        out.push(BookmarkEntry {
            title,
            url,
            browser: browser.to_string(),
            folder: folder.to_string(),
            pinyin_full,
            pinyin_initials,
            score: 0,
            matched_indices: Vec::new(),
        });
    } else if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
        let next_folder = node
            .get("name")
            .and_then(|n| n.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(folder);
        for child in children {
            walk_bookmark_node(child, browser, next_folder, seen, out);
        }
    }
}

pub fn search_bookmarks(bookmarks: &[BookmarkEntry], query: &str, limit: usize) -> Vec<BookmarkEntry> {
    let q = query.trim();
    if q.is_empty() {
        return bookmarks.iter().take(limit).cloned().collect();
    }
    let lower = q.to_lowercase();
    let mut scored: Vec<BookmarkEntry> = bookmarks
        .iter()
        .filter_map(|b| {
            let m = smart_match(q, &b.title, &b.pinyin_full, &b.pinyin_initials, &b.folder)
                .or_else(|| {
                    if b.url.to_lowercase().contains(&lower) {
                        Some(crate::MatchResult {
                            score: 360,
                            matched_indices: Vec::new(),
                        })
                    } else {
                        None
                    }
                })?;
            let mut item = b.clone();
            item.score = m.score;
            item.matched_indices = m.matched_indices;
            Some(item)
        })
        .collect();
    scored.sort_by_key(|b| std::cmp::Reverse(b.score));
    scored.truncate(limit);
    scored
}

pub fn search_ide_projects(projects: &[IdeProject], query: &str, limit: usize) -> Vec<IdeProject> {
    let q = query.trim();
    if q.is_empty() {
        return projects.iter().take(limit).cloned().collect();
    }
    let mut scored: Vec<IdeProject> = projects
        .iter()
        .filter_map(|p| {
            let m = smart_match(q, &p.name, &p.pinyin_full, &p.pinyin_initials, &p.ide_label)?;
            let mut item = p.clone();
            item.score = m.score;
            item.matched_indices = m.matched_indices;
            Some(item)
        })
        .collect();
    scored.sort_by_key(|b| std::cmp::Reverse(b.score));
    scored.truncate(limit);
    scored
}
