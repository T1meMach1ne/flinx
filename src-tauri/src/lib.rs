mod crypto_sync;
mod file_actions;
mod image_cache;
#[cfg(windows)]
mod quick_actions;
#[cfg(target_os = "macos")]
mod macos;
mod updater;
mod clipboard_cmds;
mod launcher_cmds;
mod sync_cmds;
use clipboard_cmds::*;
use launcher_cmds::*;
use sync_cmds::*;
#[cfg(not(target_os = "macos"))]
use flinx_clipboard::{get_foreground_app_name, simulate_paste};
use image_cache::{
    inspect_image, ImageCache, ImageCacheCleanupResult, ImageCacheStats, ImageMetadata,
};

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
    execute_script_filter, execute_system_command, expand_snippet_template, extract_file_icon_data_url,
    generate_password, generate_uuid_v4, get_foreground_hwnd_and_class, grep_in_roots, is_file_dialog_hwnd,
    jump_file_dialog_to_path, kill_process_by_pid, launch_as_admin, launch_path,
    list_listening_ports, list_open_explorer_folders, list_processes,
    scaffold_sample_plugin, scan_local_plugins, smart_match,
    local_ip_address, match_web_search_keyword, open_ide_project, open_path_in_terminal,
    open_project_with, parse_timer_query, perform_window_action, preview_file, run_script_command,
    scan_browser_bookmarks, scan_git_projects, scan_ide_recent_projects, scan_installed_apps,
    script_expects_args, script_presets, search_bookmarks, search_ide_projects,
    search_open_windows, search_system_commands, search_with_everything, substitute_script_args,
    AppEntry, BookmarkEntry, FileEntry, FileIndex, FilePreview, GitProject, GrepMatch, IdeProject,
    LocalPlugin, LocalPluginsScanResult, ParsedTimerSpec, PortInfo, ProcessEntry, QuickUtilityResult, ScriptFilterResult,
    ScriptPreset, ScriptRunResult,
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

fn default_image_cache_max_mb() -> usize {
    200
}

pub(crate) fn image_cache_max_bytes(max_mb: usize) -> u64 {
    (max_mb.clamp(20, 4096) as u64) * 1024 * 1024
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
    #[serde(default = "default_image_cache_max_mb")]
    pub image_cache_max_mb: usize,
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
    #[serde(default)]
    pub everything_enabled: bool,
    #[serde(default)]
    pub everything_cli_path: String,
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
            image_cache_max_mb: default_image_cache_max_mb(),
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
            everything_enabled: false,
            everything_cli_path: String::new(),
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

#[derive(Debug, Clone)]
pub(crate) struct CachedPlugin {
    pub plugin: LocalPlugin,
    pub pinyin_full: String,
    pub pinyin_initials: String,
}

#[derive(Debug, Clone)]
pub(crate) struct CachedScript {
    pub script: ScriptCommand,
    pub pinyin_full: String,
    pub pinyin_initials: String,
    pub live_query: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct CachedSnippet {
    pub snippet: Snippet,
    pub pinyin_full: String,
    pub pinyin_initials: String,
    pub lower_body: String,
}

struct AppState {
    db: Arc<Mutex<FlinxDb>>,
    settings: Arc<Mutex<FlinxSettings>>,
    ignore_hash: Arc<Mutex<Option<String>>>,
    images_dir: Arc<ImageCache>,
    file_cache_path: PathBuf,
    pub plugins_dir: PathBuf,
    portable_mode: bool,
    apps_cache: Mutex<Vec<AppEntry>>,
    projects_cache: Mutex<Vec<GitProject>>,
    ide_projects_cache: Mutex<Vec<IdeProject>>,
    bookmarks_cache: Mutex<Vec<BookmarkEntry>>,
    plugins_cache: RwLock<Vec<CachedPlugin>>,
    scripts_cache: RwLock<Vec<CachedScript>>,
    snippets_cache: RwLock<Vec<CachedSnippet>>,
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

fn build_cached_plugins(plugins: &[LocalPlugin]) -> Vec<CachedPlugin> {
    plugins
        .iter()
        .cloned()
        .map(|plugin| {
            let (pinyin_full, pinyin_initials) = compute_pinyin(&plugin.title);
            CachedPlugin {
                plugin,
                pinyin_full,
                pinyin_initials,
            }
        })
        .collect()
}

fn build_cached_scripts(scripts: Vec<ScriptCommand>) -> Vec<CachedScript> {
    scripts
        .into_iter()
        .map(|script| {
            let (pinyin_full, pinyin_initials) = compute_pinyin(&script.title);
            let live_query = script_expects_args(&script.script);
            CachedScript {
                script,
                pinyin_full,
                pinyin_initials,
                live_query,
            }
        })
        .collect()
}

fn build_cached_snippets(snippets: Vec<Snippet>) -> Vec<CachedSnippet> {
    snippets
        .into_iter()
        .map(|snippet| {
            let (pinyin_full, pinyin_initials) = compute_pinyin(&snippet.title);
            let lower_body = snippet.body.to_lowercase();
            CachedSnippet {
                snippet,
                pinyin_full,
                pinyin_initials,
                lower_body,
            }
        })
        .collect()
}

impl AppState {
    pub(crate) fn refresh_plugins_cache(&self) -> LocalPluginsScanResult {
        let scan = scan_local_plugins(&self.plugins_dir);
        let cached = build_cached_plugins(&scan.plugins);
        if let Ok(mut guard) = self.plugins_cache.write() {
            *guard = cached;
        }
        scan
    }

    pub(crate) fn find_cached_plugin(&self, plugin_id: &str) -> Option<LocalPlugin> {
        if let Ok(guard) = self.plugins_cache.read() {
            if let Some(found) = guard.iter().find(|p| p.plugin.id == plugin_id) {
                return Some(found.plugin.clone());
            }
        }
        self.refresh_plugins_cache()
            .plugins
            .into_iter()
            .find(|p| p.id == plugin_id)
    }

    pub(crate) fn refresh_scripts_cache(&self) {
        let raw = self
            .db
            .lock()
            .ok()
            .and_then(|db| db.list_scripts().ok())
            .unwrap_or_default();
        let cached = build_cached_scripts(raw);
        if let Ok(mut guard) = self.scripts_cache.write() {
            *guard = cached;
        }
    }

    pub(crate) fn refresh_snippets_cache(&self) {
        let raw = self
            .db
            .lock()
            .ok()
            .and_then(|db| db.list_snippets(None).ok())
            .unwrap_or_default();
        let cached = build_cached_snippets(raw);
        if let Ok(mut guard) = self.snippets_cache.write() {
            *guard = cached;
        }
    }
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
    source: String,
    plugin_id: Option<String>,
    live_query: bool,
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
    grep_matches: Vec<GrepMatch>,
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
    let mut cfg = FlinxSettings {
        portable_mode,
        autostart,
        ..FlinxSettings::default()
    };

    if let Ok(all) = db.get_all_settings() {
        if let Some(v) = all.get("max_history").and_then(|s| s.parse::<usize>().ok()) {
            cfg.max_history = v.clamp(20, 5000);
        }
        if let Some(v) = all
            .get("image_cache_max_mb")
            .and_then(|s| s.parse::<usize>().ok())
        {
            cfg.image_cache_max_mb = v.clamp(20, 4096);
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
        if let Some(v) = all.get("everything_enabled") {
            cfg.everything_enabled = v == "1" || v == "true";
        }
        if let Some(v) = all.get("everything_cli_path") {
            cfg.everything_cli_path = v.trim().to_string();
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
            let (max_history, image_cache_max_mb, ignored) = if let Ok(cfg) = settings.lock() {
                (
                    cfg.max_history,
                    cfg.image_cache_max_mb,
                    cfg.ignored_apps.clone(),
                )
            } else {
                (500, default_image_cache_max_mb(), Vec::new())
            };

            if let Some(ref app_name) = source_app {
                let lower = app_name.to_lowercase();
                if ignored.iter().any(|ig| ig.to_lowercase() == lower) {
                    continue;
                }
            }

            if let Ok(db_guard) = db.lock() {
                let is_image = image_bytes.is_some();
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
                if is_image {
                    images_dir.enforce_limit(&db_guard, image_cache_max_bytes(image_cache_max_mb));
                } else {
                    images_dir.collect(&db_guard);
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
    next.image_cache_max_mb = next.image_cache_max_mb.clamp(20, 4096);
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
        db.set_setting("image_cache_max_mb", &next.image_cache_max_mb.to_string())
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
        db.set_setting(
            "everything_enabled",
            if next.everything_enabled { "1" } else { "0" },
        )
        .map_err(|e| e.to_string())?;
        db.set_setting("everything_cli_path", next.everything_cli_path.trim())
            .map_err(|e| e.to_string())?;
        *current = next.clone();
        drop(current);
        state
            .images_dir
            .enforce_limit(&db, image_cache_max_bytes(next.image_cache_max_mb));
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
            let plugins_dir = data_dir.join("plugins");
            std::fs::create_dir_all(&images_dir)?;

            let db = FlinxDb::open(&db_path)?;
            let images_dir = Arc::new(ImageCache::new(images_dir));
            let autostart = app.autolaunch().is_enabled().unwrap_or(false);
            let initial_settings = load_settings_from_db(&db, portable_mode, autostart);
            images_dir.enforce_limit(
                &db,
                image_cache_max_bytes(initial_settings.image_cache_max_mb),
            );
            let initial_apps = scan_installed_apps();
            let initial_projects = scan_git_projects(&initial_settings.workspace_roots);
            let initial_ide_projects = scan_ide_recent_projects();
            let initial_bookmarks = scan_browser_bookmarks();
            let initial_plugins = build_cached_plugins(&scan_local_plugins(&plugins_dir).plugins);
            let initial_scripts = build_cached_scripts(db.list_scripts().unwrap_or_default());
            let initial_snippets = build_cached_snippets(db.list_snippets(None).unwrap_or_default());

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
                plugins_dir,
                portable_mode,
                apps_cache: Mutex::new(initial_apps),
                projects_cache: Mutex::new(initial_projects),
                ide_projects_cache: Mutex::new(initial_ide_projects),
                bookmarks_cache: Mutex::new(initial_bookmarks),
                plugins_cache: RwLock::new(initial_plugins),
                scripts_cache: RwLock::new(initial_scripts),
                snippets_cache: RwLock::new(initial_snippets),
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
            get_image_cache_stats,
            cleanup_image_cache,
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
            run_script_filter,
            run_plugin_script,
            run_plugin_script_filter,
            list_local_plugins,
            create_sample_plugin,
            open_plugins_dir,
            inspect_clipboard_image,
            #[cfg(windows)]
            quick_actions::recognize_image,
            #[cfg(windows)]
            quick_actions::capture_screen_quick_action,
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
