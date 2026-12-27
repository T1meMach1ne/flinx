mod crypto_sync;

use base64::Engine;
use chrono::Utc;
use crypto_sync::{decode_sync_payload, encode_sync_payload};
use flint_clipboard::{
    classify_text, detect_available_transforms, get_foreground_app_name, make_preview,
    read_system_clipboard, redact_with_custom_rules, sha256_hex, simulate_paste,
    start_text_expander, transform_text, write_image_file_to_clipboard, write_text_to_clipboard,
    CapturedClipboard, CustomRedactRule, ExpanderConfig, ExpanderEntry, RedactResult,
    TransformAction, TransformOption,
};
use flint_db::{
    ClipboardItem, DbStats, FlintDb, ScriptCommand, Snippet, SyncImportSummary, UpsertScriptInput,
    UpsertSnippetInput,
};
use flint_launcher::{
    compute_pinyin, current_unix_timestamp, default_web_search_engines, evaluate_inline_query,
    execute_system_command, expand_snippet_template, extract_file_icon_data_url,
    generate_password, generate_uuid_v4, get_foreground_hwnd_and_class, is_file_dialog_hwnd,
    jump_file_dialog_to_path, kill_process_by_pid, launch_as_admin, launch_path,
    list_listening_ports, list_open_explorer_folders, listary_match, local_ip_address,
    match_web_search_keyword, open_ide_project, open_path_in_terminal, open_project_with,
    parse_timer_query, perform_window_action, run_script_command, scan_browser_bookmarks,
    scan_git_projects, scan_ide_recent_projects, scan_installed_apps, script_expects_args,
    script_presets, search_bookmarks, search_ide_projects, search_open_windows,
    search_system_commands, show_windows_notification, substitute_script_args, AppEntry,
    BookmarkEntry, FileEntry, FileIndex, GitProject, IdeProject, ParsedTimerSpec, PortInfo,
    QuickUtilityResult, ScriptPreset, ScriptRunResult, SystemCommandEntry, WebSearchEngine,
    WebSearchMatch, WindowEntry,
};
use flint_media::{
    capabilities as media_capabilities, inspect_image, process_image, run_offline_ocr,
    ImageMetadata, MediaAction, MediaCapabilities, MediaProcessRequest, MediaProcessResult,
    OcrResult,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use sysinfo::{Pid, ProcessesToUpdate, System};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, State, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

fn default_ocr_shortcut() -> String {
    "Alt+O".to_string()
}

fn default_quick_switch_shortcut() -> String {
    "Ctrl+G".to_string()
}

fn default_paste_stack_shortcut() -> String {
    "Alt+Shift+V".to_string()
}

fn default_true() -> bool {
    true
}

fn default_expander_prefix() -> String {
    ";".to_string()
}

fn default_panel_opacity() -> u8 {
    95
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutConfig {
    pub launcher: String,
    pub clipboard: String,
    pub media: String,
    #[serde(default = "default_ocr_shortcut")]
    pub screenshot_ocr: String,
    #[serde(default = "default_quick_switch_shortcut")]
    pub quick_switch: String,
    #[serde(default = "default_paste_stack_shortcut")]
    pub paste_stack: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            launcher: "Alt+Space".to_string(),
            clipboard: "Alt+V".to_string(),
            media: "Alt+D".to_string(),
            screenshot_ocr: default_ocr_shortcut(),
            quick_switch: default_quick_switch_shortcut(),
            paste_stack: default_paste_stack_shortcut(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WebDavConfig {
    pub url: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub passphrase: String,
    #[serde(default)]
    pub auto_sync: bool,
    #[serde(default)]
    pub last_sync_at: Option<i64>,
    #[serde(default)]
    pub last_sync_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlintSettings {
    pub max_history: usize,
    pub ignored_apps: Vec<String>,
    pub workspace_roots: Vec<String>,
    pub custom_redact_rules: Vec<CustomRedactRule>,
    pub autostart: bool,
    pub portable_mode: bool,
    #[serde(default)]
    pub shortcuts: ShortcutConfig,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub privacy_mask: bool,
    #[serde(default = "default_web_search_engines")]
    pub web_search_engines: Vec<WebSearchEngine>,
    #[serde(default)]
    pub webdav: WebDavConfig,
    #[serde(default = "default_true")]
    pub text_expander_enabled: bool,
    #[serde(default = "default_expander_prefix")]
    pub text_expander_prefix: String,
    #[serde(default = "default_panel_opacity")]
    pub panel_opacity: u8,
}

fn default_theme() -> String {
    "dark".to_string()
}

impl Default for FlintSettings {
    fn default() -> Self {
        let mut default_roots = Vec::new();
        for candidate in [r"D:\JavaProject", r"C:\Projects", r"D:\Projects"] {
            if Path::new(candidate).is_dir() {
                default_roots.push(candidate.to_string());
            }
        }
        Self {
            max_history: 500,
            ignored_apps: vec![
                "1password.exe".to_string(),
                "bitwarden.exe".to_string(),
                "keepass.exe".to_string(),
                "keepassxc.exe".to_string(),
                "lastpass.exe".to_string(),
                "flint.exe".to_string(),
            ],
            workspace_roots: default_roots,
            custom_redact_rules: Vec::new(),
            autostart: false,
            portable_mode: false,
            shortcuts: ShortcutConfig::default(),
            theme: default_theme(),
            privacy_mask: false,
            web_search_engines: default_web_search_engines(),
            webdav: WebDavConfig::default(),
            text_expander_enabled: true,
            text_expander_prefix: default_expander_prefix(),
            panel_opacity: default_panel_opacity(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasteStackItem {
    pub id: i64,
    pub kind: String,
    pub preview: String,
    pub content: String,
}

#[derive(Debug, Default)]
struct PasteStackState {
    recording: bool,
    items: VecDeque<PasteStackItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasteStackSnapshot {
    pub recording: bool,
    pub items: Vec<PasteStackItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveTimerState {
    pub id: u64,
    pub label: String,
    pub ends_at_ms: i64,
}

struct AppState {
    db: Arc<Mutex<FlintDb>>,
    settings: Arc<Mutex<FlintSettings>>,
    ignore_hash: Arc<Mutex<Option<String>>>,
    images_dir: PathBuf,
    file_cache_path: PathBuf,
    portable_mode: bool,
    apps_cache: Mutex<Vec<AppEntry>>,
    projects_cache: Mutex<Vec<GitProject>>,
    ide_projects_cache: Mutex<Vec<IdeProject>>,
    bookmarks_cache: Mutex<Vec<BookmarkEntry>>,
    file_index: Arc<FileIndex>,
    icon_cache: Mutex<HashMap<String, Option<String>>>,
    shortcut_conflicts: Mutex<Vec<String>>,
    last_dialog_hwnd: Arc<Mutex<Option<isize>>>,
    paste_stack: Arc<Mutex<PasteStackState>>,
    active_timer: Arc<Mutex<Option<ActiveTimerState>>>,
    timer_seq: Arc<AtomicU64>,
    expander_config: Arc<RwLock<ExpanderConfig>>,
    auto_sync_seq: Arc<AtomicU64>,
}

#[derive(Debug, Clone, Serialize)]
struct AppStatus {
    version: String,
    db: DbStats,
    media: MediaCapabilities,
    portable_mode: bool,
    autostart_enabled: bool,
    indexed_apps: usize,
    indexed_projects: usize,
    indexed_ide_projects: usize,
    indexed_bookmarks: usize,
    indexed_files: usize,
    indexing_files: bool,
    index_duration_ms: u64,
    memory_mb: f64,
    shortcut_conflicts: Vec<String>,
    theme: String,
    privacy_mask: bool,
    panel_opacity: u8,
    text_expander_enabled: bool,
    shortcuts: ShortcutConfig,
    paste_stack_count: usize,
    paste_stack_recording: bool,
    active_timer: Option<ActiveTimerState>,
    active_file_dialog: bool,
    webdav_last_sync_status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct SaveSettingsResponse {
    settings: FlintSettings,
    shortcut_conflicts: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ScreenshotOcrResponse {
    image: ImageMetadata,
    ocr: OcrResult,
}

#[derive(Debug, Clone, Serialize)]
struct ScoredSnippet {
    #[serde(flatten)]
    snippet: Snippet,
    score: i32,
    matched_indices: Vec<usize>,
}

#[derive(Debug, Clone, Serialize)]
struct ScoredScript {
    #[serde(flatten)]
    script_cmd: ScriptCommand,
    score: i32,
    matched_indices: Vec<usize>,
    args: Option<String>,
    rendered_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct LauncherSearchResult {
    utilities: Vec<QuickUtilityResult>,
    ports: Vec<PortInfo>,
    snippets: Vec<ScoredSnippet>,
    scripts: Vec<ScoredScript>,
    apps: Vec<AppEntry>,
    projects: Vec<GitProject>,
    ide_projects: Vec<IdeProject>,
    bookmarks: Vec<BookmarkEntry>,
    windows: Vec<WindowEntry>,
    system_commands: Vec<SystemCommandEntry>,
    timer_spec: Option<ParsedTimerSpec>,
    files: Vec<FileEntry>,
    web_match: Option<WebSearchMatch>,
    indexed_files: usize,
    indexing_files: bool,
    active_file_dialog: bool,
}

#[derive(Debug, Clone, Serialize)]
struct WebDavPullResponse {
    summary: SyncImportSummary,
    encrypted: bool,
    remote_exported_at: i64,
}

fn load_settings_from_db(db: &FlintDb, portable_mode: bool, autostart: bool) -> FlintSettings {
    let mut cfg = FlintSettings::default();
    cfg.portable_mode = portable_mode;
    cfg.autostart = autostart;

    if let Ok(all) = db.get_all_settings() {
        if let Some(v) = all.get("max_history").and_then(|s| s.parse::<usize>().ok()) {
            cfg.max_history = v.clamp(20, 5000);
        }
        if let Some(v) = all
            .get("ignored_apps")
            .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
        {
            cfg.ignored_apps = v;
        }
        if let Some(v) = all
            .get("workspace_roots")
            .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
        {
            cfg.workspace_roots = v;
        }
        if let Some(v) = all
            .get("custom_redact_rules")
            .and_then(|s| serde_json::from_str::<Vec<CustomRedactRule>>(s).ok())
        {
            cfg.custom_redact_rules = v;
        }
        if let Some(v) = all
            .get("shortcuts")
            .and_then(|s| serde_json::from_str::<ShortcutConfig>(s).ok())
        {
            cfg.shortcuts = v;
        }
        if let Some(v) = all.get("theme") {
            if matches!(v.as_str(), "dark" | "light" | "system") {
                cfg.theme = v.clone();
            }
        }
        if let Some(v) = all.get("privacy_mask") {
            cfg.privacy_mask = v == "1" || v == "true";
        }
        if let Some(v) = all
            .get("web_search_engines")
            .and_then(|s| serde_json::from_str::<Vec<WebSearchEngine>>(s).ok())
        {
            cfg.web_search_engines = v;
        }
        if let Some(v) = all
            .get("webdav")
            .and_then(|s| serde_json::from_str::<WebDavConfig>(s).ok())
        {
            cfg.webdav = v;
        }
        if let Some(v) = all.get("text_expander_enabled") {
            cfg.text_expander_enabled = v == "1" || v == "true";
        }
        if let Some(v) = all.get("text_expander_prefix") {
            if !v.trim().is_empty() {
                cfg.text_expander_prefix = v.trim().to_string();
            }
        }
        if let Some(v) = all.get("panel_opacity").and_then(|s| s.parse::<u8>().ok()) {
            cfg.panel_opacity = v.clamp(70, 100);
        }
    }
    cfg
}

fn sync_expander_config(
    db: &Arc<Mutex<FlintDb>>,
    settings: &Arc<Mutex<FlintSettings>>,
    expander_config: &Arc<RwLock<ExpanderConfig>>,
) {
    let (enabled, prefix, ignored_apps) = settings
        .lock()
        .map(|s| {
            (
                s.text_expander_enabled,
                s.text_expander_prefix.clone(),
                s.ignored_apps.clone(),
            )
        })
        .unwrap_or_else(|_| (true, ";".to_string(), Vec::new()));

    let entries: Vec<ExpanderEntry> = db
        .lock()
        .ok()
        .and_then(|d| d.list_snippets(None).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| {
            let kw = s.keyword?.trim().to_string();
            if kw.is_empty() {
                None
            } else {
                Some(ExpanderEntry {
                    id: s.id,
                    keyword: kw,
                    body: s.body,
                })
            }
        })
        .collect();

    if let Ok(mut guard) = expander_config.write() {
        guard.enabled = enabled;
        guard.prefix = prefix;
        guard.ignored_apps = ignored_apps;
        guard.entries = entries;
    }
}

fn schedule_debounced_auto_sync(app: &AppHandle) {
    let state = app.state::<AppState>();
    let should_sync = state
        .settings
        .lock()
        .map(|s| s.webdav.auto_sync && !s.webdav.url.trim().is_empty())
        .unwrap_or(false);
    if !should_sync {
        return;
    }
    let seq = state.auto_sync_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let app_handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let st = app_handle.state::<AppState>();
        if st.auto_sync_seq.load(Ordering::SeqCst) != seq {
            return; // superseded by newer edit
        }
        let cfg = match st.settings.lock() {
            Ok(s) => s.webdav.clone(),
            Err(_) => return,
        };
        if !cfg.auto_sync || cfg.url.trim().is_empty() {
            return;
        }
        let app_async = app_handle.clone();
        tauri::async_runtime::spawn(async move {
            let _ = perform_webdav_push(&app_async, cfg).await;
        });
    });
}

fn resolve_data_dir(app: &tauri::App) -> Result<(PathBuf, bool), Box<dyn std::error::Error>> {
    let has_portable_flag = std::env::args().any(|a| a == "--portable");
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));

    if let Some(dir) = exe_dir {
        if has_portable_flag || dir.join("portable").exists() || dir.join("flint.portable").exists()
        {
            let data_dir = dir.join("flint-data");
            std::fs::create_dir_all(&data_dir)?;
            return Ok((data_dir, true));
        }
    }

    let app_data_dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&app_data_dir)?;
    Ok((app_data_dir, false))
}

fn position_window_on_active_monitor(window: &tauri::WebviewWindow) {
    if let (Ok(cursor), Ok(monitors), Ok(win_size)) = (
        window.cursor_position(),
        window.available_monitors(),
        window.outer_size(),
    ) {
        let target = monitors.into_iter().find(|m| {
            let pos = m.position();
            let size = m.size();
            cursor.x >= pos.x as f64
                && cursor.x < (pos.x + size.width as i32) as f64
                && cursor.y >= pos.y as f64
                && cursor.y < (pos.y + size.height as i32) as f64
        });

        if let Some(monitor) = target {
            let mpos = monitor.position();
            let msize = monitor.size();
            let x = mpos.x + ((msize.width as i32 - win_size.width as i32) / 2);
            let y = mpos.y + ((msize.height as i32 - win_size.height as i32) / 4).max(40);
            let _ = window.set_position(PhysicalPosition::new(x, y));
            return;
        }
    }
    let _ = window.center();
}

fn capture_active_file_dialog_if_any(app: &AppHandle) {
    if let Some((hwnd, cls)) = get_foreground_hwnd_and_class() {
        let state = app.state::<AppState>();
        let lock_res = state.last_dialog_hwnd.lock();
        if let Ok(mut guard) = lock_res {
            if cls == "#32770" {
                *guard = Some(hwnd);
            } else if let Some(prev) = *guard {
                if !is_file_dialog_hwnd(prev) {
                    *guard = None;
                }
            }
        }
    }
}

fn show_main_window(app: &AppHandle, mode: Option<&str>) {
    capture_active_file_dialog_if_any(app);
    if let Some(window) = app.get_webview_window("main") {
        position_window_on_active_monitor(&window);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        if let Some(m) = mode {
            let _ = window.emit("flint://switch-mode", m);
        }
    }
}

fn toggle_or_switch_window(app: &AppHandle, mode: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let is_visible = window.is_visible().unwrap_or(false);
        let is_focused = window.is_focused().unwrap_or(false);
        if is_visible && is_focused && (mode == "toggle" || mode == "launcher") {
            let _ = window.hide();
        } else {
            let target_mode = if mode == "toggle" { None } else { Some(mode) };
            show_main_window(app, target_mode);
        }
    }
}

fn spawn_clipboard_watcher(
    app: AppHandle,
    db: Arc<Mutex<FlintDb>>,
    settings: Arc<Mutex<FlintSettings>>,
    ignore_hash: Arc<Mutex<Option<String>>>,
    paste_stack: Arc<Mutex<PasteStackState>>,
    images_dir: PathBuf,
) {
    std::thread::spawn(move || {
        let mut last_hash = String::new();
        loop {
            std::thread::sleep(Duration::from_millis(350));

            let Ok(Some(captured)) = read_system_clipboard() else {
                continue;
            };

            let (kind, content, preview, hash, image_bytes) = match captured {
                CapturedClipboard::Text(text) => {
                    let h = sha256_hex(text.as_bytes());
                    let k = classify_text(&text).to_string();
                    let p = make_preview(&text, 140);
                    (k, text, p, h, None)
                }
                CapturedClipboard::Image {
                    width,
                    height,
                    png_bytes,
                } => {
                    let h = sha256_hex(&png_bytes);
                    let file_path = images_dir.join(format!("{}.png", &h[..16]));
                    let path_str = file_path.to_string_lossy().to_string();
                    let p = format!(
                        "图片截图 {width}×{height} ({:.1} KB)",
                        png_bytes.len() as f64 / 1024.0
                    );
                    ("image".to_string(), path_str, p, h, Some((file_path, png_bytes)))
                }
            };

            if hash == last_hash {
                continue;
            }
            last_hash = hash.clone();

            if let Ok(mut guard) = ignore_hash.lock() {
                if guard.as_deref() == Some(hash.as_str()) {
                    *guard = None;
                    continue;
                }
            }

            let source_app = get_foreground_app_name();
            let (max_history, ignored) = if let Ok(cfg) = settings.lock() {
                (cfg.max_history, cfg.ignored_apps.clone())
            } else {
                (500, Vec::new())
            };

            if let Some(ref app_name) = source_app {
                let lower = app_name.to_lowercase();
                if ignored.iter().any(|ig| ig.to_lowercase() == lower) {
                    continue;
                }
            }

            if let Some((path, bytes)) = image_bytes {
                if !path.exists() {
                    let _ = std::fs::create_dir_all(&images_dir);
                    if std::fs::write(&path, bytes).is_err() {
                        continue;
                    }
                }
            }

            if let Ok(db_guard) = db.lock() {
                if let Ok(item) = db_guard.upsert_clipboard_item(
                    &kind,
                    &content,
                    &preview,
                    &hash,
                    source_app.as_deref(),
                    max_history,
                ) {
                    if let Ok(mut ps) = paste_stack.lock() {
                        if ps.recording {
                            ps.items.push_back(PasteStackItem {
                                id: item.id,
                                kind: item.kind.clone(),
                                preview: item.preview.clone(),
                                content: item.content.clone(),
                            });
                            if ps.items.len() > 50 {
                                ps.items.pop_front();
                            }
                        }
                    }
                    let _ = app.emit("flint://clipboard-updated", ());
                }
            }
        }
    });
}

fn current_process_memory_mb() -> f64 {
    let mut sys = System::new();
    let pid = Pid::from_u32(std::process::id());
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid)
        .map(|p| ((p.memory() as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0)
        .unwrap_or(0.0)
}

// ---- Tauri IPC Commands ----

#[tauri::command]
fn get_app_status(app: AppHandle, state: State<'_, AppState>) -> Result<AppStatus, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let stats = db.stats().map_err(|e| e.to_string())?;
    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let indexed_apps = state.apps_cache.lock().map(|v| v.len()).unwrap_or(0);
    let indexed_projects = state.projects_cache.lock().map(|v| v.len()).unwrap_or(0);
    let indexed_ide_projects = state.ide_projects_cache.lock().map(|v| v.len()).unwrap_or(0);
    let indexed_bookmarks = state.bookmarks_cache.lock().map(|v| v.len()).unwrap_or(0);
    let shortcut_conflicts = state
        .shortcut_conflicts
        .lock()
        .map(|v| v.clone())
        .unwrap_or_default();
    let (theme, privacy_mask, panel_opacity, text_expander_enabled, shortcuts, webdav_status) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.theme.clone(),
                s.privacy_mask,
                s.panel_opacity,
                s.text_expander_enabled,
                s.shortcuts.clone(),
                s.webdav.last_sync_status.clone(),
            )
        })
        .unwrap_or_else(|_| {
            (
                "dark".to_string(),
                false,
                95,
                true,
                ShortcutConfig::default(),
                None,
            )
        });
    let (paste_stack_count, paste_stack_recording) = state
        .paste_stack
        .lock()
        .map(|ps| (ps.items.len(), ps.recording))
        .unwrap_or((0, false));
    let active_timer = state.active_timer.lock().ok().and_then(|t| t.clone());
    let active_file_dialog = state
        .last_dialog_hwnd
        .lock()
        .ok()
        .and_then(|h| *h)
        .map(is_file_dialog_hwnd)
        .unwrap_or(false);

    Ok(AppStatus {
        version: env!("CARGO_PKG_VERSION").to_string(),
        db: stats,
        media: media_capabilities(),
        portable_mode: state.portable_mode,
        autostart_enabled,
        indexed_apps,
        indexed_projects,
        indexed_ide_projects,
        indexed_bookmarks,
        indexed_files: state.file_index.len(),
        indexing_files: state.file_index.is_indexing(),
        index_duration_ms: state.file_index.last_scan_ms(),
        memory_mb: current_process_memory_mb(),
        shortcut_conflicts,
        theme,
        privacy_mask,
        panel_opacity,
        text_expander_enabled,
        shortcuts,
        paste_stack_count,
        paste_stack_recording,
        active_timer,
        active_file_dialog,
        webdav_last_sync_status: webdav_status,
    })
}

#[tauri::command]
fn hide_window(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn get_settings(app: AppHandle, state: State<'_, AppState>) -> Result<FlintSettings, String> {
    let mut cfg = state.settings.lock().map_err(|e| e.to_string())?.clone();
    cfg.autostart = app.autolaunch().is_enabled().unwrap_or(cfg.autostart);
    cfg.portable_mode = state.portable_mode;
    Ok(cfg)
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut next: FlintSettings,
) -> Result<SaveSettingsResponse, String> {
    next.max_history = next.max_history.clamp(20, 5000);
    next.panel_opacity = next.panel_opacity.clamp(70, 100);
    next.portable_mode = state.portable_mode;
    if !matches!(next.theme.as_str(), "dark" | "light" | "system") {
        next.theme = "dark".to_string();
    }
    if next.text_expander_prefix.trim().is_empty() {
        next.text_expander_prefix = ";".to_string();
    } else {
        next.text_expander_prefix = next.text_expander_prefix.trim().to_string();
    }

    if next.autostart {
        let _ = app.autolaunch().enable();
    } else {
        let _ = app.autolaunch().disable();
    }

    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.set_setting("max_history", &next.max_history.to_string())
            .map_err(|e| e.to_string())?;
        db.set_setting(
            "ignored_apps",
            &serde_json::to_string(&next.ignored_apps).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        db.set_setting(
            "workspace_roots",
            &serde_json::to_string(&next.workspace_roots).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        db.set_setting(
            "custom_redact_rules",
            &serde_json::to_string(&next.custom_redact_rules).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        db.set_setting(
            "shortcuts",
            &serde_json::to_string(&next.shortcuts).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        db.set_setting("theme", &next.theme)
            .map_err(|e| e.to_string())?;
        db.set_setting("privacy_mask", if next.privacy_mask { "1" } else { "0" })
            .map_err(|e| e.to_string())?;
        db.set_setting(
            "web_search_engines",
            &serde_json::to_string(&next.web_search_engines).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        db.set_setting(
            "webdav",
            &serde_json::to_string(&next.webdav).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        db.set_setting(
            "text_expander_enabled",
            if next.text_expander_enabled { "1" } else { "0" },
        )
        .map_err(|e| e.to_string())?;
        db.set_setting("text_expander_prefix", &next.text_expander_prefix)
            .map_err(|e| e.to_string())?;
        db.set_setting("panel_opacity", &next.panel_opacity.to_string())
            .map_err(|e| e.to_string())?;
    }

    let conflicts = apply_shortcuts(&app, &next.shortcuts);
    if let Ok(mut cg) = state.shortcut_conflicts.lock() {
        *cg = conflicts.clone();
    }

    let projects = scan_git_projects(&next.workspace_roots);
    if let Ok(mut pcache) = state.projects_cache.lock() {
        *pcache = projects;
    }

    if let Ok(mut guard) = state.settings.lock() {
        *guard = next.clone();
    }
    sync_expander_config(&state.db, &state.settings, &state.expander_config);
    schedule_debounced_auto_sync(&app);

    Ok(SaveSettingsResponse {
        settings: next,
        shortcut_conflicts: conflicts,
    })
}

#[tauri::command]
fn set_privacy_mask(state: State<'_, AppState>, enabled: bool) -> Result<bool, String> {
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.set_setting("privacy_mask", if enabled { "1" } else { "0" })
            .map_err(|e| e.to_string())?;
    }
    if let Ok(mut guard) = state.settings.lock() {
        guard.privacy_mask = enabled;
    }
    Ok(enabled)
}

fn reload_runtime_after_import(app: &AppHandle, state: &AppState) {
    let autostart = app.autolaunch().is_enabled().unwrap_or(false);
    let reloaded = if let Ok(db) = state.db.lock() {
        Some(load_settings_from_db(&db, state.portable_mode, autostart))
    } else {
        None
    };
    if let Some(cfg) = reloaded {
        let conflicts = apply_shortcuts(app, &cfg.shortcuts);
        if let Ok(mut cg) = state.shortcut_conflicts.lock() {
            *cg = conflicts;
        }
        let projects = scan_git_projects(&cfg.workspace_roots);
        if let Ok(mut pc) = state.projects_cache.lock() {
            *pc = projects;
        }
        if let Ok(mut sg) = state.settings.lock() {
            *sg = cfg;
        }
    }
    sync_expander_config(&state.db, &state.settings, &state.expander_config);
}

fn resolve_webdav_target_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("请先填写 WebDAV 地址（例如坚果云 / Nextcloud 目录链接）".to_string());
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("WebDAV 地址必须以 https:// 或 http:// 开头".to_string());
    }
    if trimmed.ends_with(".json") {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("{}/flint-sync.json", trimmed.trim_end_matches('/')))
    }
}

fn persist_webdav_config_and_status(
    app: &AppHandle,
    submitted: Option<&WebDavConfig>,
    status_msg: String,
) {
    let state = app.state::<AppState>();
    let now = Utc::now().timestamp_millis();
    let updated_cfg = if let Ok(mut s) = state.settings.lock() {
        if let Some(cfg) = submitted {
            s.webdav.url = cfg.url.clone();
            s.webdav.username = cfg.username.clone();
            s.webdav.password = cfg.password.clone();
            s.webdav.passphrase = cfg.passphrase.clone();
            s.webdav.auto_sync = cfg.auto_sync;
        }
        s.webdav.last_sync_at = Some(now);
        s.webdav.last_sync_status = Some(status_msg);
        Some(s.webdav.clone())
    } else {
        None
    };
    if let Some(wd) = updated_cfg {
        if let Ok(db) = state.db.lock() {
            if let Ok(json) = serde_json::to_string(&wd) {
                let _ = db.set_setting("webdav", &json);
            }
        }
    }
}

async fn perform_webdav_push(app: &AppHandle, cfg: WebDavConfig) -> Result<String, String> {
    let target_url = resolve_webdav_target_url(&cfg.url)?;
    let state = app.state::<AppState>();
    let bundle = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.export_sync_bundle(env!("CARGO_PKG_VERSION"))
            .map_err(|e| e.to_string())?
    };
    let encrypted = !cfg.passphrase.trim().is_empty();
    let body = encode_sync_payload(&bundle, &cfg.passphrase)?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let mut req = client
        .put(&target_url)
        .header("Content-Type", "application/json; charset=utf-8")
        .body(body);
    if !cfg.username.trim().is_empty() {
        let cred = format!("{}:{}", cfg.username.trim(), cfg.password);
        let encoded = base64::engine::general_purpose::STANDARD.encode(cred.as_bytes());
        req = req.header("Authorization", format!("Basic {encoded}"));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("WebDAV 上传连接失败: {e}"))?;
    if !resp.status().is_success() {
        let msg = format!("WebDAV 上传失败，HTTP {}", resp.status());
        persist_webdav_config_and_status(app, Some(&cfg), msg.clone());
        return Err(msg);
    }
    let tag = if encrypted { "AES-256-GCM 密文" } else { "明文 JSON" };
    let msg = format!(
        "已同步上传（{tag} · {} 片段 · {} 脚本 · {} 置顶）",
        bundle.snippets.len(),
        bundle.scripts.len(),
        bundle.pinned_clipboard.len()
    );
    persist_webdav_config_and_status(app, Some(&cfg), msg.clone());
    Ok(msg)
}

#[tauri::command]
fn export_backup_file(state: State<'_, AppState>) -> Result<String, String> {
    let bundle = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.export_sync_bundle(env!("CARGO_PKG_VERSION"))
            .map_err(|e| e.to_string())?
    };

    let Some(path) = rfd::FileDialog::new()
        .set_title("导出 Flint 配置与资产备份")
        .set_file_name("flint-backup.json")
        .add_filter("Flint JSON 备份", &["json"])
        .save_file()
    else {
        return Err("已取消导出".to_string());
    };

    let json = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
fn import_backup_file(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncImportSummary, String> {
    let Some(path) = rfd::FileDialog::new()
        .set_title("导入 Flint 备份文件")
        .add_filter("Flint JSON 备份", &["json"])
        .pick_file()
    else {
        return Err("已取消导入".to_string());
    };

    let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let passphrase = state
        .settings
        .lock()
        .map(|s| s.webdav.passphrase.clone())
        .unwrap_or_default();
    let (bundle, _) = decode_sync_payload(&raw, &passphrase)?;

    let summary = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.import_sync_bundle(&bundle).map_err(|e| e.to_string())?
    };
    reload_runtime_after_import(&app, &state);
    Ok(summary)
}

#[tauri::command]
async fn webdav_push_sync(app: AppHandle, cfg: WebDavConfig) -> Result<String, String> {
    perform_webdav_push(&app, cfg).await
}

#[tauri::command]
async fn webdav_pull_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    cfg: WebDavConfig,
) -> Result<WebDavPullResponse, String> {
    let target_url = resolve_webdav_target_url(&cfg.url)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let mut req = client.get(&target_url);
    if !cfg.username.trim().is_empty() {
        let cred = format!("{}:{}", cfg.username.trim(), cfg.password);
        let encoded = base64::engine::general_purpose::STANDARD.encode(cred.as_bytes());
        req = req.header("Authorization", format!("Basic {encoded}"));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("WebDAV 拉取连接失败: {e}"))?;
    if !resp.status().is_success() {
        let msg = format!("WebDAV 拉取失败，HTTP {}", resp.status());
        persist_webdav_config_and_status(&app, Some(&cfg), msg.clone());
        return Err(msg);
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    let (bundle, encrypted) = decode_sync_payload(&text, &cfg.passphrase)?;

    let summary = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.import_sync_bundle(&bundle).map_err(|e| e.to_string())?
    };
    reload_runtime_after_import(&app, &state);
    let tag = if encrypted { "已解密" } else { "明文" };
    persist_webdav_config_and_status(
        &app,
        Some(&cfg),
        format!(
            "拉取合并成功（{tag} · {} 片段 · {} 脚本）",
            summary.snippets_merged, summary.scripts_merged
        ),
    );
    Ok(WebDavPullResponse {
        summary,
        encrypted,
        remote_exported_at: bundle.exported_at,
    })
}

// ---- Module A: Clipboard, Tags & Sequential Paste Stack Commands ----

#[tauri::command]
fn list_clipboard(
    state: State<'_, AppState>,
    query: Option<String>,
    kind_filter: Option<String>,
    tag_filter: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<ClipboardItem>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_clipboard_items_filtered(
        query.as_deref(),
        kind_filter.as_deref(),
        tag_filter.as_deref(),
        limit.unwrap_or(1000),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_clipboard_tag(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    tag: Option<String>,
) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.set_clipboard_tag(id, tag.as_deref())
            .map_err(|e| e.to_string())?;
    }
    schedule_debounced_auto_sync(&app);
    Ok(())
}

#[tauri::command]
fn list_clipboard_tags(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_clipboard_tags().map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_pin_clipboard(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<bool, String> {
    let pinned = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.toggle_pin_clipboard(id).map_err(|e| e.to_string())?
    };
    schedule_debounced_auto_sync(&app);
    Ok(pinned)
}

#[tauri::command]
fn delete_clipboard(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_clipboard_item(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_unpinned_clipboard(state: State<'_, AppState>) -> Result<usize, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.clear_unpinned_clipboard().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_paste_stack(state: State<'_, AppState>) -> Result<PasteStackSnapshot, String> {
    let ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
    Ok(PasteStackSnapshot {
        recording: ps.recording,
        items: ps.items.iter().cloned().collect(),
    })
}

#[tauri::command]
fn toggle_paste_stack_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PasteStackSnapshot, String> {
    let snap = {
        let mut ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
        ps.recording = !ps.recording;
        PasteStackSnapshot {
            recording: ps.recording,
            items: ps.items.iter().cloned().collect(),
        }
    };
    let _ = app.emit("flint://paste-stack-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn push_to_paste_stack(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<PasteStackSnapshot, String> {
    let item = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_clipboard_item(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "剪贴板记录不存在".to_string())?
    };
    let snap = {
        let mut ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
        ps.items.push_back(PasteStackItem {
            id: item.id,
            kind: item.kind,
            preview: item.preview,
            content: item.content,
        });
        PasteStackSnapshot {
            recording: ps.recording,
            items: ps.items.iter().cloned().collect(),
        }
    };
    let _ = app.emit("flint://paste-stack-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn remove_from_paste_stack(
    app: AppHandle,
    state: State<'_, AppState>,
    index: usize,
) -> Result<PasteStackSnapshot, String> {
    let snap = {
        let mut ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
        if index < ps.items.len() {
            ps.items.remove(index);
        }
        PasteStackSnapshot {
            recording: ps.recording,
            items: ps.items.iter().cloned().collect(),
        }
    };
    let _ = app.emit("flint://paste-stack-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn clear_paste_stack(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PasteStackSnapshot, String> {
    let snap = {
        let mut ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
        ps.items.clear();
        ps.recording = false;
        PasteStackSnapshot {
            recording: ps.recording,
            items: Vec::new(),
        }
    };
    let _ = app.emit("flint://paste-stack-updated", &snap);
    Ok(snap)
}

fn pop_and_paste_stack_internal(app: &AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let (next_opt, snap) = {
        let mut ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
        let next = ps.items.pop_front();
        let snap = PasteStackSnapshot {
            recording: ps.recording,
            items: ps.items.iter().cloned().collect(),
        };
        (next, snap)
    };
    let _ = app.emit("flint://paste-stack-updated", &snap);

    let Some(item) = next_opt else {
        return Err("粘贴栈为空".to_string());
    };

    if item.kind == "image" {
        if let Ok(bytes) = std::fs::read(&item.content) {
            let h = sha256_hex(&bytes);
            if let Ok(mut g) = state.ignore_hash.lock() {
                *g = Some(h);
            }
        }
        write_image_file_to_clipboard(&item.content).map_err(|e| e.to_string())?;
    } else {
        let h = sha256_hex(item.content.as_bytes());
        if let Ok(mut g) = state.ignore_hash.lock() {
            *g = Some(h);
        }
        write_text_to_clipboard(&item.content).map_err(|e| e.to_string())?;
    }

    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        }
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(80));
        let _ = simulate_paste();
    });
    Ok(format!("已出栈粘贴（剩余 {} 条）", snap.items.len()))
}

#[tauri::command]
fn pop_paste_stack_and_paste(app: AppHandle) -> Result<String, String> {
    pop_and_paste_stack_internal(&app)
}

#[tauri::command]
fn save_clipboard_image_as(path: String, format: String) -> Result<String, String> {
    let is_webp = format.eq_ignore_ascii_case("webp");
    let ext = if is_webp { "webp" } else { "png" };
    let Some(dest) = rfd::FileDialog::new()
        .set_title("将剪贴板图片另存为")
        .set_file_name(&format!("flint-image.{ext}"))
        .add_filter(if is_webp { "WebP 图片" } else { "PNG 图片" }, &[ext])
        .save_file()
    else {
        return Err("已取消另存为".to_string());
    };

    let res = process_image(&MediaProcessRequest {
        input_path: path,
        action: if is_webp {
            MediaAction::ConvertWebp
        } else {
            MediaAction::ConvertPng
        },
        quality: Some(90),
        max_dimension: None,
    })
    .map_err(|e| e.to_string())?;

    std::fs::copy(&res.output_path, &dest).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&res.output_path);
    Ok(dest.to_string_lossy().to_string())
}

#[tauri::command]
fn paste_clipboard_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    redact: bool,
    auto_paste: bool,
) -> Result<String, String> {
    let item = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_clipboard_item(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "剪贴板记录不存在".to_string())?
    };

    if item.kind == "image" {
        if let Ok(bytes) = std::fs::read(&item.content) {
            let hash = sha256_hex(&bytes);
            if let Ok(mut guard) = state.ignore_hash.lock() {
                *guard = Some(hash);
            }
        }
        write_image_file_to_clipboard(&item.content).map_err(|e| e.to_string())?;
    } else {
        let final_text = if redact {
            let custom = state
                .settings
                .lock()
                .map(|s| s.custom_redact_rules.clone())
                .unwrap_or_default();
            redact_with_custom_rules(&item.content, &custom).redacted
        } else {
            item.content.clone()
        };
        let hash = sha256_hex(final_text.as_bytes());
        if let Ok(mut guard) = state.ignore_hash.lock() {
            *guard = Some(hash);
        }
        write_text_to_clipboard(&final_text).map_err(|e| e.to_string())?;
    }

    if auto_paste {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(80));
            let _ = simulate_paste();
        });
    }

    Ok(if redact {
        "已脱敏并粘贴".to_string()
    } else {
        "已写入剪贴板".to_string()
    })
}

#[tauri::command]
fn copy_text(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
    redact: bool,
    auto_paste: Option<bool>,
) -> Result<String, String> {
    let final_text = if redact {
        let custom = state
            .settings
            .lock()
            .map(|s| s.custom_redact_rules.clone())
            .unwrap_or_default();
        redact_with_custom_rules(&text, &custom).redacted
    } else {
        text
    };

    let hash = sha256_hex(final_text.as_bytes());
    if let Ok(mut guard) = state.ignore_hash.lock() {
        *guard = Some(hash);
    }
    write_text_to_clipboard(&final_text).map_err(|e| e.to_string())?;

    if auto_paste.unwrap_or(false) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(80));
            let _ = simulate_paste();
        });
    }
    Ok(final_text)
}

#[tauri::command]
fn redact_preview(state: State<'_, AppState>, input: String) -> RedactResult {
    let custom = state
        .settings
        .lock()
        .map(|s| s.custom_redact_rules.clone())
        .unwrap_or_default();
    redact_with_custom_rules(&input, &custom)
}

#[tauri::command]
fn detect_transforms(input: String) -> Vec<TransformOption> {
    detect_available_transforms(&input)
}

#[tauri::command]
fn apply_transform(input: String, action: TransformAction) -> Result<String, String> {
    transform_text(&input, action).map_err(|e| e.to_string())
}

// ---- Module C: Launcher, Windows Integration, IDE/Bookmarks, Timers & Scripts ----

#[tauri::command]
fn generate_uuid() -> QuickUtilityResult {
    generate_uuid_v4()
}

#[tauri::command]
fn current_timestamp() -> QuickUtilityResult {
    current_unix_timestamp()
}

#[tauri::command]
fn generate_strong_password(length: Option<usize>) -> QuickUtilityResult {
    generate_password(length.unwrap_or(20))
}

#[tauri::command]
fn get_local_ip() -> QuickUtilityResult {
    local_ip_address()
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    launch_path(&url).map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
fn open_ide_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    ide: String,
    ide_label: Option<String>,
    query: Option<String>,
) -> Result<(), String> {
    if let Ok(db) = state.db.lock() {
        let _ = db.record_launch(&format!("ide:{ide}:{path}"), query.as_deref());
    }
    open_ide_project(&path, &ide, ide_label.as_deref()).map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
fn run_window_action(app: AppHandle, hwnd: isize, action: String) -> Result<String, String> {
    if action != "topmost" && action != "close" {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
    }
    perform_window_action(hwnd, &action).map_err(|e| e.to_string())
}

fn start_timer_internal(app: &AppHandle, seconds: u64, label: String) -> ActiveTimerState {
    let state = app.state::<AppState>();
    let seq = state.timer_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let ends_at_ms = Utc::now().timestamp_millis() + (seconds as i64 * 1000);
    let timer_state = ActiveTimerState {
        id: seq,
        label: label.clone(),
        ends_at_ms,
    };
    if let Ok(mut g) = state.active_timer.lock() {
        *g = Some(timer_state.clone());
    }
    let _ = app.emit("flint://timer-updated", &Some(timer_state.clone()));

    let app_clone = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds));
        let st = app_clone.state::<AppState>();
        if st.timer_seq.load(Ordering::SeqCst) != seq {
            return; // cancelled or replaced
        }
        if let Ok(mut g) = st.active_timer.lock() {
            *g = None;
        }
        let _ = app_clone.emit("flint://timer-updated", &Option::<ActiveTimerState>::None);
        show_windows_notification("Flint 倒计时结束", &format!("「{label}」时间到！"));
    });

    timer_state
}

#[tauri::command]
fn start_countdown_timer(
    app: AppHandle,
    seconds: u64,
    label: String,
) -> Result<ActiveTimerState, String> {
    if seconds == 0 || seconds > 86_400 {
        return Err("倒计时必须在 1 秒到 24 小时之间".to_string());
    }
    Ok(start_timer_internal(&app, seconds, label))
}

#[tauri::command]
fn cancel_countdown_timer(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.timer_seq.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut g) = state.active_timer.lock() {
        *g = None;
    }
    let _ = app.emit("flint://timer-updated", &Option::<ActiveTimerState>::None);
    Ok(())
}

#[tauri::command]
fn run_system_command(app: AppHandle, cmd_id: String) -> Result<String, String> {
    if cmd_id == "pomodoro_25" {
        start_timer_internal(&app, 25 * 60, "番茄钟专注 (25m)".to_string());
        return Ok("已启动 25 分钟番茄钟，到期将弹出系统提醒".to_string());
    }
    if cmd_id == "timer_5" {
        start_timer_internal(&app, 5 * 60, "短暂休息 (5m)".to_string());
        return Ok("已启动 5 分钟休息倒计时".to_string());
    }
    if matches!(cmd_id.as_str(), "lock" | "screen_off") {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
    }
    execute_system_command(&cmd_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn jump_to_file_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<String, String> {
    let dialog_hwnd = state
        .last_dialog_hwnd
        .lock()
        .map_err(|e| e.to_string())?
        .filter(|&h| is_file_dialog_hwnd(h))
        .ok_or_else(|| "当前没有活动的系统「打开/保存」文件对话框，请先在目标软件中打开文件选择框".to_string())?;

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    jump_file_dialog_to_path(dialog_hwnd, &path).map_err(|e| e.to_string())
}

fn handle_quick_switch_hotkey(app: &AppHandle) {
    let fg = get_foreground_hwnd_and_class();
    if let Some((hwnd, cls)) = fg {
        if cls == "#32770" {
            // Save dialog HWND and try instant jump to active Explorer folder
            let state = app.state::<AppState>();
            if let Ok(mut g) = state.last_dialog_hwnd.lock() {
                *g = Some(hwnd);
            }
            let app_clone = app.clone();
            std::thread::spawn(move || {
                let folders = list_open_explorer_folders();
                if let Some(first) = folders.first() {
                    if jump_file_dialog_to_path(hwnd, first).is_ok() {
                        return;
                    }
                }
                // No Explorer window open -> open Flint in file search mode so user picks any folder!
                show_main_window(&app_clone, Some("launcher"));
                if let Some(w) = app_clone.get_webview_window("main") {
                    let _ = w.emit("flint://prefill-query", "f ");
                }
            });
            return;
        }
    }
    // Not in a file dialog: open Flint launcher directly
    show_main_window(app, Some("launcher"));
}

#[tauri::command]
fn get_script_presets() -> Vec<ScriptPreset> {
    script_presets()
}

fn get_cached_icon(state: &State<'_, AppState>, path: &str) -> Option<String> {
    if let Ok(cache) = state.icon_cache.lock() {
        if let Some(cached) = cache.get(path) {
            return cached.clone();
        }
    }
    let extracted = extract_file_icon_data_url(path);
    if let Ok(mut cache) = state.icon_cache.lock() {
        cache.insert(path.to_string(), extracted.clone());
    }
    extracted
}

#[tauri::command]
fn launcher_query(
    state: State<'_, AppState>,
    query: String,
) -> Result<LauncherSearchResult, String> {
    let q = query.trim();
    let lower = q.to_lowercase();
    let indexed_files = state.file_index.len();
    let indexing_files = state.file_index.is_indexing();
    let active_file_dialog = state
        .last_dialog_hwnd
        .lock()
        .ok()
        .and_then(|h| *h)
        .map(is_file_dialog_hwnd)
        .unwrap_or(false);

    // 1. Dedicated Window Switcher mode: `w` / `w <query>` / `win <query>`
    if lower == "w" || lower == "win" || lower.starts_with("w ") || lower.starts_with("win ") {
        let wq = lower
            .strip_prefix("win")
            .or_else(|| lower.strip_prefix('w'))
            .unwrap_or("")
            .trim();
        let windows = search_open_windows(wq, 20);
        return Ok(LauncherSearchResult {
            utilities: Vec::new(),
            ports: Vec::new(),
            snippets: Vec::new(),
            scripts: Vec::new(),
            apps: Vec::new(),
            projects: Vec::new(),
            ide_projects: Vec::new(),
            bookmarks: Vec::new(),
            windows,
            system_commands: Vec::new(),
            timer_spec: None,
            files: Vec::new(),
            web_match: None,
            indexed_files,
            indexing_files,
            active_file_dialog,
        });
    }

    // 2. Dedicated Browser Bookmarks mode: `bm` / `bm <query>`
    if lower == "bm" || lower.starts_with("bm ") {
        let bq = q.get(2..).unwrap_or("").trim();
        let bookmarks = state
            .bookmarks_cache
            .lock()
            .map(|c| search_bookmarks(&c, bq, 25))
            .unwrap_or_default();
        return Ok(LauncherSearchResult {
            utilities: Vec::new(),
            ports: Vec::new(),
            snippets: Vec::new(),
            scripts: Vec::new(),
            apps: Vec::new(),
            projects: Vec::new(),
            ide_projects: Vec::new(),
            bookmarks,
            windows: Vec::new(),
            system_commands: Vec::new(),
            timer_spec: None,
            files: Vec::new(),
            web_match: None,
            indexed_files,
            indexing_files,
            active_file_dialog,
        });
    }

    // 3. Dedicated IDE Recent Projects mode: `p` / `p <query>` / `ide <query>`
    if lower == "p" || lower == "ide" || lower.starts_with("p ") || lower.starts_with("ide ") {
        let pq = lower
            .strip_prefix("ide")
            .or_else(|| lower.strip_prefix('p'))
            .unwrap_or("")
            .trim();
        let ide_projects = state
            .ide_projects_cache
            .lock()
            .map(|c| search_ide_projects(&c, pq, 25))
            .unwrap_or_default();
        return Ok(LauncherSearchResult {
            utilities: Vec::new(),
            ports: Vec::new(),
            snippets: Vec::new(),
            scripts: Vec::new(),
            apps: Vec::new(),
            projects: Vec::new(),
            ide_projects,
            bookmarks: Vec::new(),
            windows: Vec::new(),
            system_commands: Vec::new(),
            timer_spec: None,
            files: Vec::new(),
            web_match: None,
            indexed_files,
            indexing_files,
            active_file_dialog,
        });
    }

    // 4. Dedicated local file search mode: `f <query>`, `file <query>`, or direct path `D:\...`
    let file_only_query = lower
        .strip_prefix("f ")
        .or_else(|| lower.strip_prefix("file "))
        .map(|s| s.trim().to_string());
    let is_path_query = {
        let b = q.as_bytes();
        b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
    };

    let web_engines = state
        .settings
        .lock()
        .map(|s| s.web_search_engines.clone())
        .unwrap_or_else(|_| default_web_search_engines());
    let web_match = match_web_search_keyword(q, &web_engines);

    if let Some(fq) = file_only_query {
        let mut files = state.file_index.search(&fq, 25);
        if let Ok(db) = state.db.lock() {
            let boosts = db.get_frecency_boosts(Some(&fq)).unwrap_or_default();
            for f in &mut files {
                f.score += boosts.get(&format!("file:{}", f.path)).copied().unwrap_or(0);
            }
            files.sort_by(|a, b| b.score.cmp(&a.score));
        }
        return Ok(LauncherSearchResult {
            utilities: Vec::new(),
            ports: Vec::new(),
            snippets: Vec::new(),
            scripts: Vec::new(),
            apps: Vec::new(),
            projects: Vec::new(),
            ide_projects: Vec::new(),
            bookmarks: Vec::new(),
            windows: Vec::new(),
            system_commands: Vec::new(),
            timer_spec: None,
            files,
            web_match: None,
            indexed_files,
            indexing_files,
            active_file_dialog,
        });
    }

    if is_path_query {
        let files = state.file_index.search(q, 30);
        return Ok(LauncherSearchResult {
            utilities: Vec::new(),
            ports: Vec::new(),
            snippets: Vec::new(),
            scripts: Vec::new(),
            apps: Vec::new(),
            projects: Vec::new(),
            ide_projects: Vec::new(),
            bookmarks: Vec::new(),
            windows: Vec::new(),
            system_commands: Vec::new(),
            timer_spec: None,
            files,
            web_match: None,
            indexed_files,
            indexing_files,
            active_file_dialog,
        });
    }

    let utilities = evaluate_inline_query(q);
    let timer_spec = parse_timer_query(q);
    let system_commands = search_system_commands(q);

    // Port inspector trigger: `:3000`, `port`, `port 8080`, `ports`
    let ports = if lower.starts_with(':')
        || lower == "port"
        || lower == "ports"
        || lower.starts_with("port ")
    {
        let filter = lower
            .strip_prefix("ports")
            .or_else(|| lower.strip_prefix("port"))
            .unwrap_or(&lower)
            .trim();
        list_listening_ports(if filter.is_empty() { None } else { Some(filter) }).unwrap_or_default()
    } else {
        Vec::new()
    };

    let (boosts, raw_snippets, raw_scripts) = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let boosts = db
            .get_frecency_boosts(if q.is_empty() { None } else { Some(q) })
            .unwrap_or_default();
        let all = db.list_snippets(None).unwrap_or_default();
        let scripts = db.list_scripts().unwrap_or_default();
        (boosts, all, scripts)
    };

    // Match parameterized scripts (`<keyword> <args>`) as well as regular scripts
    let split_kw_args = q.split_once(char::is_whitespace);
    let scripts: Vec<ScoredScript> = if q.is_empty() {
        raw_scripts
            .into_iter()
            .take(4)
            .map(|script_cmd| ScoredScript {
                script_cmd,
                score: 0,
                matched_indices: Vec::new(),
                args: None,
                rendered_preview: None,
            })
            .collect()
    } else {
        let mut scored: Vec<ScoredScript> = raw_scripts
            .into_iter()
            .filter_map(|sc| {
                // Parameterized match: `<keyword> <args>`
                if let (Some((kw_tok, arg_rest)), Some(sc_kw)) = (split_kw_args, sc.keyword.as_deref()) {
                    if sc_kw.eq_ignore_ascii_case(kw_tok.trim()) && !arg_rest.trim().is_empty() {
                        let rendered = substitute_script_args(&sc.script, arg_rest);
                        return Some(ScoredScript {
                            score: 1220,
                            matched_indices: Vec::new(),
                            args: Some(arg_rest.trim().to_string()),
                            rendered_preview: Some(rendered),
                            script_cmd: sc,
                        });
                    }
                }
                let (py_full, py_init) = compute_pinyin(&sc.title);
                let kw = sc.keyword.as_deref().unwrap_or("");
                let m = listary_match(q, &sc.title, &py_full, &py_init, kw)?;
                let boost = boosts.get(&format!("script:{}", sc.id)).copied().unwrap_or(0);
                let preview = if script_expects_args(&sc.script) {
                    Some(format!(
                        "输入 `{} <参数>` 执行 · {}",
                        sc.keyword.as_deref().unwrap_or("kw"),
                        sc.script
                    ))
                } else {
                    None
                };
                Some(ScoredScript {
                    score: m.score + boost + 30,
                    matched_indices: m.matched_indices,
                    args: None,
                    rendered_preview: preview,
                    script_cmd: sc,
                })
            })
            .collect();
        scored.sort_by(|a, b| b.score.cmp(&a.score));
        scored.truncate(6);
        scored
    };

    let snippets: Vec<ScoredSnippet> = if q.is_empty() {
        raw_snippets
            .into_iter()
            .take(5)
            .map(|snippet| ScoredSnippet {
                snippet,
                score: 0,
                matched_indices: Vec::new(),
            })
            .collect()
    } else {
        let mut scored: Vec<ScoredSnippet> = raw_snippets
            .into_iter()
            .filter_map(|s| {
                let (py_full, py_init) = compute_pinyin(&s.title);
                let kw = s.keyword.as_deref().unwrap_or("");
                let m = listary_match(q, &s.title, &py_full, &py_init, kw).or_else(|| {
                    if s.body.to_lowercase().contains(&lower) {
                        Some(flint_launcher::MatchResult {
                            score: 260,
                            matched_indices: Vec::new(),
                        })
                    } else {
                        None
                    }
                })?;
                let boost = boosts.get(&format!("snippet:{}", s.id)).copied().unwrap_or(0);
                Some(ScoredSnippet {
                    score: m.score + boost,
                    matched_indices: m.matched_indices,
                    snippet: s,
                })
            })
            .collect();
        scored.sort_by(|a, b| b.score.cmp(&a.score));
        scored.truncate(6);
        scored
    };

    let mut apps: Vec<AppEntry> = state
        .apps_cache
        .lock()
        .map(|cache| {
            if q.is_empty() {
                const POPULAR: &[&str] = &[
                    "visual studio code",
                    "cursor",
                    "windows terminal",
                    "google chrome",
                    "microsoft edge",
                    "微信",
                    "wechat",
                    "clash",
                    "计算器",
                    "记事本",
                    "antigravity",
                    "powershell",
                ];
                let mut ranked: Vec<(i32, AppEntry)> = cache
                    .iter()
                    .map(|a| {
                        let ln = a.name.to_lowercase();
                        let pop_boost = POPULAR
                            .iter()
                            .enumerate()
                            .find(|(_, p)| ln.contains(**p))
                            .map(|(i, _)| 160 - i as i32 * 8)
                            .unwrap_or(0);
                        let frec = boosts.get(&format!("app:{}", a.path)).copied().unwrap_or(0);
                        let mut item = a.clone();
                        item.score = pop_boost + frec;
                        (item.score, item)
                    })
                    .collect();
                ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
                ranked.into_iter().take(8).map(|(_, a)| a).collect()
            } else {
                let mut scored: Vec<AppEntry> = cache
                    .iter()
                    .filter_map(|a| {
                        let m = listary_match(
                            q,
                            &a.name,
                            &a.pinyin_full,
                            &a.pinyin_initials,
                            &a.aliases,
                        )?;
                        let frec = boosts.get(&format!("app:{}", a.path)).copied().unwrap_or(0);
                        let mut item = a.clone();
                        item.score = m.score + frec + 40;
                        item.matched_indices = m.matched_indices;
                        Some(item)
                    })
                    .collect();
                scored.sort_by(|a, b| {
                    b.score
                        .cmp(&a.score)
                        .then_with(|| a.name.len().cmp(&b.name.len()))
                });
                scored.truncate(10);
                scored
            }
        })
        .unwrap_or_default();

    for app in &mut apps {
        app.icon_data_url = get_cached_icon(&state, &app.path);
    }

    let projects: Vec<GitProject> = state
        .projects_cache
        .lock()
        .map(|cache| {
            if q.is_empty() {
                cache.iter().take(5).cloned().collect()
            } else {
                let mut scored: Vec<GitProject> = cache
                    .iter()
                    .filter_map(|p| {
                        let m = listary_match(q, &p.name, &p.pinyin_full, &p.pinyin_initials, "")?;
                        let frec = boosts.get(&format!("proj:{}", p.path)).copied().unwrap_or(0);
                        let mut item = p.clone();
                        item.score = m.score + frec;
                        item.matched_indices = m.matched_indices;
                        Some(item)
                    })
                    .collect();
                scored.sort_by(|a, b| b.score.cmp(&a.score));
                scored.truncate(6);
                scored
            }
        })
        .unwrap_or_default();

    let ide_projects: Vec<IdeProject> = state
        .ide_projects_cache
        .lock()
        .map(|cache| {
            let mut matched = search_ide_projects(&cache, q, if q.is_empty() { 4 } else { 6 });
            for p in &mut matched {
                let frec = boosts
                    .get(&format!("ide:{}:{}", p.ide, p.path))
                    .copied()
                    .unwrap_or(0);
                p.score += frec + 15;
            }
            matched.sort_by(|a, b| b.score.cmp(&a.score));
            matched
        })
        .unwrap_or_default();

    let bookmarks: Vec<BookmarkEntry> = if q.len() >= 2 {
        state
            .bookmarks_cache
            .lock()
            .map(|cache| {
                let mut matched = search_bookmarks(&cache, q, 6);
                for b in &mut matched {
                    b.score -= 40;
                }
                matched
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let windows: Vec<WindowEntry> = if q.len() >= 2 {
        let mut matched = search_open_windows(q, 5);
        for w in &mut matched {
            w.score -= 20;
        }
        matched
    } else {
        Vec::new()
    };

    let files: Vec<FileEntry> = if q.is_empty() {
        Vec::new()
    } else {
        let mut matched = state.file_index.search(q, 10);
        for f in &mut matched {
            let frec = boosts.get(&format!("file:{}", f.path)).copied().unwrap_or(0);
            f.score += frec - 30;
        }
        matched.sort_by(|a, b| b.score.cmp(&a.score));
        matched
    };

    Ok(LauncherSearchResult {
        utilities,
        ports,
        snippets,
        scripts,
        apps,
        projects,
        ide_projects,
        bookmarks,
        windows,
        system_commands,
        timer_spec,
        files,
        web_match,
        indexed_files,
        indexing_files,
        active_file_dialog,
    })
}

#[tauri::command]
fn list_scripts(state: State<'_, AppState>) -> Result<Vec<ScriptCommand>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_scripts().map_err(|e| e.to_string())
}

#[tauri::command]
fn upsert_script(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpsertScriptInput,
) -> Result<ScriptCommand, String> {
    let sc = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.upsert_script(input).map_err(|e| e.to_string())?
    };
    schedule_debounced_auto_sync(&app);
    Ok(sc)
}

#[tauri::command]
fn delete_script(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.delete_script(id).map_err(|e| e.to_string())?;
    }
    schedule_debounced_auto_sync(&app);
    Ok(())
}

#[tauri::command]
async fn execute_script(
    state: State<'_, AppState>,
    id: i64,
    args: Option<String>,
    query: Option<String>,
) -> Result<ScriptRunResult, String> {
    let sc = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let _ = db.record_launch(&format!("script:{id}"), query.as_deref());
        db.get_script(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "脚本命令不存在".to_string())?
    };

    let final_script = match args.as_deref() {
        Some(a) if !a.trim().is_empty() => substitute_script_args(&sc.script, a),
        _ => sc.script.clone(),
    };

    tauri::async_runtime::spawn_blocking(move || {
        run_script_command(&sc.shell, &final_script, sc.working_dir.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn refresh_launcher_index(state: State<'_, AppState>) -> Result<(usize, usize), String> {
    let apps = scan_installed_apps();
    let roots = state
        .settings
        .lock()
        .map(|s| s.workspace_roots.clone())
        .unwrap_or_default();
    let projects = scan_git_projects(&roots);
    let ide_projects = scan_ide_recent_projects();
    let bookmarks = scan_browser_bookmarks();
    state
        .file_index
        .start_background_scan(roots, Some(state.file_cache_path.clone()));
    let counts = (apps.len(), projects.len() + ide_projects.len());
    if let Ok(mut ac) = state.apps_cache.lock() {
        *ac = apps;
    }
    if let Ok(mut pc) = state.projects_cache.lock() {
        *pc = projects;
    }
    if let Ok(mut ic) = state.ide_projects_cache.lock() {
        *ic = ide_projects;
    }
    if let Ok(mut bc) = state.bookmarks_cache.lock() {
        *bc = bookmarks;
    }
    Ok(counts)
}

#[tauri::command]
fn launch_app(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    query: Option<String>,
) -> Result<(), String> {
    if let Ok(db) = state.db.lock() {
        let _ = db.record_launch(&format!("app:{path}"), query.as_deref());
    }
    launch_path(&path).map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
fn launch_app_as_admin(app: AppHandle, path: String) -> Result<(), String> {
    launch_as_admin(&path).map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
fn open_in_terminal(app: AppHandle, path: String) -> Result<(), String> {
    open_path_in_terminal(&path).map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
fn open_in_vscode(app: AppHandle, path: String) -> Result<(), String> {
    open_project_with(&path, "vscode").map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
fn open_file_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    reveal: bool,
    query: Option<String>,
) -> Result<(), String> {
    if let Ok(db) = state.db.lock() {
        let _ = db.record_launch(&format!("file:{path}"), query.as_deref());
    }
    if reveal {
        reveal_in_explorer(path)?;
    } else {
        launch_path(&path).map_err(|e| e.to_string())?;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
fn open_git_project(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    tool: String,
    query: Option<String>,
) -> Result<(), String> {
    if let Ok(db) = state.db.lock() {
        let _ = db.record_launch(&format!("proj:{path}"), query.as_deref());
    }
    open_project_with(&path, &tool).map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
fn list_ports(filter: Option<String>) -> Result<Vec<PortInfo>, String> {
    list_listening_ports(filter.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn kill_port_process(pid: u32) -> Result<String, String> {
    kill_process_by_pid(pid).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_snippets(state: State<'_, AppState>, query: Option<String>) -> Result<Vec<Snippet>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_snippets(query.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn upsert_snippet(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpsertSnippetInput,
) -> Result<Snippet, String> {
    let snip = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.upsert_snippet(input).map_err(|e| e.to_string())?
    };
    sync_expander_config(&state.db, &state.settings, &state.expander_config);
    schedule_debounced_auto_sync(&app);
    Ok(snip)
}

#[tauri::command]
fn delete_snippet(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.delete_snippet(id).map_err(|e| e.to_string())?;
    }
    sync_expander_config(&state.db, &state.settings, &state.expander_config);
    schedule_debounced_auto_sync(&app);
    Ok(())
}

#[tauri::command]
fn paste_snippet(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    auto_paste: bool,
) -> Result<String, String> {
    let snippet = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let all = db.list_snippets(None).map_err(|e| e.to_string())?;
        let found = all
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| "片段不存在".to_string())?;
        let _ = db.increment_snippet_usage(id);
        found
    };

    let current_clip = match read_system_clipboard() {
        Ok(Some(CapturedClipboard::Text(t))) => Some(t),
        _ => None,
    };
    let expanded = expand_snippet_template(&snippet.body, current_clip.as_deref())
        .replace("{{cursor}}", "");
    let hash = sha256_hex(expanded.as_bytes());
    if let Ok(mut guard) = state.ignore_hash.lock() {
        *guard = Some(hash);
    }
    write_text_to_clipboard(&expanded).map_err(|e| e.to_string())?;

    if auto_paste {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(80));
            let _ = simulate_paste();
        });
    }
    Ok(expanded)
}

// ---- Module B: Media Box & Offline OCR ----

#[tauri::command]
fn inspect_media_file(path: String) -> Result<ImageMetadata, String> {
    inspect_image(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn load_clipboard_image_for_media(state: State<'_, AppState>) -> Result<ImageMetadata, String> {
    match read_system_clipboard().map_err(|e| e.to_string())? {
        Some(CapturedClipboard::Image { png_bytes, .. }) => {
            let hash = sha256_hex(&png_bytes);
            std::fs::create_dir_all(&state.images_dir).map_err(|e| e.to_string())?;
            let path = state.images_dir.join(format!("clip_{}.png", &hash[..16]));
            std::fs::write(&path, &png_bytes).map_err(|e| e.to_string())?;
            inspect_image(&path).map_err(|e| e.to_string())
        }
        _ => Err("当前系统剪贴板中没有图片，请先截图或复制图片".to_string()),
    }
}

#[tauri::command]
fn process_media_file(
    state: State<'_, AppState>,
    req: MediaProcessRequest,
    copy_to_clipboard: bool,
) -> Result<MediaProcessResult, String> {
    let result = process_image(&req).map_err(|e| e.to_string())?;
    if copy_to_clipboard {
        if let Ok(bytes) = std::fs::read(&result.output_path) {
            let hash = sha256_hex(&bytes);
            if let Ok(mut guard) = state.ignore_hash.lock() {
                *guard = Some(hash);
            }
        }
        let _ = write_image_file_to_clipboard(&result.output_path);
    }
    Ok(result)
}

#[tauri::command]
fn pick_image_files() -> Vec<String> {
    rfd::FileDialog::new()
        .set_title("选择要处理的图片（支持多选）")
        .add_filter("图片文件", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
        .pick_files()
        .map(|paths| {
            paths
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
fn process_media_batch(
    state: State<'_, AppState>,
    paths: Vec<String>,
    action: MediaAction,
    quality: Option<u8>,
    max_dimension: Option<u32>,
    copy_last_to_clipboard: bool,
) -> Result<Vec<MediaProcessResult>, String> {
    let mut results = Vec::with_capacity(paths.len());
    for input_path in paths {
        let res = process_image(&MediaProcessRequest {
            input_path,
            action,
            quality,
            max_dimension,
        })
        .map_err(|e| e.to_string())?;
        results.push(res);
    }
    if copy_last_to_clipboard {
        if let Some(last) = results.last() {
            if let Ok(bytes) = std::fs::read(&last.output_path) {
                let hash = sha256_hex(&bytes);
                if let Ok(mut guard) = state.ignore_hash.lock() {
                    *guard = Some(hash);
                }
            }
            let _ = write_image_file_to_clipboard(&last.output_path);
        }
    }
    Ok(results)
}

async fn run_screenshot_ocr_flow(app: AppHandle, images_dir: PathBuf) -> Result<ScreenshotOcrResponse, String> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }

    let app_clone = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let before_hash = match read_system_clipboard() {
            Ok(Some(CapturedClipboard::Image { png_bytes, .. })) => Some(sha256_hex(&png_bytes)),
            _ => None,
        };

        let _ = launch_path("ms-screenclip:");

        let deadline = std::time::Instant::now() + Duration::from_secs(25);
        while std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(300));
            if let Ok(Some(CapturedClipboard::Image { png_bytes, .. })) = read_system_clipboard() {
                let h = sha256_hex(&png_bytes);
                if before_hash.as_deref() != Some(h.as_str()) {
                    std::fs::create_dir_all(&images_dir).map_err(|e| e.to_string())?;
                    let path = images_dir.join(format!("snip_{}.png", &h[..16]));
                    std::fs::write(&path, &png_bytes).map_err(|e| e.to_string())?;
                    let image = inspect_image(&path).map_err(|e| e.to_string())?;
                    let ocr = run_offline_ocr(&path).map_err(|e| e.to_string())?;
                    return Ok(ScreenshotOcrResponse { image, ocr });
                }
            }
        }
        Err("等待截图超时（25 秒内未检测到新剪贴板图片）".to_string())
    })
    .await
    .map_err(|e| e.to_string())?;

    show_main_window(&app_clone, Some("media"));
    if let Ok(ref ok_res) = res {
        let _ = app_clone.emit("flint://ocr-result", ok_res);
    }
    res
}

#[tauri::command]
async fn screenshot_and_ocr(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ScreenshotOcrResponse, String> {
    run_screenshot_ocr_flow(app, state.images_dir.clone()).await
}

#[tauri::command]
fn ocr_media_file(path: String) -> Result<OcrResult, String> {
    run_offline_ocr(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_in_explorer(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .args(["/select,", &path])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        if let Some(parent) = Path::new(&path).parent() {
            let _ = launch_path(&parent.to_string_lossy());
        }
    }
    Ok(())
}

// ---- Tray & Global Shortcuts ----

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_launcher = MenuItem::with_id(app, "open_launcher", "打开主面板 (Alt+Space)", true, None::<&str>)?;
    let open_clipboard = MenuItem::with_id(app, "open_clipboard", "剪贴板历史 (Alt+V)", true, None::<&str>)?;
    let open_media = MenuItem::with_id(app, "open_media", "媒体处理盒 (Alt+D)", true, None::<&str>)?;
    let run_ocr = MenuItem::with_id(app, "run_ocr", "一键截屏 OCR (Alt+O)", true, None::<&str>)?;
    let open_settings = MenuItem::with_id(app, "open_settings", "设置 (Ctrl+,)", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出 Flint", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[&open_launcher, &open_clipboard, &open_media, &run_ocr, &open_settings, &sep, &quit],
    )?;

    let mut builder = TrayIconBuilder::with_id("flint-tray")
        .menu(&menu)
        .tooltip("Flint v0.3.0 — Alt+Space 唤出")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open_launcher" => show_main_window(app, Some("launcher")),
            "open_clipboard" => show_main_window(app, Some("clipboard")),
            "open_media" => show_main_window(app, Some("media")),
            "run_ocr" => {
                let app_h = app.clone();
                let dir = app.state::<AppState>().images_dir.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = run_screenshot_ocr_flow(app_h, dir).await;
                });
            }
            "open_settings" => show_main_window(app, Some("settings")),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_or_switch_window(tray.app_handle(), "toggle");
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

fn apply_shortcuts(app: &AppHandle, cfg: &ShortcutConfig) -> Vec<String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut conflicts = Vec::new();

    let entries = [
        ("启动器", cfg.launcher.trim(), "launcher"),
        ("剪贴板", cfg.clipboard.trim(), "clipboard"),
        ("媒体盒", cfg.media.trim(), "media"),
        ("截屏 OCR", cfg.screenshot_ocr.trim(), "screenshot_ocr"),
        ("对话框跳转", cfg.quick_switch.trim(), "quick_switch"),
        ("顺序粘贴栈", cfg.paste_stack.trim(), "paste_stack"),
    ];

    for (label, raw, action) in entries {
        if raw.is_empty() {
            continue;
        }
        match raw.parse::<Shortcut>() {
            Ok(shortcut) => {
                let action_str = action.to_string();
                let res = gs.on_shortcut(shortcut, move |app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        match action_str.as_str() {
                            "launcher" => toggle_or_switch_window(app, "launcher"),
                            "clipboard" | "media" => show_main_window(app, Some(&action_str)),
                            "screenshot_ocr" => {
                                let app_h = app.clone();
                                let dir = app.state::<AppState>().images_dir.clone();
                                tauri::async_runtime::spawn(async move {
                                    let _ = run_screenshot_ocr_flow(app_h, dir).await;
                                });
                            }
                            "quick_switch" => handle_quick_switch_hotkey(app),
                            "paste_stack" => {
                                let _ = pop_and_paste_stack_internal(app);
                            }
                            _ => {}
                        }
                    }
                });
                if let Err(e) = res {
                    conflicts.push(format!("{label} ({raw}) 注册失败或已被占用: {e}"));
                }
            }
            Err(_) => {
                conflicts.push(format!("{label} 快捷键格式无效: {raw}"));
            }
        }
    }

    conflicts
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app, None);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--silent"]),
        ))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let (data_dir, portable_mode) = resolve_data_dir(app)?;
            let db_path = data_dir.join("flint.db");
            let images_dir = data_dir.join("images");
            let file_cache_path = data_dir.join("file_index.cache");
            std::fs::create_dir_all(&images_dir)?;

            let db = FlintDb::open(&db_path)?;
            let autostart = app.autolaunch().is_enabled().unwrap_or(false);
            let initial_settings = load_settings_from_db(&db, portable_mode, autostart);
            let initial_apps = scan_installed_apps();
            let initial_projects = scan_git_projects(&initial_settings.workspace_roots);
            let initial_ide_projects = scan_ide_recent_projects();
            let initial_bookmarks = scan_browser_bookmarks();

            let file_index = Arc::new(FileIndex::new());
            let _ = file_index.load_snapshot(&file_cache_path);
            file_index.start_background_scan(
                initial_settings.workspace_roots.clone(),
                Some(file_cache_path.clone()),
            );
            file_index.start_live_watcher(initial_settings.workspace_roots.clone());

            let initial_shortcuts = initial_settings.shortcuts.clone();
            let conflicts = apply_shortcuts(app.handle(), &initial_shortcuts);

            let db_arc = Arc::new(Mutex::new(db));
            let settings_arc = Arc::new(Mutex::new(initial_settings));
            let ignore_hash = Arc::new(Mutex::new(None));
            let paste_stack = Arc::new(Mutex::new(PasteStackState::default()));
            let expander_config = Arc::new(RwLock::new(ExpanderConfig::default()));
            sync_expander_config(&db_arc, &settings_arc, &expander_config);

            app.manage(AppState {
                db: Arc::clone(&db_arc),
                settings: Arc::clone(&settings_arc),
                ignore_hash: Arc::clone(&ignore_hash),
                images_dir: images_dir.clone(),
                file_cache_path,
                portable_mode,
                apps_cache: Mutex::new(initial_apps),
                projects_cache: Mutex::new(initial_projects),
                ide_projects_cache: Mutex::new(initial_ide_projects),
                bookmarks_cache: Mutex::new(initial_bookmarks),
                file_index,
                icon_cache: Mutex::new(HashMap::new()),
                shortcut_conflicts: Mutex::new(conflicts),
                last_dialog_hwnd: Arc::new(Mutex::new(None)),
                paste_stack: Arc::clone(&paste_stack),
                active_timer: Arc::new(Mutex::new(None)),
                timer_seq: Arc::new(AtomicU64::new(0)),
                expander_config: Arc::clone(&expander_config),
                auto_sync_seq: Arc::new(AtomicU64::new(0)),
            });

            spawn_clipboard_watcher(
                app.handle().clone(),
                Arc::clone(&db_arc),
                Arc::clone(&settings_arc),
                Arc::clone(&ignore_hash),
                Arc::clone(&paste_stack),
                images_dir,
            );

            // Start Direction B Global Text Expander hook (respects settings & password manager ignore list)
            let db_for_exp = Arc::clone(&db_arc);
            start_text_expander(
                expander_config,
                ignore_hash,
                Arc::new(move |snip_id, _kw| {
                    if let Ok(d) = db_for_exp.lock() {
                        let _ = d.increment_snippet_usage(snip_id);
                    }
                }),
            );

            setup_tray(app.handle())?;

            if let Some(window) = app.get_webview_window("main") {
                if std::env::args().any(|a| a == "--silent") {
                    let _ = window.hide();
                } else {
                    position_window_on_active_monitor(&window);
                }

                let no_auto_hide = std::env::args().any(|a| a == "--no-auto-hide");
                if !no_auto_hide {
                    let win_clone = window.clone();
                    window.on_window_event(move |event| {
                        if let WindowEvent::Focused(false) = event {
                            let _ = win_clone.hide();
                        }
                    });
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_status,
            hide_window,
            get_settings,
            save_settings,
            set_privacy_mask,
            export_backup_file,
            import_backup_file,
            webdav_push_sync,
            webdav_pull_sync,
            list_clipboard,
            set_clipboard_tag,
            list_clipboard_tags,
            toggle_pin_clipboard,
            delete_clipboard,
            clear_unpinned_clipboard,
            get_paste_stack,
            toggle_paste_stack_recording,
            push_to_paste_stack,
            remove_from_paste_stack,
            clear_paste_stack,
            pop_paste_stack_and_paste,
            save_clipboard_image_as,
            paste_clipboard_item,
            copy_text,
            redact_preview,
            detect_transforms,
            apply_transform,
            generate_uuid,
            current_timestamp,
            generate_strong_password,
            get_local_ip,
            open_url,
            open_ide_workspace,
            run_window_action,
            run_system_command,
            start_countdown_timer,
            cancel_countdown_timer,
            jump_to_file_dialog,
            get_script_presets,
            launcher_query,
            refresh_launcher_index,
            launch_app,
            launch_app_as_admin,
            open_in_terminal,
            open_in_vscode,
            open_file_entry,
            open_git_project,
            list_ports,
            kill_port_process,
            list_snippets,
            upsert_snippet,
            delete_snippet,
            paste_snippet,
            list_scripts,
            upsert_script,
            delete_script,
            execute_script,
            inspect_media_file,
            load_clipboard_image_for_media,
            pick_image_files,
            process_media_file,
            process_media_batch,
            screenshot_and_ocr,
            ocr_media_file,
            reveal_in_explorer
        ])
        .run(tauri::generate_context!())
        .expect("error while running Flint");
}
