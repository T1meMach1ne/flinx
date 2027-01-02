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
    state: State<'_, AppState>,
    id: i64,
    tag: Option<String>,
) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.set_clipboard_tag(id, tag.as_deref())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn list_clipboard_tags(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_clipboard_tags().map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn toggle_pin_clipboard(
    state: State<'_, AppState>,
    id: i64,
) -> Result<bool, String> {
    let pinned = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.toggle_pin_clipboard(id).map_err(|e| e.to_string())?
    };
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

pub(crate) fn emit_paste_stack(app: &AppHandle, snap: &PasteStackSnapshot) {
    let _ = app.emit("flinx://paste-stack-updated", snap);
}

#[tauri::command]
pub(crate) fn get_paste_stack(state: State<'_, AppState>) -> Result<PasteStackSnapshot, String> {
    let ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
    Ok(ps.snapshot())
}

#[tauri::command]
pub(crate) fn toggle_paste_stack_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PasteStackSnapshot, String> {
    let snap = {
        let mut ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
        ps.recording = !ps.recording;
        ps.snapshot()
    };
    emit_paste_stack(&app, &snap);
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
        ps.snapshot()
    };
    emit_paste_stack(&app, &snap);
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
        ps.snapshot()
    };
    emit_paste_stack(&app, &snap);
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
        ps.snapshot()
    };
    emit_paste_stack(&app, &snap);
    Ok(snap)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn schedule_paste(app: &AppHandle) {
    hide_main_window(app);
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(80));
        let _ = simulate_paste();
    });
}

fn write_image_to_clipboard_ignoring(state: &AppState, path: &str) -> Result<(), String> {
    if let Ok(bytes) = std::fs::read(path) {
        let hash = sha256_hex(&bytes);
        if let Ok(mut guard) = state.ignore_hash.lock() {
            *guard = Some(hash);
        }
    }
    write_image_file_to_clipboard(path).map_err(|e| e.to_string())
}

fn write_text_to_clipboard_ignoring(state: &AppState, text: &str) -> Result<(), String> {
    let hash = sha256_hex(text.as_bytes());
    if let Ok(mut guard) = state.ignore_hash.lock() {
        *guard = Some(hash);
    }
    write_text_to_clipboard(text).map_err(|e| e.to_string())
}

pub(crate) fn copy_text_internal(
    app: &AppHandle,
    state: &AppState,
    text: String,
    redact: bool,
    auto_paste: bool,
) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    let target = auto_paste.then(macos::target).transpose()?;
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
    write_text_to_clipboard_ignoring(state, &final_text)?;
    if auto_paste {
        #[cfg(target_os = "macos")]
        if let Some(pid) = target {
            macos::paste(app, pid)?;
        }
        #[cfg(not(target_os = "macos"))]
        schedule_paste(app);
    }
    Ok(final_text)
}

pub(crate) fn pop_and_paste_stack_internal(app: &AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    #[cfg(target_os = "macos")]
    let target = macos::target()?;
    let item = {
        let ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
        ps.items.front().cloned().ok_or("粘贴栈为空")?
    };
    if item.kind == "image" {
        write_image_to_clipboard_ignoring(&state, &item.content)?;
    } else {
        write_text_to_clipboard_ignoring(&state, &item.content)?;
    }

    #[cfg(target_os = "macos")]
    macos::paste(app, target)?;
    #[cfg(not(target_os = "macos"))]
    schedule_paste(app);

    let snap = {
        let mut ps = state.paste_stack.lock().map_err(|e| e.to_string())?;
        ps.items.pop_front();
        ps.snapshot()
    };
    emit_paste_stack(app, &snap);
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
        #[cfg(target_os = "macos")]
        let target = auto_paste.then(macos::target).transpose()?;
        write_image_to_clipboard_ignoring(&state, &item.content)?;
        if auto_paste {
            #[cfg(target_os = "macos")]
            if let Some(pid) = target {
                macos::paste(&app, pid)?;
            }
            #[cfg(not(target_os = "macos"))]
            schedule_paste(&app);
        }
    } else {
        copy_text_internal(&app, &state, item.content, redact, auto_paste)?;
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
    copy_text_internal(&app, &state, text, redact, auto_paste.unwrap_or(false))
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
