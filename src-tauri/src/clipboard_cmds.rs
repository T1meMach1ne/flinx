use crate::*;

// ---- Module A: Clipboard, Tags & Sequential Paste Stack Commands ----

#[tauri::command]
pub(crate) fn list_clipboard(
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
pub(crate) fn set_clipboard_tag(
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
pub(crate) fn list_clipboard_tags(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_clipboard_tags().map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn toggle_pin_clipboard(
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
pub(crate) fn delete_clipboard(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_clipboard_item(id).map_err(|e| e.to_string())?;
    state.images_dir.collect(&db);
    Ok(())
}

#[tauri::command]
pub(crate) fn clear_unpinned_clipboard(state: State<'_, AppState>) -> Result<usize, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let count = db.clear_unpinned_clipboard().map_err(|e| e.to_string())?;
    state.images_dir.collect(&db);
    Ok(count)
}

#[tauri::command]
pub(crate) fn get_image_cache_stats(
    state: State<'_, AppState>,
) -> Result<ImageCacheStats, String> {
    let max_mb = state
        .settings
        .lock()
        .map(|s| s.image_cache_max_mb)
        .unwrap_or(200);
    Ok(state.images_dir.stats(image_cache_max_bytes(max_mb)))
}

#[tauri::command]
pub(crate) fn cleanup_image_cache(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ImageCacheCleanupResult, String> {
    let max_mb = state
        .settings
        .lock()
        .map(|s| s.image_cache_max_mb)
        .unwrap_or(200);
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let result = state
        .images_dir
        .enforce_limit(&db, image_cache_max_bytes(max_mb));
    drop(db);
    if result.removed_files > 0 {
        let _ = app.emit("flinx://clipboard-updated", ());
    }
    Ok(result)
}

#[tauri::command]
pub(crate) fn get_paste_stack(state: State<'_, AppState>) -> Result<PasteStackSnapshot, String> {
    let ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
    Ok(PasteStackSnapshot {
        recording: ps.recording,
        items: ps.items.iter().cloned().collect(),
    })
}

#[tauri::command]
pub(crate) fn toggle_paste_stack_recording(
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
pub(crate) fn push_to_paste_stack(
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
pub(crate) fn remove_from_paste_stack(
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
pub(crate) fn clear_paste_stack(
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
pub(crate) fn schedule_paste(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(80));
        let _ = simulate_paste();
    });
}

pub(crate) fn pop_and_paste_stack_internal(app: &AppHandle) -> Result<String, String> {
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
pub(crate) fn pop_paste_stack_and_paste(app: AppHandle) -> Result<String, String> {
    pop_and_paste_stack_internal(&app)
}

#[tauri::command]
pub(crate) fn paste_clipboard_item(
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
pub(crate) fn copy_text(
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
pub(crate) fn redact_preview(state: State<'_, AppState>, input: String) -> RedactResult {
    let custom = state
        .settings
        .lock()
        .map(|s| s.custom_redact_rules.clone())
        .unwrap_or_default();
    redact_with_custom_rules(&input, &custom)
}

#[tauri::command]
pub(crate) fn detect_transforms(input: String) -> Vec<TransformOption> {
    detect_available_transforms(&input)
}

#[tauri::command]
pub(crate) fn apply_transform(input: String, action: TransformAction) -> Result<String, String> {
    transform_text(&input, action).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn tool_clipboard_text() -> Result<String, String> {
    let text = flinx_clipboard::read_clipboard_text().map_err(|_| "剪贴板中没有可读取的文本")?;
    if text.len() > 512 * 1024 {
        return Err("文本超过 512 KiB".into());
    }
    Ok(text)
}

#[tauri::command]
pub(crate) fn copy_qr_image(png: String) -> Result<(), String> {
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
pub(crate) fn transform_clipboard(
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
