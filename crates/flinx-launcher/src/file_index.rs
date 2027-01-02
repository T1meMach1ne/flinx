use crate::{compute_pinyin, map_pinyin_initial_indices, smart_match, FileEntry};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};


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
    pub(crate) entries: RwLock<Vec<IndexedFile>>,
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

            let had_snapshot = !idx.is_empty();
            let mut published = 0usize;
            let mut publish_delta = |items: &[IndexedFile]| {
                if items.len() <= published {
                    return;
                }
                if let Ok(mut guard) = idx.entries.write() {
                    guard.extend_from_slice(&items[published..]);
                    idx.count.store(guard.len(), Ordering::Relaxed);
                    published = items.len();
                }
            };

            for (root, depth) in priority_roots {
                walk_files_iterative(&root, depth, 50_000, &mut seen, &mut collected, |cur| {
                    if !had_snapshot {
                        publish_delta(cur);
                    }
                });
                if !had_snapshot {
                    publish_delta(&collected);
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
                        publish_delta(cur);
                    }
                });
                if !had_snapshot {
                    publish_delta(&collected);
                }
            }

            // Final atomic swap & save snapshot for next 0.1s cold start
            if had_snapshot {
                if let Ok(mut guard) = idx.entries.write() {
                    *guard = collected;
                    idx.count.store(guard.len(), Ordering::Relaxed);
                }
            } else {
                publish_delta(&collected);
            }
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
        let tok_char_lens: Vec<usize> = tokens.iter().map(|t| t.chars().count()).collect();

        let Ok(guard) = self.entries.read() else {
            return Vec::new();
        };

        let mut scored: Vec<(i32, &IndexedFile)> = Vec::with_capacity(64);

        for item in guard.iter() {
            if directories.is_some_and(|dir| dir != item.is_dir) {
                continue;
            }
            if !extensions.is_empty()
                && (item.is_dir
                    || !item.lower_name.rsplit_once('.').is_some_and(|(name, ext)| {
                        !name.is_empty() && extensions.contains(&ext)
                    }))
            {
                continue;
            }
            // Fast path pre-filter: every token must match name, path, or pinyin initials
            let mut all_match = true;
            let mut score = 0i32;

            if tokens.is_empty() {
                score = 500;
            } else if tokens.len() == 1 {
                let tok = tokens[0];
                let tok_chars = tok_char_lens[0];
                if item.lower_name == tok {
                    score = 1150;
                } else if !item.is_dir && item.lower_name.rsplit_once('.').is_some_and(|(stem, _)| stem == tok) {
                    score = 1080;
                } else if item.lower_name.starts_with(tok) {
                    score = 1000 - ((item.name.chars().count() as i32 - tok_chars as i32) * 2).min(150);
                } else if !item.pinyin_initials.is_empty() && item.pinyin_initials.starts_with(tok) {
                    score = 920;
                } else if let Some(byte_pos) = item.lower_name.find(tok) {
                    let char_pos = item.lower_name[..byte_pos].chars().count();
                    score = 780 - (char_pos as i32 * 3).min(140) - (item.name.len() as i32).min(80);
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

            scored.push((score, item));
        }

        let rank = |a: &(i32, &IndexedFile), b: &(i32, &IndexedFile)| {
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
            .map(|(score, f)| {
                let matched_indices = compute_file_matched_indices(f, &tokens, &tok_char_lens);
                FileEntry {
                    name: f.name.clone(),
                    path: f.path.clone(),
                    parent: f.parent.clone(),
                    is_dir: f.is_dir,
                    pinyin_full: String::new(),
                    pinyin_initials: f.pinyin_initials.clone(),
                    score,
                    matched_indices,
                }
            })
            .collect()
    }
}

fn compute_file_matched_indices(
    item: &IndexedFile,
    tokens: &[&str],
    tok_char_lens: &[usize],
) -> Vec<usize> {
    if tokens.is_empty() {
        return Vec::new();
    }
    if tokens.len() == 1 {
        let tok = tokens[0];
        let tok_chars = tok_char_lens[0];
        if item.lower_name == tok {
            (0..item.name.chars().count()).collect()
        } else if (!item.is_dir
            && item
                .lower_name
                .rsplit_once('.')
                .is_some_and(|(stem, _)| stem == tok))
            || item.lower_name.starts_with(tok)
        {
            (0..tok_chars).collect()
        } else if !item.pinyin_initials.is_empty() && item.pinyin_initials.starts_with(tok) {
            let name_chars: Vec<char> = item.name.chars().collect();
            map_pinyin_initial_indices(&name_chars, tok_chars)
        } else if let Some(byte_pos) = item.lower_name.find(tok) {
            let char_pos = item.lower_name[..byte_pos].chars().count();
            (char_pos..char_pos + tok_chars).collect()
        } else {
            Vec::new()
        }
    } else {
        let mut matched_indices = Vec::new();
        for (&tok, &tok_chars) in tokens.iter().zip(tok_char_lens.iter()) {
            if let Some(pos) = item.lower_name.find(tok) {
                let start = item.lower_name[..pos].chars().count();
                matched_indices.extend(start..start + tok_chars);
            }
        }
        matched_indices.sort_unstable();
        matched_indices.dedup();
        matched_indices
    }
}

pub(crate) fn direct_path(q: &str, windows: bool, home: Option<&Path>) -> Option<String> {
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

pub(crate) fn browse_directory_path(raw: &str, limit: usize) -> Vec<FileEntry> {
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

    out.sort_by_cached_key(|a| {
        (
            std::cmp::Reverse(a.score),
            std::cmp::Reverse(a.is_dir),
            a.name.to_lowercase(),
        )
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

fn walk_files_iterative<F: FnMut(&[IndexedFile])>(
    root: &Path,
    max_depth: usize,
    max_total: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<IndexedFile>,
    mut on_batch: F,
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
