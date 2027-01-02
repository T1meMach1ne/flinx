use base64::Engine;
use std::io::Cursor;
use std::path::Path;
use crate::{FilePreview, LauncherError};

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
        dirs.sort_by_cached_key(|s| s.to_lowercase());
        files.sort_by_cached_key(|s| s.to_lowercase());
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
