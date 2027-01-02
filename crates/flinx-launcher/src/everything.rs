use crate::FileEntry;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Locate Everything CLI (`es.exe`) either from user-configured path or common Windows locations.
pub fn resolve_everything_cli(custom_path: &str) -> Option<PathBuf> {
    let trimmed = custom_path.trim();
    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            return Some(p);
        }
    }

    static DEFAULT_CLI: OnceLock<Option<PathBuf>> = OnceLock::new();
    DEFAULT_CLI
        .get_or_init(|| {
            #[cfg(windows)]
            {
                if let Ok(path_var) = std::env::var("PATH") {
                    for dir in std::env::split_paths(&path_var) {
                        let candidate = dir.join("es.exe");
                        if candidate.is_file() {
                            return Some(candidate);
                        }
                    }
                }
                for candidate in [
                    r"C:\Program Files\Everything\es.exe",
                    r"C:\Program Files (x86)\Everything\es.exe",
                    r"C:\Program Files\Everything 1.5a\es.exe",
                ] {
                    let p = PathBuf::from(candidate);
                    if p.is_file() {
                        return Some(p);
                    }
                }
                if let Ok(local) = std::env::var("LOCALAPPDATA") {
                    let p = PathBuf::from(local)
                        .join("Programs")
                        .join("Everything")
                        .join("es.exe");
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
            None
        })
        .clone()
}

fn split_path_name_and_parent(line: &str) -> (String, String) {
    let trimmed = line.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        return (line.to_string(), String::new());
    }
    match trimmed.rfind(['\\', '/']) {
        Some(idx) => {
            let name = trimmed[idx + 1..].to_string();
            let parent = trimmed[..idx].to_string();
            (name, parent)
        }
        None => (trimmed.to_string(), String::new()),
    }
}

pub fn parse_everything_lines(stdout: &str, limit: usize) -> Vec<FileEntry> {
    let mut out = Vec::new();
    for raw in stdout.lines() {
        if out.len() >= limit {
            break;
        }
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (name, parent) = split_path_name_and_parent(line);
        let is_dir = Path::new(line).is_dir();
        out.push(FileEntry {
            name,
            path: line.to_string(),
            parent,
            is_dir,
            pinyin_full: String::new(),
            pinyin_initials: String::new(),
            score: 1100 - (out.len() as i32),
            matched_indices: Vec::new(),
        });
    }
    out
}

/// Query Windows Everything via `es.exe`. Returns `None` if unavailable or Everything IPC is down,
/// so the caller seamlessly falls back to Flinx's built-in FileIndex.
pub fn search_with_everything(
    custom_path: &str,
    query: &str,
    limit: usize,
) -> Option<Vec<FileEntry>> {
    let q = query.trim();
    if q.is_empty() || limit == 0 {
        return None;
    }
    let cli = resolve_everything_cli(custom_path)?;
    let mut cmd = Command::new(cli);
    cmd.args(["-n", &limit.to_string(), q]);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Some(parse_everything_lines(&stdout, limit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_everything_output_lines() {
        let sample = "D:\\JavaProject\\flinx\\Cargo.toml\r\nD:\\JavaProject\\flinx\\README.md\r\n";
        let entries = parse_everything_lines(sample, 10);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "Cargo.toml");
        assert_eq!(entries[0].parent, r"D:\JavaProject\flinx");
        assert_eq!(entries[1].name, "README.md");
    }
}
