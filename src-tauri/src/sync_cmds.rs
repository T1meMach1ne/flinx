use crate::*;

pub(crate) fn reload_runtime_after_import(app: &AppHandle, state: &AppState) {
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
    state.refresh_snippets_cache();
    state.refresh_scripts_cache();
    sync_expander_config(&state.db, &state.settings, &state.expander_config);
}

pub(crate) fn resolve_webdav_target_url(raw: &str) -> Result<String, String> {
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

pub(crate) fn persist_webdav_config_and_status(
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

pub(crate) async fn perform_webdav_push(app: &AppHandle, cfg: WebDavConfig) -> Result<String, String> {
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
pub(crate) fn export_backup_file(state: State<'_, AppState>) -> Result<String, String> {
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
pub(crate) fn import_backup_file(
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
pub(crate) async fn webdav_push_sync(app: AppHandle, cfg: WebDavConfig) -> Result<String, String> {
    perform_webdav_push(&app, cfg).await
}

#[tauri::command]
pub(crate) async fn webdav_pull_sync(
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
