use base64::Engine;
use flint_clipboard::{
    classify_text, detect_available_transforms, get_foreground_app_name, make_preview,
    read_system_clipboard, redact_with_custom_rules, sha256_hex, simulate_paste, transform_text,
    write_image_file_to_clipboard, write_text_to_clipboard, CapturedClipboard, CustomRedactRule,
    RedactResult, TransformAction, TransformOption,
};
use flint_db::{
    ClipboardItem, DbStats, FlintDb, ScriptCommand, Snippet, SyncBundle, SyncImportSummary,
    UpsertScriptInput, UpsertSnippetInput,
};
use flint_launcher::{
    compute_pinyin, current_unix_timestamp, default_web_search_engines, evaluate_inline_query,
    expand_snippet_template, extract_file_icon_data_url, generate_password, generate_uuid_v4,
    kill_process_by_pid, launch_as_admin, launch_path, list_listening_ports, listary_match,
    local_ip_address, match_web_search_keyword, open_path_in_terminal, open_project_with,
    run_script_command, scan_git_projects, scan_installed_apps, AppEntry, FileEntry, FileIndex,
    GitProject, PortInfo, QuickUtilityResult, ScriptRunResult, WebSearchEngine, WebSearchMatch,
};
use flint_media::{
    capabilities as media_capabilities, inspect_image, process_image, run_offline_ocr,
    ImageMetadata, MediaAction, MediaCapabilities, MediaProcessRequest, MediaProcessResult,
    OcrResult,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, State, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutConfig {
    pub launcher: String,
    pub clipboard: String,
    pub media: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            launcher: "Alt+Space".to_string(),
            clipboard: "Alt+V".to_string(),
            media: "Alt+D".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WebDavConfig {
    pub url: String,
    pub username: String,
    pub password: String,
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
            max_history: 300,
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
        }
    }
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
    file_index: Arc<FileIndex>,
    icon_cache: Mutex<HashMap<String, Option<String>>>,
    shortcut_conflicts: Mutex<Vec<String>>,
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
    indexed_files: usize,
    indexing_files: bool,
    shortcut_conflicts: Vec<String>,
    theme: String,
    privacy_mask: bool,
    shortcuts: ShortcutConfig,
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
}

#[derive(Debug, Clone, Serialize)]
struct LauncherSearchResult {
    utilities: Vec<QuickUtilityResult>,
    ports: Vec<PortInfo>,
    snippets: Vec<ScoredSnippet>,
    scripts: Vec<ScoredScript>,
    apps: Vec<AppEntry>,
    projects: Vec<GitProject>,
    files: Vec<FileEntry>,
    web_match: Option<WebSearchMatch>,
    indexed_files: usize,
    indexing_files: bool,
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
    }
    cfg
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

fn show_main_window(app: &AppHandle, mode: Option<&str>) {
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
                    let p = format!("图片截图 {width}×{height} ({:.1} KB)", png_bytes.len() as f64 / 1024.0);
                    ("image".to_string(), path_str, p, h, Some((file_path, png_bytes)))
                }
            };

            if hash == last_hash {
                continue;
            }
            last_hash = hash.clone();

            // Skip self-written clipboard updates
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
                (300, Vec::new())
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
                if db_guard
                    .upsert_clipboard_item(
                        &kind,
                        &content,
                        &preview,
                        &hash,
                        source_app.as_deref(),
                        max_history,
                    )
                    .is_ok()
                {
                    let _ = app.emit("flint://clipboard-updated", ());
                }
            }
        }
    });
}

// ---- Tauri IPC Commands ----

#[tauri::command]
fn get_app_status(app: AppHandle, state: State<'_, AppState>) -> Result<AppStatus, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let stats = db.stats().map_err(|e| e.to_string())?;
    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let indexed_apps = state.apps_cache.lock().map(|v| v.len()).unwrap_or(0);
    let indexed_projects = state.projects_cache.lock().map(|v| v.len()).unwrap_or(0);
    let shortcut_conflicts = state
        .shortcut_conflicts
        .lock()
        .map(|v| v.clone())
        .unwrap_or_default();
    let (theme, privacy_mask, shortcuts) = state
        .settings
        .lock()
        .map(|s| (s.theme.clone(), s.privacy_mask, s.shortcuts.clone()))
        .unwrap_or_else(|_| ("dark".to_string(), false, ShortcutConfig::default()));
    Ok(AppStatus {
        version: env!("CARGO_PKG_VERSION").to_string(),
        db: stats,
        media: media_capabilities(),
        portable_mode: state.portable_mode,
        autostart_enabled,
        indexed_apps,
        indexed_projects,
        indexed_files: state.file_index.len(),
        indexing_files: state.file_index.is_indexing(),
        shortcut_conflicts,
        theme,
        privacy_mask,
        shortcuts,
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
    next.portable_mode = state.portable_mode;
    if !matches!(next.theme.as_str(), "dark" | "light" | "system") {
        next.theme = "dark".to_string();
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

fn reload_runtime_after_import(app: &AppHandle, state: &State<'_, AppState>) {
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
    let bundle: SyncBundle =
        serde_json::from_str(&raw).map_err(|e| format!("备份文件格式无效: {e}"))?;

    let summary = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.import_sync_bundle(&bundle).map_err(|e| e.to_string())?
    };
    reload_runtime_after_import(&app, &state);
    Ok(summary)
}

#[tauri::command]
async fn webdav_push_sync(
    state: State<'_, AppState>,
    cfg: WebDavConfig,
) -> Result<String, String> {
    let target_url = resolve_webdav_target_url(&cfg.url)?;
    let bundle = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.export_sync_bundle(env!("CARGO_PKG_VERSION"))
            .map_err(|e| e.to_string())?
    };
    let body = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;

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
        return Err(format!("WebDAV 上传失败，HTTP {}", resp.status()));
    }
    Ok(format!(
        "已同步上传至 WebDAV（{} 片段 · {} 脚本 · {} 置顶）",
        bundle.snippets.len(),
        bundle.scripts.len(),
        bundle.pinned_clipboard.len()
    ))
}

#[tauri::command]
async fn webdav_pull_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    cfg: WebDavConfig,
) -> Result<SyncImportSummary, String> {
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
        return Err(format!("WebDAV 拉取失败，HTTP {}", resp.status()));
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    let bundle: SyncBundle =
        serde_json::from_str(&text).map_err(|e| format!("远端同步文件格式无效: {e}"))?;

    let summary = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.import_sync_bundle(&bundle).map_err(|e| e.to_string())?
    };
    reload_runtime_after_import(&app, &state);
    Ok(summary)
}

// ---- Module A: Clipboard Commands ----

#[tauri::command]
fn list_clipboard(
    state: State<'_, AppState>,
    query: Option<String>,
    kind_filter: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<ClipboardItem>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_clipboard_items(query.as_deref(), kind_filter.as_deref(), limit.unwrap_or(100))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_pin_clipboard(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.toggle_pin_clipboard(id).map_err(|e| e.to_string())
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

// ---- Module C: Launcher, Snippets & Ports ----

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

    // Dedicated local file search mode: `f <query>`, `file <query>`, or direct path `D:\...`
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
            files,
            web_match: None,
            indexed_files,
            indexing_files,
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
            files,
            web_match: None,
            indexed_files,
            indexing_files,
        });
    }

    let utilities = evaluate_inline_query(q);

    // Port inspector trigger: `:3000`, `port`, `port 8080`, `ports`
    let ports = if lower.starts_with(':') || lower == "port" || lower == "ports" || lower.starts_with("port ") {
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

    let scripts: Vec<ScoredScript> = if q.is_empty() {
        raw_scripts
            .into_iter()
            .take(4)
            .map(|script_cmd| ScoredScript {
                script_cmd,
                score: 0,
                matched_indices: Vec::new(),
            })
            .collect()
    } else {
        let mut scored: Vec<ScoredScript> = raw_scripts
            .into_iter()
            .filter_map(|sc| {
                let (py_full, py_init) = compute_pinyin(&sc.title);
                let kw = sc.keyword.as_deref().unwrap_or("");
                let m = listary_match(q, &sc.title, &py_full, &py_init, kw)?;
                let boost = boosts.get(&format!("script:{}", sc.id)).copied().unwrap_or(0);
                Some(ScoredScript {
                    score: m.score + boost + 30,
                    matched_indices: m.matched_indices,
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
                        // Slightly favor apps when query matches cleanly (Listary behavior)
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

    // Populate cached native Windows icons for the returned top apps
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
                        let m = listary_match(
                            q,
                            &p.name,
                            &p.pinyin_full,
                            &p.pinyin_initials,
                            "",
                        )?;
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
        files,
        web_match,
        indexed_files,
        indexing_files,
    })
}

#[tauri::command]
fn list_scripts(state: State<'_, AppState>) -> Result<Vec<ScriptCommand>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_scripts().map_err(|e| e.to_string())
}

#[tauri::command]
fn upsert_script(
    state: State<'_, AppState>,
    input: UpsertScriptInput,
) -> Result<ScriptCommand, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.upsert_script(input).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_script(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_script(id).map_err(|e| e.to_string())
}

#[tauri::command]
async fn execute_script(
    state: State<'_, AppState>,
    id: i64,
    query: Option<String>,
) -> Result<ScriptRunResult, String> {
    let sc = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let _ = db.record_launch(&format!("script:{id}"), query.as_deref());
        db.get_script(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "脚本命令不存在".to_string())?
    };

    tauri::async_runtime::spawn_blocking(move || {
        run_script_command(&sc.shell, &sc.script, sc.working_dir.as_deref())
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
    state
        .file_index
        .start_background_scan(roots, Some(state.file_cache_path.clone()));
    let counts = (apps.len(), projects.len());
    if let Ok(mut ac) = state.apps_cache.lock() {
        *ac = apps;
    }
    if let Ok(mut pc) = state.projects_cache.lock() {
        *pc = projects;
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
fn upsert_snippet(state: State<'_, AppState>, input: UpsertSnippetInput) -> Result<Snippet, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.upsert_snippet(input).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_snippet(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_snippet(id).map_err(|e| e.to_string())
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
    let expanded = expand_snippet_template(&snippet.body, current_clip.as_deref());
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

#[tauri::command]
async fn screenshot_and_ocr(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ScreenshotOcrResponse, String> {
    let images_dir = state.images_dir.clone();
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

        // Wait up to 25 seconds for a new screenshot image to land on clipboard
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
    res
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
    let open_settings = MenuItem::with_id(app, "open_settings", "设置 (Ctrl+,)", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出 Flint", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[&open_launcher, &open_clipboard, &open_media, &open_settings, &sep, &quit],
    )?;

    let mut builder = TrayIconBuilder::with_id("flint-tray")
        .menu(&menu)
        .tooltip("Flint — Alt+Space 唤出")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open_launcher" => show_main_window(app, Some("launcher")),
            "open_clipboard" => show_main_window(app, Some("clipboard")),
            "open_media" => show_main_window(app, Some("media")),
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
    ];

    for (label, raw, mode) in entries {
        if raw.is_empty() {
            continue;
        }
        match raw.parse::<Shortcut>() {
            Ok(shortcut) => {
                let mode_str = mode.to_string();
                let res = gs.on_shortcut(shortcut, move |app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        if mode_str == "launcher" {
                            toggle_or_switch_window(app, "launcher");
                        } else {
                            show_main_window(app, Some(&mode_str));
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
            let file_index = Arc::new(FileIndex::new());
            // Load cached snapshot synchronously (<50ms) for instant cold-start local file search!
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

            app.manage(AppState {
                db: Arc::clone(&db_arc),
                settings: Arc::clone(&settings_arc),
                ignore_hash: Arc::clone(&ignore_hash),
                images_dir: images_dir.clone(),
                file_cache_path,
                portable_mode,
                apps_cache: Mutex::new(initial_apps),
                projects_cache: Mutex::new(initial_projects),
                file_index,
                icon_cache: Mutex::new(HashMap::new()),
                shortcut_conflicts: Mutex::new(conflicts),
            });

            spawn_clipboard_watcher(
                app.handle().clone(),
                db_arc,
                settings_arc,
                ignore_hash,
                images_dir,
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
            toggle_pin_clipboard,
            delete_clipboard,
            clear_unpinned_clipboard,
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
