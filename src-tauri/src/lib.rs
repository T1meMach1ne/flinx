mod crypto_sync;
mod file_actions;
mod image_cache;
#[cfg(windows)]
mod quick_actions;
#[cfg(target_os = "macos")]
mod macos;
mod updater;
#[cfg(not(target_os = "macos"))]
use flinx_clipboard::{get_foreground_app_name, simulate_paste};
use image_cache::{inspect_image, ImageCache, ImageMetadata};

use base64::Engine;
use chrono::Utc;
use crypto_sync::{decode_sync_payload, encode_sync_payload};
use flinx_clipboard::{
    classify_text, detect_available_transforms, make_preview,
    read_system_clipboard, redact_with_custom_rules, sha256_hex,
    start_text_expander, transform_text, write_image_file_to_clipboard, write_text_to_clipboard,
    CapturedClipboard, CustomRedactRule, ExpanderConfig, ExpanderEntry, RedactResult,
    TransformAction, TransformOption,
};
use flinx_db::{
    ClipboardItem, DbStats, FlinxDb, ScriptCommand, Snippet, SyncImportSummary, UpsertScriptInput,
    UpsertSnippetInput,
};
use flinx_launcher::{
    compute_pinyin, current_unix_timestamp, default_web_search_engines, evaluate_inline_query,
    execute_system_command, expand_snippet_template, extract_file_icon_data_url,
    generate_password, generate_uuid_v4, get_foreground_hwnd_and_class, is_file_dialog_hwnd,
    jump_file_dialog_to_path, kill_process_by_pid, launch_as_admin, launch_path,
    list_listening_ports, list_open_explorer_folders, list_processes, smart_match,
    local_ip_address, match_web_search_keyword, open_ide_project, open_path_in_terminal,
    open_project_with, parse_timer_query, perform_window_action, preview_file, run_script_command,
    scan_browser_bookmarks, scan_git_projects, scan_ide_recent_projects, scan_installed_apps,
    script_expects_args, script_presets, search_bookmarks, search_ide_projects,
    search_open_windows, search_system_commands, substitute_script_args,
    AppEntry, BookmarkEntry, FileEntry, FileIndex, FilePreview, GitProject, IdeProject,
    ParsedTimerSpec, PortInfo, ProcessEntry, QuickUtilityResult, ScriptPreset, ScriptRunResult,
    SystemCommandEntry, WebSearchEngine, WebSearchMatch, WindowEntry,
};
#[cfg(not(target_os = "macos"))]
use flinx_launcher::show_windows_notification;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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

fn default_quick_switch_shortcut() -> String {
    "Ctrl+G".to_string()
}

fn default_selection_shortcut() -> String {
    "Alt+Shift+A".into()
}

fn default_ocr_shortcut() -> String {
    "Alt+Shift+O".into()
}

fn default_qr_shortcut() -> String {
    "Alt+Shift+Q".into()
}

fn default_paste_stack_shortcut() -> String {
    if cfg!(target_os = "macos") { "Command+Shift+B" } else { "Alt+Shift+V" }.into()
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
    #[serde(default = "default_quick_switch_shortcut")]
    pub quick_switch: String,
    #[serde(default = "default_paste_stack_shortcut")]
    pub paste_stack: String,
    #[serde(default = "default_selection_shortcut")]
    pub selection: String,
    #[serde(default = "default_ocr_shortcut")]
    pub ocr: String,
    #[serde(default = "default_qr_shortcut")]
    pub qr: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            launcher: if cfg!(target_os = "macos") { "Command+Shift+Space" } else { "Alt+Space" }.into(),
            clipboard: if cfg!(target_os = "macos") { "Command+Shift+V" } else { "Alt+V" }.into(),
            quick_switch: default_quick_switch_shortcut(),
            paste_stack: default_paste_stack_shortcut(),
            selection: default_selection_shortcut(),
            ocr: default_ocr_shortcut(),
            qr: default_qr_shortcut(),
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
pub struct FlinxSettings {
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
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub update_mirror: String,
}

fn default_theme() -> String {
    "dark".to_string()
}

impl Default for FlinxSettings {
    fn default() -> Self {
        let mut default_roots = Vec::new();
        #[cfg(target_os = "macos")]
        if let Some(home) = std::env::var_os("HOME") {
            for sub in ["Projects", "Developer"] {
                let path = Path::new(&home).join(sub);
                if path.is_dir() {
                    default_roots.push(path.to_string_lossy().into_owned());
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        for candidate in [r"D:\JavaProject", r"C:\Projects", r"D:\Projects"] {
            if Path::new(candidate).is_dir() {
                default_roots.push(candidate.to_string());
            }
        }
        Self {
            max_history: 500,
            ignored_apps: if cfg!(target_os = "macos") {
                ["com.1password.1password", "com.agilebits.onepassword7", "com.bitwarden.desktop",
                 "org.keepassxc.keepassxc", "dev.flinx.desktop"].map(String::from).to_vec()
            } else { vec![
                "1password.exe".to_string(),
                "bitwarden.exe".to_string(),
                "keepass.exe".to_string(),
                "keepassxc.exe".to_string(),
                "lastpass.exe".to_string(),
                "flinx.exe".to_string(),
            ] },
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
            auto_check_updates: true,
            update_mirror: String::new(),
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
    db: Arc<Mutex<FlinxDb>>,
    settings: Arc<Mutex<FlinxSettings>>,
    ignore_hash: Arc<Mutex<Option<String>>>,
    images_dir: Arc<ImageCache>,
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
    latest_update: Mutex<Option<updater::UpdateCheckResult>>,
    update_installing: AtomicBool,
}

#[derive(Debug, Clone, Serialize)]
struct AppStatus {
    version: String,
    db: DbStats,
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
    settings: FlinxSettings,
    shortcut_conflicts: Vec<String>,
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

#[derive(Debug, Clone, Default, Serialize)]
struct LauncherSearchResult {
    utilities: Vec<QuickUtilityResult>,
    ports: Vec<PortInfo>,
    processes: Vec<ProcessEntry>,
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

fn load_settings_from_db(db: &FlinxDb, portable_mode: bool, autostart: bool) -> FlinxSettings {
    let mut cfg = FlinxSettings::default();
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
        if let Some(v) = all.get("auto_check_updates") {
            cfg.auto_check_updates = v == "1" || v == "true";
        }
        if let Some(v) = all.get("update_mirror") {
            cfg.update_mirror = updater::sanitize_mirror_prefix(v);
        }
    }
    cfg
}

fn sync_expander_config(
    db: &Arc<Mutex<FlinxDb>>,
    settings: &Arc<Mutex<FlinxSettings>>,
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

#[cfg(any(test, target_os = "macos"))]
fn bundle_parent(dir: &Path) -> &Path {
    if dir.ends_with("Contents/MacOS") {
        if let Some(bundle) = dir.parent().and_then(Path::parent) {
            if bundle.extension().is_some_and(|ext| ext == "app") {
                return bundle.parent().unwrap_or(dir);
            }
        }
    }
    dir
}

#[test]
fn mac_bundle_portable_location_and_shortcuts() {
    assert_eq!(bundle_parent(Path::new("/USB/Flinx.app/Contents/MacOS")), Path::new("/USB"));
    assert_eq!(bundle_parent(Path::new("/dev/debug")), Path::new("/dev/debug"));
    for key in ["Command+Shift+Space", "Command+Shift+V", "Command+Shift+B"] {
        assert!(key.parse::<Shortcut>().is_ok(), "{key}");
    }
}

fn resolve_data_dir(app: &tauri::App) -> Result<(PathBuf, bool), Box<dyn std::error::Error>> {
    let has_portable_flag = std::env::args().any(|a| a == "--portable");
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));

    if let Some(dir) = exe_dir {
        #[cfg(target_os = "macos")]
        let dir = bundle_parent(&dir);
        if has_portable_flag || dir.join("portable").exists() || dir.join("flinx.portable").exists()
        {
            let data_dir = dir.join("flinx-data");
            std::fs::create_dir_all(&data_dir)?;
            return Ok((data_dir, true));
        }
    }

    let app_data_dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&app_data_dir)?;
    Ok((app_data_dir, false))
}

#[cfg(windows)]
fn style_native_window_frame(window: &tauri::WebviewWindow) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWM_WINDOW_CORNER_PREFERENCE,
    };

    if let Ok(hwnd) = window.hwnd() {
        let hwnd = HWND(hwnd.0);
        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let border_none: u32 = DWMWA_COLOR_NONE;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner as *const DWM_WINDOW_CORNER_PREFERENCE).cast::<c_void>(),
                std::mem::size_of_val(&corner) as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border_none as *const u32).cast::<c_void>(),
                std::mem::size_of_val(&border_none) as u32,
            );
        }
    }
}

#[cfg(not(windows))]
fn style_native_window_frame(_window: &tauri::WebviewWindow) {}

fn position_window_on_active_monitor(window: &tauri::WebviewWindow) {
    if window.is_maximized().unwrap_or(false) {
        return;
    }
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
            let area = monitor.work_area();
            let scale = monitor.scale_factor();
            let current = window.scale_factor().unwrap_or(scale);
            let inner = window.inner_size().unwrap_or(win_size);
            // Keep logical dimensions across displays, allowing for the native frame.
            let fit_axis = |outer: u32, client: u32, available: u32, minimum: f64| {
                let frame = f64::from(outer.saturating_sub(client)) / current;
                let limit = (f64::from(available) / scale - frame).floor().max(1.);
                let min = minimum.min(limit);
                let size = (f64::from(client) / current).clamp(min, limit);
                let spare = available.saturating_sub(((size + frame) * scale).round() as u32);
                (min, size, spare as i32)
            };
            let (min_w, w, dx) = fit_axis(win_size.width, inner.width, area.size.width, 840.);
            let (min_h, h, dy) = fit_axis(win_size.height, inner.height, area.size.height, 560.);
            let _ = window.set_min_size(Some(tauri::LogicalSize::new(min_w, min_h)));
            let x = area.position.x + dx / 2;
            let y = area.position.y + dy / 4;
            let _ = window.set_position(PhysicalPosition::new(x, y));
            let _ = window.set_size(tauri::LogicalSize::new(w, h));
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
    #[cfg(target_os = "macos")]
    macos::remember_target();
    capture_active_file_dialog_if_any(app);
    if let Some(window) = app.get_webview_window("main") {
        position_window_on_active_monitor(&window);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        if let Some(m) = mode {
            let _ = window.emit("flinx://switch-mode", m);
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
    db: Arc<Mutex<FlinxDb>>,
    settings: Arc<Mutex<FlinxSettings>>,
    ignore_hash: Arc<Mutex<Option<String>>>,
    paste_stack: Arc<Mutex<PasteStackState>>,
    images_dir: Arc<ImageCache>,
) {
    std::thread::spawn(move || {
        let mut last_hash = String::new();
        #[cfg(target_os = "macos")]
        let mut previous_change = macos::change();
        loop {
            std::thread::sleep(Duration::from_millis(350));

            #[cfg(target_os = "macos")]
            let source_app = {
                let change = macos::change();
                if change == previous_change { continue; }
                previous_change = change;
                let Some(source) = macos::source() else { continue };
                let Ok(cfg) = settings.lock() else { continue };
                if cfg.ignored_apps.iter().any(|id| id.eq_ignore_ascii_case(&source)) {
                    continue;
                }
                Some(source)
            };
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
                    let p = format!(
                        "图片截图 {width}×{height} ({:.1} KB)",
                        png_bytes.len() as f64 / 1024.0
                    );
                    ("image".to_string(), String::new(), p, h, Some(png_bytes))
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

            #[cfg(target_os = "macos")]
            if macos::change() != previous_change || macos::source() != source_app {
                continue;
            }
            #[cfg(not(target_os = "macos"))]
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

            if let Ok(db_guard) = db.lock() {
                let content = match image_bytes {
                    Some(bytes) => match images_dir.store(&db_guard, "", &bytes) {
                        Ok(path) => path.to_string_lossy().into_owned(),
                        Err(_) => {
                            last_hash.clear();
                            continue;
                        }
                    },
                    None => content,
                };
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
                            if item.kind == "image" {
                                images_dir.retain(Path::new(&item.content));
                            }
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
                    let _ = app.emit("flinx://clipboard-updated", ());
                } else {
                    last_hash.clear();
                }
                images_dir.collect(&db_guard);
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
fn get_settings(app: AppHandle, state: State<'_, AppState>) -> Result<FlinxSettings, String> {
    let mut cfg = state.settings.lock().map_err(|e| e.to_string())?.clone();
    cfg.autostart = app.autolaunch().is_enabled().unwrap_or(cfg.autostart);
    cfg.portable_mode = state.portable_mode;
    Ok(cfg)
}

// These values are owned by the clipboard and sync commands, not the settings draft.
fn merge_runtime_fields(next: &mut FlinxSettings, current: &FlinxSettings) {
    next.privacy_mask = current.privacy_mask;
    next.webdav.last_sync_at = current.webdav.last_sync_at;
    next.webdav.last_sync_status = current.webdav.last_sync_status.clone();
}

#[test]
fn settings_draft_preserves_live_privacy_and_sync_status() {
    let mut current = FlinxSettings::default();
    let mut draft = current.clone();
    current.privacy_mask = true;
    current.webdav.last_sync_at = Some(42);
    current.webdav.last_sync_status = Some("uploaded".into());
    draft.webdav.auto_sync = true;
    draft.theme = "light".into();
    merge_runtime_fields(&mut draft, &current);
    assert!(draft.privacy_mask);
    assert_eq!(draft.webdav.last_sync_at, Some(42));
    assert_eq!(draft.webdav.last_sync_status.as_deref(), Some("uploaded"));
    assert!(draft.webdav.auto_sync);
    assert_eq!(draft.theme, "light");
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut next: FlinxSettings,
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
    next.update_mirror = updater::sanitize_mirror_prefix(&next.update_mirror);

    let autostart = app.autolaunch();
    if next.autostart != autostart.is_enabled().map_err(|e| e.to_string())? {
        if next.autostart { autostart.enable() } else { autostart.disable() }
            .map_err(|e| format!("无法修改开机启动设置: {e}"))?;
    }

    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let mut current = state.settings.lock().map_err(|e| e.to_string())?;
        merge_runtime_fields(&mut next, &current);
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
        db.set_setting(
            "auto_check_updates",
            if next.auto_check_updates { "1" } else { "0" },
        )
        .map_err(|e| e.to_string())?;
        db.set_setting("update_mirror", &next.update_mirror)
            .map_err(|e| e.to_string())?;
        *current = next.clone();
    }

    let conflicts = apply_shortcuts(&app, &next.shortcuts);
    if let Ok(mut cg) = state.shortcut_conflicts.lock() {
        *cg = conflicts.clone();
    }

    let projects = scan_git_projects(&next.workspace_roots);
    if let Ok(mut pcache) = state.projects_cache.lock() {
        *pcache = projects;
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
        Ok(format!("{}/flinx-sync.json", trimmed.trim_end_matches('/')))
    }
}

fn persist_webdav_config_and_status(
    app: &AppHandle,
    submitted: &WebDavConfig,
    status_msg: String,
) {
    let state = app.state::<AppState>();
    let now = Utc::now().timestamp_millis();
    // Use the same lock order as save_settings. A completed request must not
    // restore credentials or re-enable auto upload after the user edited them.
    let Ok(db) = state.db.lock() else {
        return;
    };
    let Ok(mut settings) = state.settings.lock() else {
        return;
    };
    let wd = &mut settings.webdav;
    if wd.url != submitted.url || wd.username != submitted.username {
        return;
    }
    wd.last_sync_at = Some(now);
    wd.last_sync_status = Some(status_msg);
    if let Ok(json) = serde_json::to_string(wd) {
        let _ = db.set_setting("webdav", &json);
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
        persist_webdav_config_and_status(app, &cfg, msg.clone());
        return Err(msg);
    }
    let tag = if encrypted { "AES-256-GCM 密文" } else { "明文 JSON" };
    let msg = format!(
        "已同步上传（{tag} · {} 片段 · {} 脚本 · {} 置顶）",
        bundle.snippets.len(),
        bundle.scripts.len(),
        bundle.pinned_clipboard.len()
    );
    persist_webdav_config_and_status(app, &cfg, msg.clone());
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
        .set_title("导出 Flinx 配置与资产备份")
        .set_file_name("flinx-backup.json")
        .add_filter("Flinx JSON 备份", &["json"])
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
        .set_title("导入 Flinx 备份文件")
        .add_filter("Flinx JSON 备份", &["json"])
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
        persist_webdav_config_and_status(&app, &cfg, msg.clone());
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
        &cfg,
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
    db.delete_clipboard_item(id).map_err(|e| e.to_string())?;
    state.images_dir.collect(&db);
    Ok(())
}

#[tauri::command]
fn clear_unpinned_clipboard(state: State<'_, AppState>) -> Result<usize, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let count = db.clear_unpinned_clipboard().map_err(|e| e.to_string())?;
    state.images_dir.collect(&db);
    Ok(count)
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
    let _ = app.emit("flinx://paste-stack-updated", &snap);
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
        let item = db.get_clipboard_item(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "剪贴板记录不存在".to_string())?;
        if item.kind == "image" {
            state.images_dir.retain(Path::new(&item.content));
        }
        item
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
    let _ = app.emit("flinx://paste-stack-updated", &snap);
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
    let _ = app.emit("flinx://paste-stack-updated", &snap);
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
    let _ = app.emit("flinx://paste-stack-updated", &snap);
    Ok(snap)
}

#[cfg(not(target_os = "macos"))]
fn schedule_paste(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(80));
        let _ = simulate_paste();
    });
}

fn pop_and_paste_stack_internal(app: &AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    #[cfg(target_os = "macos")]
    let target = macos::target()?;
    let mut ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
    let item = ps.items.front().ok_or("粘贴栈为空")?;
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

    #[cfg(target_os = "macos")]
    macos::paste(app, target)?;
    #[cfg(not(target_os = "macos"))]
    schedule_paste(app);
    ps.items.pop_front();
    let snap = PasteStackSnapshot {
        recording: ps.recording,
        items: ps.items.iter().cloned().collect(),
    };
    drop(ps);
    let _ = app.emit("flinx://paste-stack-updated", &snap);
    Ok(format!("已出栈粘贴（剩余 {} 条）", snap.items.len()))
}

#[tauri::command]
fn pop_paste_stack_and_paste(app: AppHandle) -> Result<String, String> {
    pop_and_paste_stack_internal(&app)
}

#[tauri::command]
fn paste_clipboard_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    redact: bool,
    auto_paste: bool,
) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    let target = auto_paste.then(macos::target).transpose()?;
    let item = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let item = db.get_clipboard_item(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "剪贴板记录不存在".to_string())?;
        if item.kind == "image" {
            state.images_dir.retain(Path::new(&item.content));
        }
        item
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
        #[cfg(target_os = "macos")]
        if let Some(pid) = target { macos::paste(&app, pid)?; }
        #[cfg(not(target_os = "macos"))]
        schedule_paste(&app);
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
    #[cfg(target_os = "macos")]
    let target = auto_paste.unwrap_or(false).then(macos::target).transpose()?;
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
        #[cfg(target_os = "macos")]
        if let Some(pid) = target { macos::paste(&app, pid)?; }
        #[cfg(not(target_os = "macos"))]
        schedule_paste(&app);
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

#[tauri::command]
fn tool_clipboard_text() -> Result<String, String> {
    let text = flinx_clipboard::read_clipboard_text().map_err(|_| "剪贴板中没有可读取的文本")?;
    if text.len() > 512 * 1024 {
        return Err("文本超过 512 KiB".into());
    }
    Ok(text)
}

#[tauri::command]
fn copy_qr_image(png: String) -> Result<(), String> {
    use base64::Engine;
    if png.len() > 2 * 1024 * 1024 {
        return Err("二维码图像过大".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(png).map_err(|e| e.to_string())?;
    let reader = image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png);
    let (width, height) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if width != height || width > 2048 {
        return Err("无效二维码尺寸".into());
    }
    let rgba = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?.into_rgba8();
    flinx_clipboard::write_rgba_to_clipboard(rgba).map_err(|e| e.to_string())
}

#[tauri::command]
fn transform_clipboard(
    app: AppHandle,
    state: State<'_, AppState>,
    action: TransformAction,
    auto_paste: bool,
) -> Result<(), String> {
    let Some(CapturedClipboard::Text(input)) = read_system_clipboard().map_err(|e| e.to_string())?
    else {
        return Err("当前剪贴板没有可转换的文本".into());
    };
    let output = transform_text(&input, action).map_err(|e| e.to_string())?;
    copy_text(app, state, output, false, Some(auto_paste)).map(|_| ())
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
    let _ = app.emit("flinx://timer-updated", &Some(timer_state.clone()));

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
        let _ = app_clone.emit("flinx://timer-updated", &Option::<ActiveTimerState>::None);
        #[cfg(target_os = "macos")]
        {
            show_main_window(&app_clone, None);
            let _ = app_clone.emit("flinx://notice", format!("「{label}」时间到！"));
        }
        #[cfg(not(target_os = "macos"))]
        show_windows_notification("Flinx 倒计时结束", &format!("「{label}」时间到！"));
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
    let _ = app.emit("flinx://timer-updated", &Option::<ActiveTimerState>::None);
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
                // No Explorer window open -> open Flinx in file search mode so user picks any folder!
                show_main_window(&app_clone, Some("launcher"));
                if let Some(w) = app_clone.get_webview_window("main") {
                    let _ = w.emit("flinx://prefill-query", "f ");
                }
            });
            return;
        }
    }
    // Not in a file dialog: open Flinx launcher directly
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

    // 1. Dedicated Process Manager mode: `ps`, `ps <query>`, `proc <query>`, `kill <query>`
    if lower == "ps"
        || lower == "proc"
        || lower == "kill"
        || lower.starts_with("ps ")
        || lower.starts_with("proc ")
        || lower.starts_with("kill ")
    {
        let pq = lower
            .strip_prefix("proc")
            .or_else(|| lower.strip_prefix("kill"))
            .or_else(|| lower.strip_prefix("ps"))
            .unwrap_or("")
            .trim();
        let processes = list_processes(if pq.is_empty() { None } else { Some(pq) }, 35);
        return Ok(LauncherSearchResult {
            processes,
            indexed_files,
            indexing_files,
            active_file_dialog,
            ..Default::default()
        });
    }

    // 2. Dedicated Window Switcher mode: `w` / `w <query>` / `win <query>`
    if cfg!(windows) && (lower == "w" || lower == "win" || lower.starts_with("w ") || lower.starts_with("win ")) {
        let wq = lower
            .strip_prefix("win")
            .or_else(|| lower.strip_prefix('w'))
            .unwrap_or("")
            .trim();
        let windows = search_open_windows(wq, 20);
        return Ok(LauncherSearchResult {
            windows,
            indexed_files,
            indexing_files,
            active_file_dialog,
            ..Default::default()
        });
    }

    // 3. Dedicated Browser Bookmarks mode: `bm` / `bm <query>`
    if lower == "bm" || lower.starts_with("bm ") {
        let bq = q.get(2..).unwrap_or("").trim();
        let bookmarks = state
            .bookmarks_cache
            .lock()
            .map(|c| search_bookmarks(&c, bq, 25))
            .unwrap_or_default();
        return Ok(LauncherSearchResult {
            bookmarks,
            indexed_files,
            indexing_files,
            active_file_dialog,
            ..Default::default()
        });
    }

    // 4. Dedicated IDE Recent Projects mode: `p` / `p <query>` / `ide <query>`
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
            ide_projects,
            indexed_files,
            indexing_files,
            active_file_dialog,
            ..Default::default()
        });
    }

    // 5. Dedicated local file search mode: `f <query>`, `file <query>`, or direct path `D:\...`
    let file_only_query = lower
        .strip_prefix("f ")
        .or_else(|| lower.strip_prefix("file "))
        .map(|s| s.trim().to_string());
    let is_path_query = if cfg!(target_os = "macos") {
        q.starts_with('/') || q.starts_with("~/") || q == "~"
    } else {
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
            files,
            indexed_files,
            indexing_files,
            active_file_dialog,
            ..Default::default()
        });
    }

    if is_path_query {
        let files = state.file_index.search(q, 80);
        return Ok(LauncherSearchResult {
            files,
            indexed_files,
            indexing_files,
            active_file_dialog,
            ..Default::default()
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
                let m = smart_match(q, &sc.title, &py_full, &py_init, kw)?;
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
                let m = smart_match(q, &s.title, &py_full, &py_init, kw).or_else(|| {
                    if s.body.to_lowercase().contains(&lower) {
                        Some(flinx_launcher::MatchResult {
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
                        let m = smart_match(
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
                        let m = smart_match(q, &p.name, &p.pinyin_full, &p.pinyin_initials, "")?;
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
        processes: Vec::new(),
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
fn preview_local_file(path: String) -> Result<FilePreview, String> {
    preview_file(&path).map_err(|e| e.to_string())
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
fn kill_port_process(pid: u32, expected_name: String) -> Result<String, String> {
    kill_process_by_pid(pid, &expected_name).map_err(|e| e.to_string())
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
    #[cfg(target_os = "macos")]
    let target = auto_paste.then(macos::target).transpose()?;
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
        #[cfg(target_os = "macos")]
        if let Some(pid) = target { macos::paste(&app, pid)?; }
        #[cfg(not(target_os = "macos"))]
        schedule_paste(&app);
    }
    Ok(expanded)
}

// ---- Clipboard Image Preview & Shell Helpers ----

#[tauri::command]
fn inspect_clipboard_image(
    state: State<'_, AppState>,
    path: String,
) -> Result<ImageMetadata, String> {
    state.images_dir.preview(|| inspect_image(&path))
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
    #[cfg(target_os = "macos")]
    flinx_launcher::mac_open(&["-R"], &path).map_err(|e| e.to_string())?;
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if let Some(parent) = Path::new(&path).parent() {
            let _ = launch_path(&parent.to_string_lossy());
        }
    }
    Ok(())
}

// ---- Auto-Update Commands ----

#[tauri::command]
async fn check_for_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    mirror_override: Option<String>,
) -> Result<updater::UpdateCheckResult, String> {
    let mirror = match mirror_override {
        Some(raw) => updater::sanitize_mirror_prefix(&raw),
        None => state
            .settings
            .lock()
            .map(|s| s.update_mirror.clone())
            .unwrap_or_default(),
    };
    let result = updater::check_for_updates(state.portable_mode, &mirror).await?;
    if let Ok(mut guard) = state.latest_update.lock() {
        *guard = Some(result.clone());
    }
    if result.has_update {
        let _ = app.emit("flinx://update-available", &result);
    }
    Ok(result)
}

#[tauri::command]
fn get_cached_update(
    state: State<'_, AppState>,
) -> Result<Option<updater::UpdateCheckResult>, String> {
    state
        .latest_update
        .lock()
        .map(|g| g.clone())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn download_and_install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    asset: updater::UpdateAssetInfo,
    mirror_override: Option<String>,
) -> Result<updater::UpdateInstallResult, String> {
    if state
        .update_installing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("已有更新正在下载或安装中，请稍候".to_string());
    }

    let mirror = match mirror_override {
        Some(raw) => updater::sanitize_mirror_prefix(&raw),
        None => state
            .settings
            .lock()
            .map(|s| s.update_mirror.clone())
            .unwrap_or_default(),
    };

    let result =
        updater::download_and_install_update(&app, &asset, state.portable_mode, &mirror).await;
    state.update_installing.store(false, Ordering::SeqCst);
    result
}

// ---- Tray & Global Shortcuts ----

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_launcher = MenuItem::with_id(app, "open_launcher", "打开主面板", true, None::<&str>)?;
    let open_clipboard = MenuItem::with_id(app, "open_clipboard", "剪贴板历史", true, None::<&str>)?;
    let open_settings = MenuItem::with_id(app, "open_settings", "设置", true, None::<&str>)?;
    let check_updates = MenuItem::with_id(app, "check_updates", "检查更新", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出 Flinx", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &open_launcher,
            &open_clipboard,
            &open_settings,
            &check_updates,
            &sep,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("flinx-tray")
        .menu(&menu)
        .tooltip("Flinx")
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open_launcher" => show_main_window(app, Some("launcher")),
            "open_clipboard" => show_main_window(app, Some("clipboard")),
            "open_settings" => show_main_window(app, Some("settings")),
            "check_updates" => {
                show_main_window(app, Some("settings"));
                let _ = app.emit("flinx://trigger-update-check", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if cfg!(target_os = "macos") { return; }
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
        #[cfg(windows)]
        ("对话框跳转", cfg.quick_switch.trim(), "quick_switch"),
        ("顺序粘贴栈", cfg.paste_stack.trim(), "paste_stack"),
        #[cfg(windows)]
        ("划词动作", cfg.selection.trim(), "selection"),
        #[cfg(windows)]
        ("截图识别", cfg.ocr.trim(), "ocr"),
        #[cfg(windows)]
        ("二维码识别", cfg.qr.trim(), "qr"),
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
                            "clipboard" => show_main_window(app, Some("clipboard")),
                            #[cfg(windows)]
                            "selection" | "ocr" | "qr" => quick_actions::hotkey(app, action),
                            "quick_switch" => handle_quick_switch_hotkey(app),
                            "paste_stack" => {
                                if let Err(message) = pop_and_paste_stack_internal(app) {
                                show_main_window(app, Some("clipboard"));
                                let _ = app.emit("flinx://notice", message);
                            }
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
            let db_path = data_dir.join("flinx.db");
            let images_dir = data_dir.join("images");
            let file_cache_path = data_dir.join("file_index.cache");
            std::fs::create_dir_all(&images_dir)?;

            let db = FlinxDb::open(&db_path)?;
            let images_dir = Arc::new(ImageCache::new(images_dir));
            images_dir.collect(&db);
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
                latest_update: Mutex::new(None),
                update_installing: AtomicBool::new(false),
            });

            // Background silent update check (non-blocking, delayed 5s after startup)
            let app_for_update = app.handle().clone();
            let settings_for_update = Arc::clone(&settings_arc);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                let (enabled, mirror) = settings_for_update
                    .lock()
                    .map(|s| (s.auto_check_updates, s.update_mirror.clone()))
                    .unwrap_or((false, String::new()));
                if !enabled {
                    return;
                }
                tauri::async_runtime::spawn(async move {
                    if let Ok(result) = updater::check_for_updates(portable_mode, &mirror).await {
                        let st = app_for_update.state::<AppState>();
                        if let Ok(mut guard) = st.latest_update.lock() {
                            *guard = Some(result.clone());
                        }
                        if result.has_update {
                            let _ = app_for_update.emit("flinx://update-available", &result);
                        }
                    }
                });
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
                style_native_window_frame(&window);
                #[cfg(target_os = "macos")]
                {
                    let panel = window.clone();
                    window.on_window_event(move |event| {
                        if let WindowEvent::CloseRequested { api, .. } = event {
                            api.prevent_close();
                            let _ = panel.hide();
                        }
                    });
                }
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
            paste_clipboard_item,
            copy_text,
            redact_preview,
            detect_transforms,
            apply_transform,
            transform_clipboard,
            tool_clipboard_text,
            copy_qr_image,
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
            inspect_clipboard_image,
            #[cfg(windows)]
            quick_actions::recognize_image,
            preview_local_file,
            file_actions::file_action,
            reveal_in_explorer,
            check_for_updates,
            get_cached_update,
            download_and_install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running Flinx");
}
