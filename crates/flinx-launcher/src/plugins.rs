use crate::script_expects_args;
use serde::{Deserialize, Serialize};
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

fn default_plugin_shell() -> String {
    if cfg!(windows) {
        "powershell".to_string()
    } else {
        "sh".to_string()
    }
}

fn normalize_plugin_mode(mode: Option<&str>) -> String {
    match mode.map(str::trim).unwrap_or("script_filter").to_lowercase().as_str() {
        "text" => "text".to_string(),
        _ => "script_filter".to_string(),
    }
}

/// Scan `<plugins_dir>/<name>/manifest.json` and load all valid local plugins.
/// Missing directories or malformed/unsafe plugin manifests are silently skipped.
pub fn load_local_plugins(plugins_dir: &Path) -> Vec<LocalPlugin> {
    if !plugins_dir.is_dir() {
        return Vec::new();
    }

    let Ok(entries) = std::fs::read_dir(plugins_dir) else {
        return Vec::new();
    };

    let mut plugins = Vec::new();
    for entry in entries.flatten() {
        let subdir = entry.path();
        if !subdir.is_dir() {
            continue;
        }
        let manifest_path = subdir.join("manifest.json");
        if !manifest_path.is_file() {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<PluginManifest>(&raw) else {
            continue;
        };

        let id = manifest.id.trim().to_string();
        let title = manifest.title.trim().to_string();
        let keyword = manifest.keyword.trim().to_string();
        if id.is_empty() || title.is_empty() || keyword.is_empty() {
            continue;
        }

        let resolved_script = if let Some(entry_rel) = manifest
            .entry
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let Ok(canon_subdir) = std::fs::canonicalize(&subdir) else {
                continue;
            };
            let candidate = subdir.join(entry_rel);
            let Ok(canon_entry) = std::fs::canonicalize(&candidate) else {
                continue;
            };
            // Prevent path traversal outside the plugin's own directory
            if !canon_entry.starts_with(&canon_subdir) || !canon_entry.is_file() {
                continue;
            }
            match std::fs::read_to_string(&canon_entry) {
                Ok(content) if !content.trim().is_empty() => content,
                _ => continue,
            }
        } else if let Some(inline_script) = manifest
            .script
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            inline_script.to_string()
        } else {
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
    plugins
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
        assert!(load_local_plugins(&missing).is_empty());
    }

    #[test]
    fn loads_entry_and_inline_plugins_and_infers_live_query() {
        let root = temp_plugins_root("valid");

        // 1. Plugin with entry script containing {{query}} -> live_query auto-inferred as true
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

        // 2. Plugin with inline script, no args, explicit live_query: false, mode: text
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

        let loaded = load_local_plugins(&root);
        assert_eq!(loaded.len(), 2);

        let alpha = loaded.iter().find(|p| p.id == "alpha-plugin").unwrap();
        assert_eq!(alpha.title, "Alpha Lookup");
        assert_eq!(alpha.keyword, "alpha");
        assert_eq!(alpha.mode, "script_filter");
        assert_eq!(alpha.resolved_script, "Write-Output '{{query}}'");
        assert!(alpha.live_query);

        let beta = loaded.iter().find(|p| p.id == "beta-plugin").unwrap();
        assert_eq!(beta.mode, "text");
        assert_eq!(beta.resolved_script, "echo hello");
        assert!(!beta.live_query);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_path_traversal_and_skips_invalid_json() {
        let root = temp_plugins_root("security");

        // Secret file outside the plugin directory
        let outside_file = root.join("secret.ps1");
        std::fs::write(&outside_file, "Write-Output 'SECRET'").unwrap();

        // Malicious plugin attempting ../ traversal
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

        // Broken JSON plugin
        let broken = root.join("broken");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("manifest.json"), "{ invalid json").unwrap();

        // Valid sibling plugin should still load cleanly
        let good = root.join("good");
        std::fs::create_dir_all(&good).unwrap();
        std::fs::write(
            good.join("manifest.json"),
            r#"{
                "id": "good",
                "title": "Good Plugin",
                "keyword": "good",
                "script": "echo ok"
            }"#,
        )
        .unwrap();

        let loaded = load_local_plugins(&root);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "good");

        let _ = std::fs::remove_dir_all(&root);
    }
}
