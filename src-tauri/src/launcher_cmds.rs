use crate::*;

// ---- Module C: Launcher, Windows Integration, IDE/Bookmarks, Timers & Scripts ----

#[tauri::command]
pub(crate) fn generate_uuid() -> QuickUtilityResult {
    generate_uuid_v4()
}

#[tauri::command]
pub(crate) fn current_timestamp() -> QuickUtilityResult {
    current_unix_timestamp()
}

#[tauri::command]
pub(crate) fn generate_strong_password(length: Option<usize>) -> QuickUtilityResult {
    generate_password(length.unwrap_or(20))
}

#[tauri::command]
pub(crate) fn get_local_ip() -> QuickUtilityResult {
    local_ip_address()
}

#[tauri::command]
pub(crate) fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    launch_path(&url).map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn open_ide_workspace(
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
pub(crate) fn run_window_action(app: AppHandle, hwnd: isize, action: String) -> Result<String, String> {
    if action != "topmost" && action != "close" {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
    }
    perform_window_action(hwnd, &action).map_err(|e| e.to_string())
}

pub(crate) fn start_timer_internal(app: &AppHandle, seconds: u64, label: String) -> ActiveTimerState {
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
pub(crate) fn start_countdown_timer(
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
pub(crate) fn cancel_countdown_timer(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.timer_seq.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut g) = state.active_timer.lock() {
        *g = None;
    }
    let _ = app.emit("flinx://timer-updated", &Option::<ActiveTimerState>::None);
    Ok(())
}

#[tauri::command]
pub(crate) fn run_system_command(app: AppHandle, cmd_id: String) -> Result<String, String> {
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
pub(crate) fn jump_to_file_dialog(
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

pub(crate) fn handle_quick_switch_hotkey(app: &AppHandle) {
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
pub(crate) fn get_script_presets() -> Vec<ScriptPreset> {
    script_presets()
}

pub(crate) fn get_cached_icon(state: &State<'_, AppState>, path: &str) -> Option<String> {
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
pub(crate) fn launcher_query(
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

    // 4.5. Dedicated Code Content Grep mode: `grep <pattern>` (searches workspace_roots)
    if lower.starts_with("grep ") {
        let pattern = q.get(5..).unwrap_or("").trim();
        let roots: Vec<PathBuf> = state
            .settings
            .lock()
            .map(|s| {
                s.workspace_roots
                    .iter()
                    .map(|r| PathBuf::from(r.trim()))
                    .filter(|p| p.is_dir())
                    .collect()
            })
            .unwrap_or_default();
        let grep_matches = if pattern.len() >= 2 {
            grep_in_roots(&roots, pattern, 50)
        } else {
            Vec::new()
        };
        return Ok(LauncherSearchResult {
            grep_matches,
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
        let (ev_enabled, ev_path) = state
            .settings
            .lock()
            .map(|s| (s.everything_enabled, s.everything_cli_path.clone()))
            .unwrap_or((false, String::new()));
        let mut files = if ev_enabled && !fq.contains("ext:") && !fq.contains("type:") {
            search_with_everything(&ev_path, &fq, 25)
                .unwrap_or_else(|| state.file_index.search(&fq, 25))
        } else {
            state.file_index.search(&fq, 25)
        };
        if let Ok(db) = state.db.lock() {
            let boosts = db.get_frecency_boosts(Some(&fq)).unwrap_or_default();
            for f in &mut files {
                f.score += boosts.get(&format!("file:{}", f.path)).copied().unwrap_or(0);
            }
            files.sort_by_key(|b| std::cmp::Reverse(b.score));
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
        // Support directory-scoped code grep: `D:\Project\ grep <pattern>`
        if let Some((dir_part, pat_part)) = q.split_once(" grep ") {
            let dir_path = PathBuf::from(dir_part.trim());
            let pattern = pat_part.trim();
            if dir_path.is_dir() && pattern.len() >= 2 {
                let grep_matches = grep_in_roots(&[dir_path], pattern, 50);
                return Ok(LauncherSearchResult {
                    grep_matches,
                    indexed_files,
                    indexing_files,
                    active_file_dialog,
                    ..Default::default()
                });
            }
        }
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

    let boosts = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_frecency_boosts(if q.is_empty() { None } else { Some(q) })
            .unwrap_or_default()
    };

    let cached_scripts = state
        .scripts_cache
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let cached_plugins = state
        .plugins_cache
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let cached_snippets = state
        .snippets_cache
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();

    let split_kw_args = q.split_once(char::is_whitespace);
    let scripts: Vec<ScoredScript> = if q.is_empty() {
        let mut combined: Vec<ScoredScript> = cached_scripts
            .into_iter()
            .take(4)
            .map(|entry| ScoredScript {
                script_cmd: entry.script,
                score: 0,
                matched_indices: Vec::new(),
                args: None,
                rendered_preview: None,
                source: "db".to_string(),
                plugin_id: None,
                live_query: entry.live_query,
            })
            .collect();
        for entry in cached_plugins.into_iter().take(4) {
            let p = entry.plugin;
            let preview = p.description.clone();
            combined.push(ScoredScript {
                script_cmd: ScriptCommand {
                    id: 0,
                    title: p.title,
                    keyword: Some(p.keyword),
                    shell: p.shell,
                    script: p.resolved_script,
                    working_dir: p.resolved_working_dir,
                    mode: p.mode,
                    created_at: 0,
                    updated_at: 0,
                },
                score: 0,
                matched_indices: Vec::new(),
                args: None,
                rendered_preview: preview,
                source: "plugin".to_string(),
                plugin_id: Some(p.id),
                live_query: p.live_query,
            });
        }
        combined.truncate(6);
        combined
    } else {
        let mut scored: Vec<ScoredScript> = cached_scripts
            .into_iter()
            .filter_map(|entry| {
                let sc = entry.script;
                let live_query = entry.live_query;
                if let (Some((kw_tok, arg_rest)), Some(sc_kw)) = (split_kw_args, sc.keyword.as_deref()) {
                    if sc_kw.eq_ignore_ascii_case(kw_tok.trim()) && !arg_rest.trim().is_empty() {
                        let rendered = substitute_script_args(&sc.script, arg_rest);
                        return Some(ScoredScript {
                            score: 1220,
                            matched_indices: Vec::new(),
                            args: Some(arg_rest.trim().to_string()),
                            rendered_preview: Some(rendered),
                            script_cmd: sc,
                            source: "db".to_string(),
                            plugin_id: None,
                            live_query,
                        });
                    }
                }
                let kw = sc.keyword.as_deref().unwrap_or("");
                let m = smart_match(q, &sc.title, &entry.pinyin_full, &entry.pinyin_initials, kw)?;
                let boost = boosts.get(&format!("script:{}", sc.id)).copied().unwrap_or(0);
                let preview = if live_query {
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
                    source: "db".to_string(),
                    plugin_id: None,
                    live_query,
                })
            })
            .collect();

        for entry in cached_plugins {
            let p = entry.plugin;
            let plugin_id = p.id.clone();
            let live_query = p.live_query;
            let script_cmd = ScriptCommand {
                id: 0,
                title: p.title.clone(),
                keyword: Some(p.keyword.clone()),
                shell: p.shell,
                script: p.resolved_script.clone(),
                working_dir: p.resolved_working_dir,
                mode: p.mode,
                created_at: 0,
                updated_at: 0,
            };

            if let Some((kw_tok, arg_rest)) = split_kw_args {
                if p.keyword.eq_ignore_ascii_case(kw_tok.trim()) && !arg_rest.trim().is_empty() {
                    let rendered = substitute_script_args(&script_cmd.script, arg_rest);
                    scored.push(ScoredScript {
                        score: 1220,
                        matched_indices: Vec::new(),
                        args: Some(arg_rest.trim().to_string()),
                        rendered_preview: Some(rendered),
                        script_cmd,
                        source: "plugin".to_string(),
                        plugin_id: Some(plugin_id),
                        live_query,
                    });
                    continue;
                }
            }

            if let Some(m) = smart_match(q, &p.title, &entry.pinyin_full, &entry.pinyin_initials, &p.keyword) {
                let boost = boosts
                    .get(&format!("plugin:{plugin_id}"))
                    .copied()
                    .unwrap_or(0);
                let preview = p.description.or_else(|| {
                    if live_query {
                        Some(format!("输入 `{} <参数>` 实时查询", p.keyword))
                    } else {
                        None
                    }
                });
                scored.push(ScoredScript {
                    score: m.score + boost + 30,
                    matched_indices: m.matched_indices,
                    args: None,
                    rendered_preview: preview,
                    script_cmd,
                    source: "plugin".to_string(),
                    plugin_id: Some(plugin_id),
                    live_query,
                });
            }
        }

        scored.sort_by_key(|b| std::cmp::Reverse(b.score));
        scored.truncate(6);
        scored
    };

    let snippets: Vec<ScoredSnippet> = if q.is_empty() {
        cached_snippets
            .into_iter()
            .take(5)
            .map(|entry| ScoredSnippet {
                snippet: entry.snippet,
                score: 0,
                matched_indices: Vec::new(),
            })
            .collect()
    } else {
        let mut scored: Vec<ScoredSnippet> = cached_snippets
            .into_iter()
            .filter_map(|entry| {
                let s = entry.snippet;
                let kw = s.keyword.as_deref().unwrap_or("");
                let m = smart_match(q, &s.title, &entry.pinyin_full, &entry.pinyin_initials, kw).or_else(|| {
                    if entry.lower_body.contains(&lower) {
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
        scored.sort_by_key(|b| std::cmp::Reverse(b.score));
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
                scored.sort_by_key(|b| std::cmp::Reverse(b.score));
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
            matched.sort_by_key(|b| std::cmp::Reverse(b.score));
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
        matched.sort_by_key(|b| std::cmp::Reverse(b.score));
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
        grep_matches: Vec::new(),
        web_match,
        indexed_files,
        indexing_files,
        active_file_dialog,
    })
}

#[tauri::command]
pub(crate) fn preview_local_file(path: String) -> Result<FilePreview, String> {
    preview_file(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn list_scripts(state: State<'_, AppState>) -> Result<Vec<ScriptCommand>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_scripts().map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn upsert_script(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpsertScriptInput,
) -> Result<ScriptCommand, String> {
    let sc = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.upsert_script(input).map_err(|e| e.to_string())?
    };
    state.refresh_scripts_cache();
    schedule_debounced_auto_sync(&app);
    Ok(sc)
}

#[tauri::command]
pub(crate) fn delete_script(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.delete_script(id).map_err(|e| e.to_string())?;
    }
    state.refresh_scripts_cache();
    schedule_debounced_auto_sync(&app);
    Ok(())
}

#[tauri::command]
pub(crate) async fn execute_script(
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

    let final_script = substitute_script_args(&sc.script, args.as_deref().unwrap_or(""));

    tauri::async_runtime::spawn_blocking(move || {
        run_script_command(&sc.shell, &final_script, sc.working_dir.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn run_script_filter(
    state: State<'_, AppState>,
    id: i64,
    args: Option<String>,
    query: Option<String>,
) -> Result<ScriptFilterResult, String> {
    let sc = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let _ = db.record_launch(&format!("script:{id}"), query.as_deref());
        db.get_script(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "脚本命令不存在".to_string())?
    };

    let final_script = substitute_script_args(&sc.script, args.as_deref().unwrap_or(""));

    tauri::async_runtime::spawn_blocking(move || {
        execute_script_filter(&sc.shell, &final_script, sc.working_dir.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn run_plugin_script(
    state: State<'_, AppState>,
    plugin_id: String,
    args: Option<String>,
    query: Option<String>,
) -> Result<ScriptRunResult, String> {
    let plugin = state
        .find_cached_plugin(&plugin_id)
        .ok_or_else(|| format!("未找到本地插件：{plugin_id}"))?;

    if let Ok(db) = state.db.lock() {
        let _ = db.record_launch(&format!("plugin:{plugin_id}"), query.as_deref());
    }

    let final_script = substitute_script_args(&plugin.resolved_script, args.as_deref().unwrap_or(""));

    tauri::async_runtime::spawn_blocking(move || {
        run_script_command(
            &plugin.shell,
            &final_script,
            plugin.resolved_working_dir.as_deref(),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn run_plugin_script_filter(
    state: State<'_, AppState>,
    plugin_id: String,
    args: Option<String>,
    query: Option<String>,
) -> Result<ScriptFilterResult, String> {
    let plugin = state
        .find_cached_plugin(&plugin_id)
        .ok_or_else(|| format!("未找到本地插件：{plugin_id}"))?;

    if let Ok(db) = state.db.lock() {
        let _ = db.record_launch(&format!("plugin:{plugin_id}"), query.as_deref());
    }

    let final_script = substitute_script_args(&plugin.resolved_script, args.as_deref().unwrap_or(""));

    tauri::async_runtime::spawn_blocking(move || {
        execute_script_filter(
            &plugin.shell,
            &final_script,
            plugin.resolved_working_dir.as_deref(),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) fn list_local_plugins(
    state: State<'_, AppState>,
) -> Result<LocalPluginsScanResult, String> {
    Ok(state.refresh_plugins_cache())
}

#[tauri::command]
pub(crate) fn create_sample_plugin(state: State<'_, AppState>) -> Result<LocalPlugin, String> {
    let created = scaffold_sample_plugin(&state.plugins_dir)?;
    state.refresh_plugins_cache();
    Ok(created)
}

#[tauri::command]
pub(crate) fn open_plugins_dir(state: State<'_, AppState>) -> Result<String, String> {
    std::fs::create_dir_all(&state.plugins_dir).map_err(|e| e.to_string())?;
    let path_str = state.plugins_dir.to_string_lossy().to_string();
    launch_path(&path_str).map_err(|e| e.to_string())?;
    Ok(path_str)
}

#[tauri::command]
pub(crate) fn refresh_launcher_index(state: State<'_, AppState>) -> Result<(usize, usize), String> {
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
    state.refresh_plugins_cache();
    state.refresh_scripts_cache();
    state.refresh_snippets_cache();
    Ok(counts)
}

#[tauri::command]
pub(crate) fn launch_app(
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
pub(crate) fn launch_app_as_admin(app: AppHandle, path: String) -> Result<(), String> {
    launch_as_admin(&path).map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn open_in_terminal(app: AppHandle, path: String) -> Result<(), String> {
    open_path_in_terminal(&path).map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn open_in_vscode(app: AppHandle, path: String) -> Result<(), String> {
    open_project_with(&path, "vscode").map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn open_file_entry(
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
pub(crate) fn open_git_project(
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
pub(crate) fn list_ports(filter: Option<String>) -> Result<Vec<PortInfo>, String> {
    list_listening_ports(filter.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn kill_port_process(pid: u32, expected_name: String) -> Result<String, String> {
    kill_process_by_pid(pid, &expected_name).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn list_snippets(state: State<'_, AppState>, query: Option<String>) -> Result<Vec<Snippet>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_snippets(query.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn upsert_snippet(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpsertSnippetInput,
) -> Result<Snippet, String> {
    let snip = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.upsert_snippet(input).map_err(|e| e.to_string())?
    };
    state.refresh_snippets_cache();
    sync_expander_config(&state.db, &state.settings, &state.expander_config);
    schedule_debounced_auto_sync(&app);
    Ok(snip)
}

#[tauri::command]
pub(crate) fn delete_snippet(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.delete_snippet(id).map_err(|e| e.to_string())?;
    }
    state.refresh_snippets_cache();
    sync_expander_config(&state.db, &state.settings, &state.expander_config);
    schedule_debounced_auto_sync(&app);
    Ok(())
}

#[tauri::command]
pub(crate) fn paste_snippet(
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
pub(crate) fn inspect_clipboard_image(
    state: State<'_, AppState>,
    path: String,
) -> Result<ImageMetadata, String> {
    state.images_dir.preview(|| inspect_image(&path))
}

#[tauri::command]
pub(crate) fn reveal_in_explorer(path: String) -> Result<(), String> {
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
