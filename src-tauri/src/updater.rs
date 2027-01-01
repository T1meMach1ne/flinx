use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const GITHUB_REPO: &str = "T1meMach1ne/flinx";
pub const LATEST_MANIFEST_URL: &str =
    "https://github.com/T1meMach1ne/flinx/releases/latest/download/latest.json";
pub const GITHUB_LATEST_API_URL: &str =
    "https://api.github.com/repos/T1meMach1ne/flinx/releases/latest";
pub const DEFAULT_MIRRORS: &[&str] = &[
    "https://edgeone.gh-proxy.org/",
    "https://hk.gh-proxy.org/",
    "https://gh-proxy.org/",
];
pub const REMOTE_MIRROR_CONFIG_URLS: &[&str] = &[
    "https://gcore.jsdelivr.net/gh/T1meMach1ne/flinx@main/update-mirrors.json",
    "https://testingcf.jsdelivr.net/gh/T1meMach1ne/flinx@main/update-mirrors.json",
    "https://cdn.jsdelivr.net/gh/T1meMach1ne/flinx@main/update-mirrors.json",
    "https://fastly.jsdelivr.net/gh/T1meMach1ne/flinx@main/update-mirrors.json",
];

static LAST_WORKING_MIRROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn remember_working_mirror(prefix: &str) {
    let lock = LAST_WORKING_MIRROR.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(prefix.to_string());
    }
}

fn load_working_mirror() -> Option<String> {
    let lock = LAST_WORKING_MIRROR.get_or_init(|| Mutex::new(None));
    lock.lock().ok().and_then(|g| g.clone())
}

#[derive(Debug, Deserialize)]
struct RemoteMirrorConfig {
    #[serde(default)]
    mirrors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateAssetInfo {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub tag: String,
    pub published_at: Option<String>,
    pub notes: String,
    pub release_url: String,
    pub platform_key: String,
    pub asset: Option<UpdateAssetInfo>,
    pub checked_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateProgressEvent {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u8,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInstallResult {
    pub action: String,
    pub file_path: String,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct ReleaseManifest {
    version: String,
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    release_url: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    platforms: HashMap<String, UpdateAssetInfo>,
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseApi {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

pub fn current_platform_key(portable_mode: bool) -> &'static str {
    #[cfg(target_os = "windows")]
    {
        if portable_mode {
            "windows-x86_64-portable"
        } else {
            "windows-x86_64-setup"
        }
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        let _ = portable_mode;
        "macos-aarch64-dmg"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        let _ = portable_mode;
        "macos-x86_64-dmg"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = portable_mode;
        "unsupported"
    }
}

pub fn normalize_version(raw: &str) -> String {
    raw.trim()
        .trim_start_matches(|c| c == 'v' || c == 'V')
        .to_string()
}

fn parse_version_parts(raw: &str) -> (Vec<u64>, Option<String>) {
    let cleaned = normalize_version(raw);
    let cleaned = cleaned.split('+').next().unwrap_or(&cleaned);
    let mut split = cleaned.splitn(2, '-');
    let core = split.next().unwrap_or("");
    let pre = split
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let nums = core
        .split('.')
        .map(|part| part.trim().parse::<u64>().unwrap_or(0))
        .collect::<Vec<_>>();
    (nums, pre)
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (a_nums, a_pre) = parse_version_parts(a);
    let (b_nums, b_pre) = parse_version_parts(b);
    let max_len = a_nums.len().max(b_nums.len()).max(3);
    for i in 0..max_len {
        let av = *a_nums.get(i).unwrap_or(&0);
        let bv = *b_nums.get(i).unwrap_or(&0);
        match av.cmp(&bv) {
            Ordering::Equal => continue,
            non_eq => return non_eq,
        }
    }
    match (a_pre, b_pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(ap), Some(bp)) => ap.cmp(&bp),
    }
}

pub fn sanitize_mirror_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return String::new();
    }
    if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    }
}

pub fn apply_mirror(raw_url: &str, mirror_prefix: &str) -> String {
    let prefix = sanitize_mirror_prefix(mirror_prefix);
    if prefix.is_empty() || !raw_url.starts_with("https://github.com/") {
        return raw_url.to_string();
    }
    format!("{prefix}{raw_url}")
}

pub fn parse_remote_mirror_list(raw: &str) -> Vec<String> {
    let parsed: RemoteMirrorConfig = match serde_json::from_str(raw) {
        Ok(cfg) => cfg,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    for item in parsed.mirrors {
        let sanitized = sanitize_mirror_prefix(&item);
        if !sanitized.is_empty() && !out.contains(&sanitized) {
            out.push(sanitized);
            if out.len() >= 8 {
                break;
            }
        }
    }
    out
}

pub fn build_candidate_prefixes(
    preferred: Option<&str>,
    user_mirror: &str,
    extra_mirrors: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_unique = |val: String| {
        if !out.contains(&val) {
            out.push(val);
        }
    };

    if let Some(p) = preferred {
        if p.is_empty() {
            push_unique(String::new());
        } else {
            let s = sanitize_mirror_prefix(p);
            if !s.is_empty() {
                push_unique(s);
            }
        }
    }

    let user = sanitize_mirror_prefix(user_mirror);
    if !user.is_empty() {
        push_unique(user);
    }

    for m in extra_mirrors {
        let s = sanitize_mirror_prefix(m);
        if !s.is_empty() {
            push_unique(s);
        }
    }

    for &m in DEFAULT_MIRRORS {
        let s = sanitize_mirror_prefix(m);
        if !s.is_empty() {
            push_unique(s);
        }
    }

    // Direct GitHub as fallback
    push_unique(String::new());
    out
}

fn is_trusted_download_url(raw_url: &str) -> bool {
    let repo_prefix = format!("https://github.com/{GITHUB_REPO}/releases/download/");
    raw_url.starts_with(&repo_prefix)
        || raw_url.starts_with("https://objects.githubusercontent.com/")
        || raw_url.starts_with("https://release-assets.githubusercontent.com/")
}

fn sanitize_asset_filename(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return Err(format!("非法的安装包文件名: {name}"));
    }
    let file_name = Path::new(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| *s == trimmed)
        .ok_or_else(|| format!("非法的安装包文件名: {name}"))?;
    Ok(file_name.to_string())
}

fn match_github_asset(assets: &[GitHubReleaseAsset], platform_key: &str) -> Option<UpdateAssetInfo> {
    let found = match platform_key {
        "windows-x86_64-setup" => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.ends_with("-x64-setup.exe") || l.ends_with(".exe")
        }),
        "windows-x86_64-portable" => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.contains("portable") && l.ends_with(".zip")
        }),
        "macos-aarch64-dmg" => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.ends_with(".dmg") && (l.contains("aarch64") || l.contains("arm64"))
        }),
        "macos-x86_64-dmg" => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.ends_with(".dmg") && (l.contains("x64") || l.contains("x86_64"))
        }),
        _ => None,
    };

    found.map(|a| UpdateAssetInfo {
        name: a.name.clone(),
        url: a.browser_download_url.clone(),
        sha256: None,
        size: Some(a.size),
    })
}

fn build_http_client(connect_secs: u64, timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("Flinx/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(connect_secs))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))
}

async fn fetch_remote_mirrors(client: &reqwest::Client) -> Vec<String> {
    for &url in REMOTE_MIRROR_CONFIG_URLS {
        if let Ok(resp) = client.get(url).send().await {
            if resp.status().is_success() {
                if let Ok(body) = resp.text().await {
                    let parsed = parse_remote_mirror_list(&body);
                    if !parsed.is_empty() {
                        return parsed;
                    }
                }
            }
        }
    }
    Vec::new()
}

async fn try_fetch_manifest(
    client: &reqwest::Client,
    prefix: &str,
) -> Result<ReleaseManifest, String> {
    let manifest_url = apply_mirror(LATEST_MANIFEST_URL, prefix);
    let resp = client
        .get(&manifest_url)
        .send()
        .await
        .map_err(|e| format!("连接失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    resp.json::<ReleaseManifest>()
        .await
        .map_err(|e| format!("解析 latest.json 失败: {e}"))
}

fn manifest_to_check_result(
    manifest: ReleaseManifest,
    current_version: String,
    platform_key: String,
) -> UpdateCheckResult {
    let latest_version = normalize_version(&manifest.version);
    let tag = manifest
        .tag
        .unwrap_or_else(|| format!("v{latest_version}"));
    let release_url = manifest
        .release_url
        .unwrap_or_else(|| format!("https://github.com/{GITHUB_REPO}/releases/tag/{tag}"));
    let has_update = compare_versions(&latest_version, &current_version) == Ordering::Greater;
    let asset = manifest.platforms.get(&platform_key).cloned();
    UpdateCheckResult {
        current_version,
        latest_version,
        has_update,
        tag,
        published_at: manifest.published_at,
        notes: manifest.notes.unwrap_or_default(),
        release_url,
        platform_key,
        asset,
        checked_at: Utc::now().timestamp_millis(),
    }
}

pub async fn check_for_updates(
    portable_mode: bool,
    mirror_prefix: &str,
) -> Result<UpdateCheckResult, String> {
    let current_version = normalize_version(env!("CARGO_PKG_VERSION"));
    let platform_key = current_platform_key(portable_mode).to_string();
    let client = build_http_client(5, 8)?;

    let preferred = load_working_mirror();
    let initial_candidates = build_candidate_prefixes(preferred.as_deref(), mirror_prefix, &[]);
    let mut last_err: Option<String> = None;

    for prefix in &initial_candidates {
        match try_fetch_manifest(&client, prefix).await {
            Ok(manifest) => {
                remember_working_mirror(prefix);
                return Ok(manifest_to_check_result(
                    manifest,
                    current_version,
                    platform_key,
                ));
            }
            Err(e) => {
                last_err = Some(e);
            }
        }
    }

    // All built-in candidates failed: fetch remote mirror config from jsDelivr and retry new mirrors
    let remote_mirrors = fetch_remote_mirrors(&client).await;
    for prefix in &remote_mirrors {
        if initial_candidates.contains(prefix) {
            continue;
        }
        match try_fetch_manifest(&client, prefix).await {
            Ok(manifest) => {
                remember_working_mirror(prefix);
                return Ok(manifest_to_check_result(
                    manifest,
                    current_version,
                    platform_key,
                ));
            }
            Err(e) => {
                last_err = Some(e);
            }
        }
    }

    // Fallback to GitHub Releases API (supports releases published before latest.json existed)
    let api_resp = client
        .get(GITHUB_LATEST_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| {
            let extra = last_err
                .as_deref()
                .map(|m| format!("（{m}）"))
                .unwrap_or_default();
            format!("所有更新线路均不可用: {e}{extra}")
        })?;

    if !api_resp.status().is_success() {
        let code = api_resp.status().as_u16();
        let extra = last_err
            .as_deref()
            .map(|m| format!("；{m}"))
            .unwrap_or_default();
        return Err(format!("GitHub API 返回 HTTP {code}{extra}"));
    }

    let release: GitHubReleaseApi = api_resp
        .json()
        .await
        .map_err(|e| format!("解析 GitHub Release 数据失败: {e}"))?;

    let latest_version = normalize_version(&release.tag_name);
    let has_update = compare_versions(&latest_version, &current_version) == Ordering::Greater;
    let asset = match_github_asset(&release.assets, &platform_key);
    let release_url = if release.html_url.is_empty() {
        format!(
            "https://github.com/{GITHUB_REPO}/releases/tag/{}",
            release.tag_name
        )
    } else {
        release.html_url
    };

    Ok(UpdateCheckResult {
        current_version,
        latest_version,
        has_update,
        tag: release.tag_name,
        published_at: release.published_at,
        notes: release.body.unwrap_or_default(),
        release_url,
        platform_key,
        asset,
        checked_at: Utc::now().timestamp_millis(),
    })
}

fn emit_progress(
    app: &AppHandle,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    percent: u8,
    message: impl Into<String>,
) {
    let _ = app.emit(
        "flinx://update-progress",
        UpdateProgressEvent {
            stage: stage.to_string(),
            downloaded_bytes,
            total_bytes,
            percent,
            message: message.into(),
        },
    );
}

async fn try_download_with_prefix(
    app: &AppHandle,
    client: &reqwest::Client,
    asset: &UpdateAssetInfo,
    safe_name: &str,
    part_path: &Path,
    prefix: &str,
) -> Result<(), String> {
    let download_url = apply_mirror(&asset.url, prefix);
    emit_progress(
        app,
        "downloading",
        0,
        asset.size,
        0,
        format!("正在连接下载 {safe_name}..."),
    );

    let mut resp = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| format!("连接下载源失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("下载更新包返回 HTTP {}", resp.status().as_u16()));
    }

    let total_bytes = resp.content_length().or(asset.size);
    let mut file =
        std::fs::File::create(part_path).map_err(|e| format!("创建临时文件失败: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();
    let mut last_pct: u8 = 255;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取下载数据流失败: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("写入下载文件失败: {e}"))?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;

        let pct = total_bytes
            .filter(|&t| t > 0)
            .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8)
            .unwrap_or(0);

        if pct != last_pct || last_emit.elapsed() >= Duration::from_millis(120) {
            last_pct = pct;
            last_emit = Instant::now();
            emit_progress(
                app,
                "downloading",
                downloaded,
                total_bytes,
                pct,
                format!("正在下载 {safe_name} ({pct}%)"),
            );
        }
    }

    file.flush()
        .map_err(|e| format!("刷新下载文件缓冲失败: {e}"))?;
    drop(file);

    if let Some(expected_hash) = asset
        .sha256
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        emit_progress(
            app,
            "verifying",
            downloaded,
            total_bytes,
            100,
            "正在校验安装包 SHA-256 完整性...",
        );
        let actual_hash = hex_lower(&hasher.finalize());
        if !actual_hash.eq_ignore_ascii_case(expected_hash) {
            let _ = std::fs::remove_file(part_path);
            return Err("安装包 SHA-256 校验不匹配，已切换下一线路".to_string());
        }
    }

    Ok(())
}

pub async fn download_and_install_update(
    app: &AppHandle,
    asset: &UpdateAssetInfo,
    portable_mode: bool,
    mirror_prefix: &str,
) -> Result<UpdateInstallResult, String> {
    if !is_trusted_download_url(&asset.url) {
        return Err(format!("拒绝从非官方来源下载安装包: {}", asset.url));
    }

    let safe_name = sanitize_asset_filename(&asset.name)?;
    let update_dir = std::env::temp_dir().join("flinx-update");
    std::fs::create_dir_all(&update_dir).map_err(|e| format!("创建临时更新目录失败: {e}"))?;
    let target_path = update_dir.join(&safe_name);
    let part_path = update_dir.join(format!("{safe_name}.part"));

    let client = build_http_client(8, 600)?;
    let probe_client = build_http_client(5, 8)?;
    let preferred = load_working_mirror();
    let initial_candidates = build_candidate_prefixes(preferred.as_deref(), mirror_prefix, &[]);

    let mut last_err = String::new();
    let mut downloaded_ok = false;

    for prefix in &initial_candidates {
        match try_download_with_prefix(app, &client, asset, &safe_name, &part_path, prefix).await {
            Ok(()) => {
                remember_working_mirror(prefix);
                downloaded_ok = true;
                break;
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part_path);
                last_err = e;
            }
        }
    }

    if !downloaded_ok {
        let remote_mirrors = fetch_remote_mirrors(&probe_client).await;
        for prefix in &remote_mirrors {
            if initial_candidates.contains(prefix) {
                continue;
            }
            match try_download_with_prefix(app, &client, asset, &safe_name, &part_path, prefix).await {
                Ok(()) => {
                    remember_working_mirror(prefix);
                    downloaded_ok = true;
                    break;
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&part_path);
                    last_err = e;
                }
            }
        }
    }

    if !downloaded_ok {
        return Err(format!("所有更新线路下载均失败: {last_err}"));
    }

    if target_path.exists() {
        let _ = std::fs::remove_file(&target_path);
    }
    std::fs::rename(&part_path, &target_path).map_err(|e| format!("准备安装包文件失败: {e}"))?;

    apply_downloaded_package(app, &target_path, portable_mode)
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(target_os = "windows")]
fn apply_downloaded_package(
    app: &AppHandle,
    package_path: &Path,
    portable_mode: bool,
) -> Result<UpdateInstallResult, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let path_str = package_path.to_string_lossy().into_owned();
    let lower = path_str.to_lowercase();

    if portable_mode && lower.ends_with(".zip") {
        let current_exe =
            std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
        let install_dir = current_exe
            .parent()
            .ok_or_else(|| "无法解析便携版目录".to_string())?;
        let script_path = std::env::temp_dir()
            .join("flinx-update")
            .join("apply-portable-update.ps1");

        let script = r#"param(
    [Parameter(Mandatory=$true)][int]$TargetPid,
    [Parameter(Mandatory=$true)][string]$ZipPath,
    [Parameter(Mandatory=$true)][string]$InstallDir
)
$ErrorActionPreference = "Stop"
for ($i = 0; $i -lt 60; $i++) {
    if (-not (Get-Process -Id $TargetPid -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 250
}
$stage = Join-Path $env:TEMP ("flinx-portable-stage-" + [Guid]::NewGuid().ToString("N"))
try {
    Expand-Archive -Path $ZipPath -DestinationPath $stage -Force
    $exe = Get-ChildItem -Path $stage -Filter "flinx.exe" -Recurse | Select-Object -First 1
    if (-not $exe) { throw "Missing flinx.exe in portable archive" }
    $srcDir = $exe.DirectoryName
    Copy-Item -Path (Join-Path $srcDir "flinx.exe") -Destination (Join-Path $InstallDir "flinx.exe") -Force
    foreach ($doc in @("README.md", "CHANGELOG.md")) {
        $srcDoc = Join-Path $srcDir $doc
        if (Test-Path $srcDoc) {
            Copy-Item -Path $srcDoc -Destination (Join-Path $InstallDir $doc) -Force
        }
    }
    Start-Process -FilePath (Join-Path $InstallDir "flinx.exe") -WorkingDirectory $InstallDir
} finally {
    Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
    Remove-Item -Force $ZipPath -ErrorAction SilentlyContinue
}
"#;
        std::fs::write(&script_path, script)
            .map_err(|e| format!("写入便携版更新脚本失败: {e}"))?;

        emit_progress(
            app,
            "installing",
            0,
            None,
            100,
            "正在替换便携版程序并重启 Flinx...",
        );

        std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(&script_path)
            .args([
                "-TargetPid",
                &std::process::id().to_string(),
                "-ZipPath",
                &path_str,
                "-InstallDir",
                &install_dir.to_string_lossy(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("启动便携版更新器失败: {e}"))?;

        let app_clone = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(450));
            app_clone.exit(0);
        });

        return Ok(UpdateInstallResult {
            action: "portable_self_update".to_string(),
            file_path: path_str,
            message: "已启动便携版更新脚本，Flinx 将自动替换并重启".to_string(),
        });
    }

    emit_progress(
        app,
        "installing",
        0,
        None,
        100,
        "正在启动安装程序，Flinx 将自动退出...",
    );

    std::process::Command::new(package_path)
        .spawn()
        .map_err(|e| format!("启动安装程序失败: {e}"))?;

    let app_clone = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        app_clone.exit(0);
    });

    Ok(UpdateInstallResult {
        action: "launched_installer".to_string(),
        file_path: path_str,
        message: "安装程序已启动，Flinx 正在退出以便完成更新".to_string(),
    })
}

#[cfg(target_os = "macos")]
fn apply_downloaded_package(
    app: &AppHandle,
    package_path: &Path,
    _portable_mode: bool,
) -> Result<UpdateInstallResult, String> {
    let path_str = package_path.to_string_lossy().into_owned();
    emit_progress(
        app,
        "ready",
        0,
        None,
        100,
        "正在打开 DMG 安装镜像...",
    );
    flinx_launcher::mac_open(&[], &path_str).map_err(|e| format!("打开 DMG 失败: {e}"))?;
    Ok(UpdateInstallResult {
        action: "opened_dmg".to_string(),
        file_path: path_str,
        message: "已打开更新镜像，请将 Flinx.app 拖入 Applications 完成覆盖安装".to_string(),
    })
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn apply_downloaded_package(
    app: &AppHandle,
    package_path: &Path,
    _portable_mode: bool,
) -> Result<UpdateInstallResult, String> {
    let path_str = package_path.to_string_lossy().into_owned();
    emit_progress(app, "ready", 0, None, 100, "更新包已下载完成");
    Ok(UpdateInstallResult {
        action: "downloaded".to_string(),
        file_path: path_str,
        message: "更新包已下载到临时目录".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_accurately() {
        assert_eq!(compare_versions("v0.2.0", "0.1.0"), Ordering::Greater);
        assert_eq!(compare_versions("0.1.0", "v0.1.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.1.10", "0.1.2"), Ordering::Greater);
        assert_eq!(compare_versions("1.0.0", "0.9.9"), Ordering::Greater);
        assert_eq!(compare_versions("0.2.0-beta.1", "0.2.0"), Ordering::Less);
        assert_eq!(compare_versions("0.2.0", "0.2.0-rc.1"), Ordering::Greater);
    }

    #[test]
    fn applies_and_sanitizes_mirror_prefix() {
        assert_eq!(
            apply_mirror(LATEST_MANIFEST_URL, "https://gh-proxy.com"),
            format!("https://gh-proxy.com/{LATEST_MANIFEST_URL}")
        );
        assert_eq!(
            apply_mirror(LATEST_MANIFEST_URL, "https://gh-proxy.com/"),
            format!("https://gh-proxy.com/{LATEST_MANIFEST_URL}")
        );
        assert_eq!(
            apply_mirror(LATEST_MANIFEST_URL, "javascript:alert(1)"),
            LATEST_MANIFEST_URL
        );
        assert_eq!(
            apply_mirror(GITHUB_LATEST_API_URL, "https://gh-proxy.com/"),
            GITHUB_LATEST_API_URL
        );
    }

    #[test]
    fn validates_trusted_urls_and_safe_filenames() {
        assert!(is_trusted_download_url(
            "https://github.com/T1meMach1ne/flinx/releases/download/v0.2.0/Flinx-v0.2.0-x64-setup.exe"
        ));
        assert!(!is_trusted_download_url(
            "https://evil.example.com/Flinx-v0.2.0-x64-setup.exe"
        ));
        assert_eq!(
            sanitize_asset_filename("Flinx-v0.2.0-x64-setup.exe").unwrap(),
            "Flinx-v0.2.0-x64-setup.exe"
        );
        assert!(sanitize_asset_filename("..").is_err());
        assert!(sanitize_asset_filename("").is_err());
    }

    #[test]
    fn matches_github_release_assets_by_platform() {
        let assets = vec![
            GitHubReleaseAsset {
                name: "Flinx-v0.2.0-x64-setup.exe".into(),
                browser_download_url: "https://github.com/T1meMach1ne/flinx/releases/download/v0.2.0/Flinx-v0.2.0-x64-setup.exe".into(),
                size: 100,
            },
            GitHubReleaseAsset {
                name: "Flinx-v0.2.0-windows-portable.zip".into(),
                browser_download_url: "https://github.com/T1meMach1ne/flinx/releases/download/v0.2.0/Flinx-v0.2.0-windows-portable.zip".into(),
                size: 90,
            },
            GitHubReleaseAsset {
                name: "Flinx_0.2.0_aarch64.dmg".into(),
                browser_download_url: "https://github.com/T1meMach1ne/flinx/releases/download/v0.2.0/Flinx_0.2.0_aarch64.dmg".into(),
                size: 80,
            },
        ];
        assert_eq!(
            match_github_asset(&assets, "windows-x86_64-setup").unwrap().name,
            "Flinx-v0.2.0-x64-setup.exe"
        );
        assert_eq!(
            match_github_asset(&assets, "windows-x86_64-portable").unwrap().name,
            "Flinx-v0.2.0-windows-portable.zip"
        );
        assert_eq!(
            match_github_asset(&assets, "macos-aarch64-dmg").unwrap().name,
            "Flinx_0.2.0_aarch64.dmg"
        );
    }

    #[test]
    fn parses_remote_mirror_list_and_builds_deduped_candidates() {
        let raw = r#"{
            "mirrors": [
                "https://edgeone.gh-proxy.org",
                "javascript:alert(1)",
                "https://edgeone.gh-proxy.org/",
                "https://hk.gh-proxy.org/"
            ]
        }"#;
        let parsed = parse_remote_mirror_list(raw);
        assert_eq!(
            parsed,
            vec![
                "https://edgeone.gh-proxy.org/".to_string(),
                "https://hk.gh-proxy.org/".to_string(),
            ]
        );
        assert!(parse_remote_mirror_list("not json").is_empty());

        let candidates = build_candidate_prefixes(
            Some("https://hk.gh-proxy.org/"),
            "https://custom.example.com",
            &["https://extra.example.com/".to_string()],
        );
        assert_eq!(candidates[0], "https://hk.gh-proxy.org/");
        assert_eq!(candidates[1], "https://custom.example.com/");
        assert_eq!(candidates[2], "https://extra.example.com/");
        assert_eq!(candidates.last().map(String::as_str), Some(""));
        let unique_count = candidates
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len();
        assert_eq!(unique_count, candidates.len());
    }
}
