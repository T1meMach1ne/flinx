use crate::{run_script_command, LauncherError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScriptFilterItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub arg: String,
    #[serde(default = "default_filter_action")]
    pub action: String,
    #[serde(default)]
    pub badge: Option<String>,
}

fn default_filter_action() -> String {
    "copy".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptFilterResult {
    pub items: Vec<ScriptFilterItem>,
    pub duration_ms: u128,
    pub stderr: String,
}

/// Parse stdout from a Script Filter plugin.
/// Accepts either `{ "items": [ ... ] }` (Alfred / Raycast style) or a top-level JSON array `[ ... ]`.
pub fn parse_script_filter_output(stdout: &str) -> Result<Vec<ScriptFilterItem>, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let val: Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("脚本输出不是合法 JSON（Script Filter 需要输出 JSON 数组或 {{\"items\": [...]}}）: {e}"))?;

    let arr = if let Some(items) = val.get("items").and_then(|v| v.as_array()) {
        items
    } else if let Some(direct) = val.as_array() {
        direct
    } else {
        return Err("Script Filter JSON 顶层必须是数组或包含 items 数组的对象".into());
    };

    let mut out = Vec::with_capacity(arr.len().min(200));
    for (idx, item) in arr.iter().take(200).enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let title = obj
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let Some(title) = title else {
            continue;
        };
        let id = obj
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("sf-{idx}"));
        let subtitle = obj
            .get("subtitle")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let arg = obj
            .get("arg")
            .and_then(|v| v.as_str())
            .map(String::from)
            .unwrap_or_else(|| title.clone());
        let raw_action = obj
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("copy")
            .trim()
            .to_lowercase();
        let action = match raw_action.as_str() {
            "copy" | "paste" | "open_url" | "open_path" => raw_action,
            _ => "copy".to_string(),
        };
        let badge = obj
            .get("badge")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        out.push(ScriptFilterItem {
            id,
            title,
            subtitle,
            arg,
            action,
            badge,
        });
    }

    Ok(out)
}

pub fn execute_script_filter(
    shell: &str,
    script: &str,
    working_dir: Option<&str>,
) -> Result<ScriptFilterResult, LauncherError> {
    let run = run_script_command(shell, script, working_dir)?;
    if run.exit_code != 0 && run.stdout.trim().is_empty() {
        return Err(LauncherError::Process(if run.stderr.trim().is_empty() {
            format!("脚本退出码 {}", run.exit_code)
        } else {
            run.stderr
        }));
    }
    let items = parse_script_filter_output(&run.stdout).map_err(LauncherError::Process)?;
    Ok(ScriptFilterResult {
        items,
        duration_ms: run.duration_ms,
        stderr: run.stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_object_items_and_direct_array() {
        let json_obj = r#"{
            "items": [
                { "title": "Prod API", "subtitle": "https://api.example.com", "arg": "https://api.example.com", "action": "open_url", "badge": "HTTPS" },
                { "id": "local", "title": "127.0.0.1", "subtitle": "Loopback" }
            ]
        }"#;
        let items = parse_script_filter_output(json_obj).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].action, "open_url");
        assert_eq!(items[0].badge.as_deref(), Some("HTTPS"));
        assert_eq!(items[1].id, "local");
        assert_eq!(items[1].arg, "127.0.0.1");
        assert_eq!(items[1].action, "copy");

        let json_arr = r#"[{"title": "NODE_ENV", "subtitle": "production", "arg": "production", "action": "paste"}]"#;
        let arr_items = parse_script_filter_output(json_arr).unwrap();
        assert_eq!(arr_items.len(), 1);
        assert_eq!(arr_items[0].action, "paste");
    }

    #[test]
    fn rejects_invalid_json_or_non_array() {
        assert!(parse_script_filter_output("plain text").is_err());
        assert!(parse_script_filter_output(r#"{"foo":"bar"}"#).is_err());
        assert_eq!(parse_script_filter_output("   ").unwrap().len(), 0);
    }
}
