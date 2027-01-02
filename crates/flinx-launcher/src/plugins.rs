use crate::script_expects_args;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub title: String,
    pub keyword: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub shell: Option<String>,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub script: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub working_dir: Option<String>,
    #[serde(default)]
    pub live_query: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalPlugin {
    pub id: String,
    pub title: String,
    pub keyword: String,
    pub description: Option<String>,
    pub shell: String,
    pub mode: String,
    pub plugin_dir: String,
    pub resolved_script: String,
    pub resolved_working_dir: Option<String>,
    pub live_query: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PluginLoadErrorKind {
    MissingManifest,
    ReadManifestFailed,
    InvalidJson,
    MissingRequiredFields,
    DuplicateId,
    InvalidEntryPath,
    PathTraversal,
    EmptyScript,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginLoadError {
    pub dir_name: String,
    pub plugin_dir: String,
    pub kind: PluginLoadErrorKind,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct LocalPluginsScanResult {
    pub plugins: Vec<LocalPlugin>,
    pub errors: Vec<PluginLoadError>,
}

fn default_plugin_shell() -> String {
    if cfg!(windows) {
        "powershell".to_string()
    } else {
        "sh".to_string()
    }
}

fn normalize_plugin_mode(mode: Option<&str>) -> String {
    match mode
        .map(str::trim)
        .unwrap_or("script_filter")
        .to_lowercase()
        .as_str()
    {
        "text" => "text".to_string(),
        _ => "script_filter".to_string(),
    }
}

fn push_error(
    errors: &mut Vec<PluginLoadError>,
    dir_name: &str,
    subdir: &Path,
    kind: PluginLoadErrorKind,
    message: impl Into<String>,
) {
    errors.push(PluginLoadError {
        dir_name: dir_name.to_string(),
        plugin_dir: subdir.to_string_lossy().to_string(),
        kind,
        message: message.into(),
    });
}

/// 扫描 `<plugins_dir>/<name>/manifest.json`，同时返回有效插件与每条加载失败诊断。
pub fn scan_local_plugins(plugins_dir: &Path) -> LocalPluginsScanResult {
    if !plugins_dir.is_dir() {
        return LocalPluginsScanResult::default();
    }

    let Ok(entries) = std::fs::read_dir(plugins_dir) else {
        return LocalPluginsScanResult::default();
    };

    let mut subdirs: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .map(|name| !name.starts_with('.'))
                .unwrap_or(false)
        })
        .collect();
    subdirs.sort();

    let mut plugins = Vec::new();
    let mut errors = Vec::new();
    let mut seen_ids = HashSet::new();

    for subdir in subdirs {
        let dir_name = subdir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let manifest_path = subdir.join("manifest.json");
        if !manifest_path.is_file() {
            push_error(
                &mut errors,
                &dir_name,
                &subdir,
                PluginLoadErrorKind::MissingManifest,
                "目录中缺少 manifest.json",
            );
            continue;
        }

        let raw = match std::fs::read_to_string(&manifest_path) {
            Ok(content) => content,
            Err(err) => {
                push_error(
                    &mut errors,
                    &dir_name,
                    &subdir,
                    PluginLoadErrorKind::ReadManifestFailed,
                    format!("读取 manifest.json 失败：{err}"),
                );
                continue;
            }
        };

        let manifest = match serde_json::from_str::<PluginManifest>(&raw) {
            Ok(parsed) => parsed,
            Err(err) => {
                push_error(
                    &mut errors,
                    &dir_name,
                    &subdir,
                    PluginLoadErrorKind::InvalidJson,
                    format!("manifest.json 解析失败：{err}"),
                );
                continue;
            }
        };

        let id = manifest.id.trim().to_string();
        let title = manifest.title.trim().to_string();
        let keyword = manifest.keyword.trim().to_string();
        let mut missing = Vec::new();
        if id.is_empty() {
            missing.push("id");
        }
        if title.is_empty() {
            missing.push("title");
        }
        if keyword.is_empty() {
            missing.push("keyword");
        }
        if !missing.is_empty() {
            push_error(
                &mut errors,
                &dir_name,
                &subdir,
                PluginLoadErrorKind::MissingRequiredFields,
                format!("必填字段为空：{}", missing.join("、")),
            );
            continue;
        }

        if !seen_ids.insert(id.clone()) {
            push_error(
                &mut errors,
                &dir_name,
                &subdir,
                PluginLoadErrorKind::DuplicateId,
                format!("插件 id \"{id}\" 与其他插件重复"),
            );
            continue;
        }

        let resolved_script = if let Some(entry_rel) = manifest
            .entry
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let Ok(canon_subdir) = std::fs::canonicalize(&subdir) else {
                push_error(
                    &mut errors,
                    &dir_name,
                    &subdir,
                    PluginLoadErrorKind::InvalidEntryPath,
                    "无法解析插件目录路径",
                );
                continue;
            };
            let candidate = subdir.join(entry_rel);
            let Ok(canon_entry) = std::fs::canonicalize(&candidate) else {
                push_error(
                    &mut errors,
                    &dir_name,
                    &subdir,
                    PluginLoadErrorKind::InvalidEntryPath,
                    format!("入口脚本不存在：{entry_rel}"),
                );
                continue;
            };
            if !canon_entry.starts_with(&canon_subdir) {
                push_error(
                    &mut errors,
                    &dir_name,
                    &subdir,
                    PluginLoadErrorKind::PathTraversal,
                    format!("入口脚本 \"{entry_rel}\" 越出插件目录，已拒绝加载"),
                );
                continue;
            }
            if !canon_entry.is_file() {
                push_error(
                    &mut errors,
                    &dir_name,
                    &subdir,
                    PluginLoadErrorKind::InvalidEntryPath,
                    format!("入口路径不是文件：{entry_rel}"),
                );
                continue;
            }
            match std::fs::read_to_string(&canon_entry) {
                Ok(content) if !content.trim().is_empty() => content,
                Ok(_) => {
                    push_error(
                        &mut errors,
                        &dir_name,
                        &subdir,
                        PluginLoadErrorKind::EmptyScript,
                        format!("入口脚本内容为空：{entry_rel}"),
                    );
                    continue;
                }
                Err(err) => {
                    push_error(
                        &mut errors,
                        &dir_name,
                        &subdir,
                        PluginLoadErrorKind::InvalidEntryPath,
                        format!("读取入口脚本失败：{err}"),
                    );
                    continue;
                }
            }
        } else if let Some(inline_script) = manifest
            .script
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            inline_script.to_string()
        } else {
            push_error(
                &mut errors,
                &dir_name,
                &subdir,
                PluginLoadErrorKind::EmptyScript,
                "必须提供非空的 entry 或 script 字段",
            );
            continue;
        };

        let shell = manifest
            .shell
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(default_plugin_shell);

        let mode = normalize_plugin_mode(manifest.mode.as_deref());

        let resolved_working_dir = match manifest
            .working_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(wd) => {
                let p = Path::new(wd);
                if p.is_absolute() {
                    Some(wd.to_string())
                } else {
                    Some(subdir.join(p).to_string_lossy().to_string())
                }
            }
            None => Some(subdir.to_string_lossy().to_string()),
        };

        let live_query = manifest
            .live_query
            .unwrap_or_else(|| script_expects_args(&resolved_script));

        let description = manifest
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);

        plugins.push(LocalPlugin {
            id,
            title,
            keyword,
            description,
            shell,
            mode,
            plugin_dir: subdir.to_string_lossy().to_string(),
            resolved_script,
            resolved_working_dir,
            live_query,
        });
    }

    plugins.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.id.cmp(&b.id)));
    errors.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));

    LocalPluginsScanResult { plugins, errors }
}

pub fn load_local_plugins(plugins_dir: &Path) -> Vec<LocalPlugin> {
    scan_local_plugins(plugins_dir).plugins
}

/// 在 `<plugins_dir>/hello-flinx` 生成一个开箱即用的 Script Filter 示例插件。
pub fn scaffold_sample_plugin(plugins_dir: &Path) -> Result<LocalPlugin, String> {
    std::fs::create_dir_all(plugins_dir).map_err(|e| format!("创建插件目录失败：{e}"))?;

    let sample_dir = plugins_dir.join("hello-flinx");
    if sample_dir.exists() {
        return Err(format!(
            "示例插件目录已存在：{}（请直接修改或删除后重新生成）",
            sample_dir.to_string_lossy()
        ));
    }

    std::fs::create_dir_all(&sample_dir).map_err(|e| format!("创建示例插件目录失败：{e}"))?;

    let (shell, entry_name, script_body) = if cfg!(windows) {
        (
            "powershell",
            "run.ps1",
            r#"$q = "{{query}}".Trim()
$now = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
$items = @(
    @{
        id = "greeting"
        title = if ($q) { "Hello, $q" } else { "Hello, Flinx" }
        subtitle = "Enter 复制问候语 · Shift+Enter 直接粘贴"
        arg = if ($q) { "Hello, $q!" } else { "Hello, Flinx!" }
        action = "copy"
        badge = "示例"
        secondary_action = "paste"
        secondary_arg = if ($q) { "Hello, $q!" } else { "Hello, Flinx!" }
        secondary_label = "粘贴"
    }
    @{
        id = "timestamp"
        title = "当前时间：$now"
        subtitle = "复制当前本地时间戳"
        arg = $now
        action = "copy"
        badge = "时间"
        secondary_action = "paste"
        secondary_arg = $now
        secondary_label = "粘贴"
    }
)
@{ items = $items } | ConvertTo-Json -Depth 4 -Compress
"#,
        )
    } else {
        (
            "sh",
            "run.sh",
            r#"q='{{query}}'
now=$(date '+%Y-%m-%d %H:%M:%S')
if [ -n "$q" ]; then
  msg="Hello, $q!"
else
  msg="Hello, Flinx!"
fi
printf '{"items":[{"id":"greeting","title":"%s","subtitle":"Enter 复制 · Shift+Enter 粘贴","arg":"%s","action":"copy","badge":"示例","secondary_action":"paste","secondary_arg":"%s","secondary_label":"粘贴"},{"id":"timestamp","title":"当前时间：%s","subtitle":"复制当前本地时间","arg":"%s","action":"copy","badge":"时间","secondary_action":"paste","secondary_arg":"%s","secondary_label":"粘贴"}]}\n' "$msg" "$msg" "$msg" "$now" "$now" "$now"
"#,
        )
    };

    let manifest_json = format!(
        r#"{{
  "id": "hello-flinx",
  "title": "示例插件 (Hello Flinx)",
  "keyword": "hello",
  "description": "演示 Script Filter 实时查询与 Shift+Enter 次动作的本地插件模板",
  "shell": "{shell}",
  "entry": "{entry_name}",
  "mode": "script_filter",
  "live_query": true
}}
"#
    );

    if let Err(err) = std::fs::write(sample_dir.join(entry_name), script_body)
        .and_then(|_| std::fs::write(sample_dir.join("manifest.json"), manifest_json))
    {
        let _ = std::fs::remove_dir_all(&sample_dir);
        return Err(format!("写入示例插件文件失败：{err}"));
    }

    let scan = scan_local_plugins(plugins_dir);
    scan.plugins
        .into_iter()
        .find(|p| p.id == "hello-flinx")
        .ok_or_else(|| "示例插件已写入但加载校验失败".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn temp_plugins_root(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("flinx_plugins_{tag}_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_dir_returns_empty() {
        let missing = std::env::temp_dir().join(format!("flinx_nonexistent_{}", Uuid::new_v4()));
        let scan = scan_local_plugins(&missing);
        assert!(scan.plugins.is_empty());
        assert!(scan.errors.is_empty());
    }

    #[test]
    fn loads_entry_and_inline_plugins_and_infers_live_query() {
        let root = temp_plugins_root("valid");

        let p1 = root.join("alpha");
        std::fs::create_dir_all(&p1).unwrap();
        std::fs::write(p1.join("run.ps1"), "Write-Output '{{query}}'").unwrap();
        std::fs::write(
            p1.join("manifest.json"),
            r#"{
                "id": "alpha-plugin",
                "title": "Alpha Lookup",
                "keyword": "alpha",
                "description": "Search alpha",
                "shell": "powershell",
                "entry": "run.ps1",
                "mode": "script_filter"
            }"#,
        )
        .unwrap();

        let p2 = root.join("beta");
        std::fs::create_dir_all(&p2).unwrap();
        std::fs::write(
            p2.join("manifest.json"),
            r#"{
                "id": "beta-plugin",
                "title": "Beta Echo",
                "keyword": "beta",
                "script": "echo hello",
                "mode": "text"
            }"#,
        )
        .unwrap();

        let scan = scan_local_plugins(&root);
        assert!(scan.errors.is_empty());
        assert_eq!(scan.plugins.len(), 2);

        let alpha = scan
            .plugins
            .iter()
            .find(|p| p.id == "alpha-plugin")
            .unwrap();
        assert_eq!(alpha.title, "Alpha Lookup");
        assert_eq!(alpha.keyword, "alpha");
        assert_eq!(alpha.mode, "script_filter");
        assert_eq!(alpha.resolved_script, "Write-Output '{{query}}'");
        assert!(alpha.live_query);

        let beta = scan
            .plugins
            .iter()
            .find(|p| p.id == "beta-plugin")
            .unwrap();
        assert_eq!(beta.mode, "text");
        assert_eq!(beta.resolved_script, "echo hello");
        assert!(!beta.live_query);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reports_structured_errors_for_invalid_plugins_and_keeps_valid_ones() {
        let root = temp_plugins_root("diagnostics");

        let outside_file = root.join("secret.ps1");
        std::fs::write(&outside_file, "Write-Output 'SECRET'").unwrap();

        let evil = root.join("evil");
        std::fs::create_dir_all(&evil).unwrap();
        std::fs::write(
            evil.join("manifest.json"),
            r#"{
                "id": "evil",
                "title": "Evil",
                "keyword": "evil",
                "entry": "../secret.ps1"
            }"#,
        )
        .unwrap();

        let broken = root.join("broken");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("manifest.json"), "{ invalid json").unwrap();

        let no_manifest = root.join("empty-dir");
        std::fs::create_dir_all(&no_manifest).unwrap();

        let missing_fields = root.join("missing-fields");
        std::fs::create_dir_all(&missing_fields).unwrap();
        std::fs::write(
            missing_fields.join("manifest.json"),
            r#"{ "id": "", "title": "No ID", "keyword": "noid", "script": "echo 1" }"#,
        )
        .unwrap();

        let no_script = root.join("no-script");
        std::fs::create_dir_all(&no_script).unwrap();
        std::fs::write(
            no_script.join("manifest.json"),
            r#"{ "id": "noscript", "title": "No Script", "keyword": "ns" }"#,
        )
        .unwrap();

        let good = root.join("good-a");
        std::fs::create_dir_all(&good).unwrap();
        std::fs::write(
            good.join("manifest.json"),
            r#"{ "id": "good", "title": "Good Plugin", "keyword": "good", "script": "echo ok" }"#,
        )
        .unwrap();

        let dup = root.join("good-b");
        std::fs::create_dir_all(&dup).unwrap();
        std::fs::write(
            dup.join("manifest.json"),
            r#"{ "id": "good", "title": "Dup Plugin", "keyword": "good2", "script": "echo dup" }"#,
        )
        .unwrap();

        // 隐藏目录应被静默忽略，不产生报错
        let hidden = root.join(".git");
        std::fs::create_dir_all(&hidden).unwrap();

        let scan = scan_local_plugins(&root);
        assert_eq!(scan.plugins.len(), 1);
        assert_eq!(scan.plugins[0].id, "good");

        let err_by_dir = |name: &str| {
            scan.errors
                .iter()
                .find(|e| e.dir_name == name)
                .map(|e| &e.kind)
        };
        assert_eq!(err_by_dir("evil"), Some(&PluginLoadErrorKind::PathTraversal));
        assert_eq!(err_by_dir("broken"), Some(&PluginLoadErrorKind::InvalidJson));
        assert_eq!(
            err_by_dir("empty-dir"),
            Some(&PluginLoadErrorKind::MissingManifest)
        );
        assert_eq!(
            err_by_dir("missing-fields"),
            Some(&PluginLoadErrorKind::MissingRequiredFields)
        );
        assert_eq!(
            err_by_dir("no-script"),
            Some(&PluginLoadErrorKind::EmptyScript)
        );
        assert_eq!(err_by_dir("good-b"), Some(&PluginLoadErrorKind::DuplicateId));
        assert_eq!(err_by_dir(".git"), None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scaffolds_valid_sample_plugin_and_refuses_overwrite() {
        let root = temp_plugins_root("scaffold");

        let created = scaffold_sample_plugin(&root).expect("should create sample plugin");
        assert_eq!(created.id, "hello-flinx");
        assert_eq!(created.keyword, "hello");
        assert_eq!(created.mode, "script_filter");
        assert!(created.live_query);

        let second = scaffold_sample_plugin(&root);
        assert!(second.is_err());

        let _ = std::fs::remove_dir_all(&root);
    }
}
