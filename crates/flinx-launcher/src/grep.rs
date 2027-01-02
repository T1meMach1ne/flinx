use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrepMatch {
    pub path: String,
    pub file_name: String,
    pub rel_path: String,
    pub line_number: usize,
    pub line_text: String,
    pub match_start: usize,
    pub match_end: usize,
}

const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_VISITED_FILES: usize = 4000;

fn is_ignored_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | ".next"
            | ".nuxt"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".idea"
            | ".vscode"
            | ".pnpm-store"
            | "vendor"
            | "coverage"
    )
}

fn is_likely_text_ext(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| {
                matches!(
                    n.to_ascii_lowercase().as_str(),
                    "dockerfile" | "makefile" | "readme" | "license" | ".gitignore" | ".env"
                )
            })
            .unwrap_or(false);
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "rs" | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "json"
            | "jsonc"
            | "toml"
            | "yml"
            | "yaml"
            | "md"
            | "markdown"
            | "py"
            | "java"
            | "kt"
            | "go"
            | "c"
            | "h"
            | "cpp"
            | "cc"
            | "hpp"
            | "cs"
            | "css"
            | "scss"
            | "less"
            | "html"
            | "htm"
            | "xml"
            | "svg"
            | "sql"
            | "sh"
            | "bash"
            | "zsh"
            | "ps1"
            | "bat"
            | "cmd"
            | "ini"
            | "conf"
            | "cfg"
            | "env"
            | "properties"
            | "txt"
            | "log"
            | "csv"
            | "vue"
            | "svelte"
    )
}

fn try_ripgrep(roots: &[PathBuf], pattern: &str, limit: usize) -> Option<Vec<GrepMatch>> {
    let mut cmd = Command::new("rg");
    cmd.args([
        "--json",
        "--ignore-case",
        "--fixed-strings",
        "--max-count",
        "5",
        "--max-filesize",
        "512K",
        "--",
        pattern,
    ]);
    for r in roots {
        if r.exists() {
            cmd.arg(r);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let output = cmd.output().ok()?;
    // rg exits 0 (matches) or 1 (no matches); exit >= 2 means error
    if output.status.code().unwrap_or(2) >= 2 {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut results = Vec::new();
    for line in stdout.lines() {
        if results.len() >= limit {
            break;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if val.get("type").and_then(|t| t.as_str()) != Some("match") {
            continue;
        }
        let Some(data) = val.get("data") else { continue };
        let Some(path_str) = data
            .get("path")
            .and_then(|p| p.get("text"))
            .and_then(|t| t.as_str())
        else {
            continue;
        };
        let line_number = data
            .get("line_number")
            .and_then(|n| n.as_u64())
            .unwrap_or(1) as usize;
        let line_text = data
            .get("lines")
            .and_then(|l| l.get("text"))
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .trim_end_matches(&['\r', '\n'][..])
            .to_string();
        let (match_start, match_end) = data
            .get("submatches")
            .and_then(|s| s.get(0))
            .map(|m| {
                (
                    m.get("start").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                    m.get("end").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                )
            })
            .unwrap_or((0, 0));

        let p = Path::new(path_str);
        let file_name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path_str.to_string());
        let rel_path = make_rel_path(roots, p);
        results.push(GrepMatch {
            path: path_str.to_string(),
            file_name,
            rel_path,
            line_number,
            line_text: truncate_line(&line_text, 200),
            match_start,
            match_end,
        });
    }
    Some(results)
}

fn make_rel_path(roots: &[PathBuf], file_path: &Path) -> String {
    for r in roots {
        if let Ok(rel) = file_path.strip_prefix(r) {
            return rel.to_string_lossy().to_string();
        }
    }
    file_path.to_string_lossy().to_string()
}

fn truncate_line(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

fn find_ascii_case_insensitive(haystack: &[u8], lower_needle: &[u8]) -> Option<usize> {
    if lower_needle.is_empty() {
        return Some(0);
    }
    if lower_needle.len() > haystack.len() {
        return None;
    }
    let first = lower_needle[0];
    let rest = &lower_needle[1..];
    let end = haystack.len() - lower_needle.len();
    for i in 0..=end {
        if haystack[i].to_ascii_lowercase() == first
            && haystack[i + 1..i + lower_needle.len()]
                .iter()
                .zip(rest.iter())
                .all(|(&h, &n)| h.to_ascii_lowercase() == n)
        {
            return Some(i);
        }
    }
    None
}

fn fallback_rust_grep(roots: &[PathBuf], pattern: &str, limit: usize) -> Vec<GrepMatch> {
    let needle = pattern.to_lowercase();
    let needle_is_ascii = needle.is_ascii();
    let needle_bytes = needle.as_bytes();
    let mut results = Vec::new();
    let mut stack: Vec<PathBuf> = roots.iter().filter(|r| r.exists()).cloned().collect();
    let mut visited_files = 0usize;
    let mut line_buf = String::with_capacity(256);

    while let Some(dir) = stack.pop() {
        if results.len() >= limit || visited_files >= MAX_VISITED_FILES {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            if results.len() >= limit || visited_files >= MAX_VISITED_FILES {
                break;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if !is_ignored_dir(name) {
                        stack.push(path);
                    }
                }
                continue;
            }
            if !ft.is_file() || !is_likely_text_ext(&path) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
                continue;
            }
            visited_files += 1;
            let Ok(file) = File::open(&path) else { continue };
            let mut reader = BufReader::new(file);
            let mut per_file_hits = 0usize;
            let mut line_number = 0usize;
            let mut file_meta: Option<(String, String, String)> = None;

            loop {
                if results.len() >= limit || per_file_hits >= 5 {
                    break;
                }
                line_buf.clear();
                match reader.read_line(&mut line_buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                line_number += 1;
                let line = line_buf.trim_end_matches(['\r', '\n']);
                let found_pos = if needle_is_ascii {
                    find_ascii_case_insensitive(line.as_bytes(), needle_bytes)
                } else {
                    line.to_lowercase().find(&needle)
                };
                if let Some(pos) = found_pos {
                    per_file_hits += 1;
                    let (path_str, file_name, rel_path) = file_meta.get_or_insert_with(|| {
                        let path_str = path.to_string_lossy().to_string();
                        let file_name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let rel_path = make_rel_path(roots, &path);
                        (path_str, file_name, rel_path)
                    });
                    results.push(GrepMatch {
                        path: path_str.clone(),
                        file_name: file_name.clone(),
                        rel_path: rel_path.clone(),
                        line_number,
                        line_text: truncate_line(line, 200),
                        match_start: pos,
                        match_end: pos + needle.len(),
                    });
                }
            }
        }
    }
    results
}

/// Search file contents across one or more root directories.
/// Uses `rg` (ripgrep) when available, automatically falling back to pure-Rust UTF-8 search.
pub fn grep_in_roots(roots: &[PathBuf], pattern: &str, limit: usize) -> Vec<GrepMatch> {
    let q = pattern.trim();
    if q.len() < 2 || roots.is_empty() || limit == 0 {
        return Vec::new();
    }
    if let Some(rg_hits) = try_ripgrep(roots, q, limit) {
        return rg_hits;
    }
    fallback_rust_grep(roots, q, limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_grep_finds_matches_and_skips_ignored_dirs() {
        let base = std::env::temp_dir().join(format!("flinx-grep-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(base.join("src")).unwrap();
        std::fs::create_dir_all(base.join(".git")).unwrap();
        std::fs::write(
            base.join("src/app.rs"),
            "fn main() {\n    let flinx_magic_token = 42;\n}\n",
        )
        .unwrap();
        std::fs::write(base.join(".git/HEAD"), "flinx_magic_token").unwrap();

        let hits = fallback_rust_grep(std::slice::from_ref(&base), "FLINX_MAGIC_TOKEN", 20);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].file_name, "app.rs");
        assert_eq!(hits[0].line_number, 2);
        assert!(hits[0].line_text.contains("flinx_magic_token"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
