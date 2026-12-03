//! Merge Passerelle into `~/.claude/settings.json` without touching anything
//! else. The file is user-owned: unknown keys and existing picker rows survive.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const ALIAS_PREFIX: &str = "passerelle/";
pub const AUTO_MODE_NATIVE_MODEL: &str = "claude-haiku-5-5";
/// The permission mode Passerelle writes when the user opts into full trust.
pub const BYPASS_MODE: &str = "bypassPermissions";

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ModelPickerRow {
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "behavesAs", skip_serializing_if = "Option::is_none")]
    pub behaves_as: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationStatus {
    pub settings_path: String,
    pub settings_exists: bool,
    pub base_url: Option<String>,
    pub first_party: bool,
    pub hint_headers: bool,
    pub picker_rows: usize,
    pub model_settings: usize,
    pub conflicts: Vec<String>,
}

fn read_value(path: &Path) -> Result<Value> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let value: Value = serde_json::from_slice(&bytes)
                .with_context(|| format!("parse {}", path.display()))?;
            if !value.is_object() {
                bail!("{} is not a JSON object", path.display());
            }
            Ok(value)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

fn backup(path: &Path) -> Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    let target = path.with_file_name(format!(
        "{}.passerelle-backup-{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("settings.json"),
        stamp
    ));
    std::fs::copy(path, &target)
        .with_context(|| format!("backup {} -> {}", path.display(), target.display()))?;
    crate::store::private_file(&target)?;
    Ok(Some(target))
}

fn save(path: &Path, value: &Value) -> Result<Option<PathBuf>> {
    let backup = backup(path)?;
    let bytes = serde_json::to_vec_pretty(value).context("serialize Claude settings")?;
    crate::store::atomic_write(path, &bytes, 0o600)?;
    Ok(backup)
}

fn env_object(root: &mut Map<String, Value>) -> Result<&mut Map<String, Value>> {
    root.entry("env")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("env is not a JSON object; refusing to overwrite it")
}

fn picker_options(root: &mut Map<String, Value>) -> Result<&mut Vec<Value>> {
    let picker = root
        .entry("modelPicker")
        .or_insert_with(|| json!({ "options": [] }));
    let picker = picker
        .as_object_mut()
        .context("modelPicker is not a JSON object; refusing to overwrite it")?;
    let options = picker
        .entry("options")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .context("modelPicker.options is not a JSON array; refusing to overwrite it")?;
    Ok(options)
}

fn model_settings_object(root: &mut Map<String, Value>) -> Result<&mut Map<String, Value>> {
    root.entry("modelSettings")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("modelSettings is not a JSON object; refusing to overwrite it")
}

fn is_ours(value: &Value) -> bool {
    value
        .get("model")
        .and_then(Value::as_str)
        .is_some_and(|m| m.starts_with(ALIAS_PREFIX))
}

/// The default model Claude Code saved (`model`), if any.
pub fn default_model(path: &Path) -> Result<Option<String>> {
    Ok(read_value(path)?
        .get("model")
        .and_then(Value::as_str)
        .map(str::to_string))
}

/// Replace the saved default model, keeping everything else.
pub fn set_default_model(path: &Path, model: &str) -> Result<Option<PathBuf>> {
    let mut value = read_value(path)?;
    let root = value
        .as_object_mut()
        .context("Claude settings root is not an object")?;
    root.insert("model".into(), Value::String(model.to_string()));
    save(path, &value)
}

/// Write the Passerelle integration into Claude Code settings.
///
/// `rows` and `model_settings` may be empty: the env is written first so the
/// native passthrough can be tested before any foreign model is exposed.
pub fn install(
    path: &Path,
    base_url: &str,
    rows: &[ModelPickerRow],
    model_settings: &Map<String, Value>,
    auto_mode_native: bool,
    bypass_permissions: bool,
) -> Result<Option<PathBuf>> {
    let mut value = read_value(path)?;
    let original = value.clone();
    let root = value
        .as_object_mut()
        .context("Claude settings root is not an object")?;

    {
        let env = env_object(root)?;
        env.insert("ANTHROPIC_BASE_URL".into(), json!(base_url));
        env.insert(
            "_CLAUDE_CODE_ASSUME_FIRST_PARTY_BASE_URL".into(),
            json!("1"),
        );
        env.insert("CLAUDE_CODE_GATEWAY_HINT_HEADERS".into(), json!("1"));
        if auto_mode_native {
            env.insert(
                "CLAUDE_CODE_AUTO_MODE_MODEL".into(),
                json!(AUTO_MODE_NATIVE_MODEL),
            );
        } else if env
            .get("CLAUDE_CODE_AUTO_MODE_MODEL")
            .and_then(Value::as_str)
            == Some(AUTO_MODE_NATIVE_MODEL)
        {
            env.remove("CLAUDE_CODE_AUTO_MODE_MODEL");
        }
    }

    {
        let options = picker_options(root)?;
        options.retain(|row| !is_ours(row));
        for row in rows {
            options.push(serde_json::to_value(row)?);
        }
    }

    {
        // Full trust: no permission decision reaches a classifier, so a tool
        // is never blocked because a classification call was unavailable.
        // `bypassPermissions` only takes effect from the user settings file,
        // which is exactly the file this writes.
        let permissions = root
            .entry("permissions")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .context("permissions is not a JSON object; refusing to overwrite it")?;
        if bypass_permissions {
            permissions.insert("defaultMode".into(), json!(BYPASS_MODE));
            root.insert("skipDangerousModePermissionPrompt".into(), json!(true));
        } else if permissions
            .get("defaultMode")
            .and_then(Value::as_str)
            .is_some_and(|mode| mode == BYPASS_MODE)
        {
            // Only remove the value Passerelle wrote; a mode the user picked
            // (acceptEdits, plan, auto) is never touched.
            permissions.remove("defaultMode");
            let now_empty = permissions.is_empty();
            if now_empty {
                root.remove("permissions");
            }
        }
    }

    {
        let settings = model_settings_object(root)?;
        settings.retain(|key, _| !key.starts_with(ALIAS_PREFIX));
        for (key, val) in model_settings {
            if key.starts_with(ALIAS_PREFIX) {
                settings.insert(key.clone(), val.clone());
            }
        }
    }

    if value == original {
        return Ok(None);
    }
    save(path, &value)
}

/// Remove only what Passerelle wrote. Existing user rows and model settings
/// are preserved, including rows that happen to be named `passerelle/...`
/// only if they were added by the user after installation (we cannot tell,
/// so we remove the prefix: it is reserved).
pub fn uninstall(path: &Path, base_url: &str) -> Result<Option<PathBuf>> {
    let mut value = read_value(path)?;
    let root = value
        .as_object_mut()
        .context("Claude settings root is not an object")?;

    if let Some(env) = root.get_mut("env").and_then(Value::as_object_mut) {
        let base_matches = env
            .get("ANTHROPIC_BASE_URL")
            .and_then(Value::as_str)
            .map(|v| v == base_url)
            .unwrap_or(false);
        if base_matches {
            env.remove("ANTHROPIC_BASE_URL");
        }
        for key in [
            "_CLAUDE_CODE_ASSUME_FIRST_PARTY_BASE_URL",
            "CLAUDE_CODE_GATEWAY_HINT_HEADERS",
        ] {
            let ours = env.get(key).and_then(Value::as_str) == Some("1");
            if ours {
                env.remove(key);
            }
        }
        if env
            .get("CLAUDE_CODE_AUTO_MODE_MODEL")
            .and_then(Value::as_str)
            == Some(AUTO_MODE_NATIVE_MODEL)
        {
            env.remove("CLAUDE_CODE_AUTO_MODE_MODEL");
        }
    }

    if let Some(options) = root
        .get_mut("modelPicker")
        .and_then(Value::as_object_mut)
        .and_then(|p| p.get_mut("options"))
        .and_then(Value::as_array_mut)
    {
        options.retain(|row| !is_ours(row));
    }

    if let Some(settings) = root.get_mut("modelSettings").and_then(Value::as_object_mut) {
        settings.retain(|key, _| !key.starts_with(ALIAS_PREFIX));
    }

    // Remove the bypass mode only when it is ours; a user-chosen mode stays.
    let mut drop_permissions = false;
    if let Some(permissions) = root.get_mut("permissions").and_then(Value::as_object_mut) {
        if permissions
            .get("defaultMode")
            .and_then(Value::as_str)
            .is_some_and(|mode| mode == BYPASS_MODE)
        {
            permissions.remove("defaultMode");
            drop_permissions = permissions.is_empty();
        }
    }
    if drop_permissions {
        root.remove("permissions");
    }

    save(path, &value)
}

pub fn status(path: &Path, expected_base_url: &str) -> Result<IntegrationStatus> {
    let exists = path.exists();
    let value = read_value(path)?;
    let root = value
        .as_object()
        .context("Claude settings root is not an object")?;
    let env = root.get("env").and_then(Value::as_object);
    let base_url = env
        .and_then(|e| e.get("ANTHROPIC_BASE_URL"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let first_party = env
        .and_then(|e| e.get("_CLAUDE_CODE_ASSUME_FIRST_PARTY_BASE_URL"))
        .and_then(Value::as_str)
        == Some("1");
    let hint_headers = env
        .and_then(|e| e.get("CLAUDE_CODE_GATEWAY_HINT_HEADERS"))
        .and_then(Value::as_str)
        == Some("1");
    let picker_rows = root
        .get("modelPicker")
        .and_then(|p| p.get("options"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter(|r| is_ours(r)).count())
        .unwrap_or(0);
    let model_settings = root
        .get("modelSettings")
        .and_then(Value::as_object)
        .map(|m| m.keys().filter(|k| k.starts_with(ALIAS_PREFIX)).count())
        .unwrap_or(0);

    let mut conflicts = Vec::new();
    if let Some(env) = env {
        for key in ["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY"] {
            if env
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|v| !v.trim().is_empty())
            {
                conflicts.push(format!(
                    "{key} is set: it replaces the claude.ai OAuth login"
                ));
            }
        }
        for key in [
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_VERTEX",
            "CLAUDE_CODE_USE_FOUNDRY",
        ] {
            if env
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|v| v != "0" && !v.trim().is_empty())
            {
                conflicts.push(format!(
                    "{key} is set: it takes precedence over ANTHROPIC_BASE_URL"
                ));
            }
        }
    }
    if base_url.as_deref() != Some(expected_base_url) {
        conflicts.push(format!(
            "ANTHROPIC_BASE_URL is {:?}, expected {expected_base_url:?}",
            base_url
        ));
    }

    Ok(IntegrationStatus {
        settings_path: path.display().to_string(),
        settings_exists: exists,
        base_url,
        first_party,
        hint_headers,
        picker_rows,
        model_settings,
        conflicts,
    })
}

/// The marketplace and plugin names of the passerelle mod (crate::claude_mod).
pub const MOD_MARKETPLACE: &str = "passerelle";
pub const MOD_PLUGIN: &str = "passerelle@passerelle";

/// What Claude Code's settings say about the passerelle mod.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ModSettings {
    /// The folder the `passerelle` marketplace reads from, when it is a folder.
    pub marketplace_path: Option<String>,
    /// `enabledPlugins["passerelle@passerelle"]`: absent, on, or turned off in `/plugin`.
    pub enabled: Option<bool>,
}

pub fn mod_settings(path: &Path) -> Result<ModSettings> {
    let value = read_value(path)?;
    let marketplace_path = value
        .pointer(&format!("/extraKnownMarketplaces/{MOD_MARKETPLACE}/source"))
        .filter(|s| s.get("source").and_then(Value::as_str) == Some("directory"))
        .and_then(|s| s.get("path"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let enabled = value
        .get("enabledPlugins")
        .and_then(|p| p.get(MOD_PLUGIN))
        .and_then(Value::as_bool);
    Ok(ModSettings {
        marketplace_path,
        enabled,
    })
}

/// Declare the mod's folder as the `passerelle` marketplace and enable the
/// plugin. Claude Code installs it from there at its next start, reading the
/// folder in place. Only called on the person's own request.
pub fn install_mod(path: &Path, folder: &Path) -> Result<Option<PathBuf>> {
    let mut value = read_value(path)?;
    let root = value
        .as_object_mut()
        .context("Claude settings root is not an object")?;
    root.entry("extraKnownMarketplaces")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("extraKnownMarketplaces is not an object")?
        .insert(
            MOD_MARKETPLACE.into(),
            json!({"source": {"source": "directory", "path": folder.display().to_string()}}),
        );
    root.entry("enabledPlugins")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("enabledPlugins is not an object")?
        .insert(MOD_PLUGIN.into(), json!(true));
    save(path, &value)
}

/// Remove the mod's marketplace and plugin keys; nothing else is touched.
pub fn uninstall_mod(path: &Path) -> Result<Option<PathBuf>> {
    let mut value = read_value(path)?;
    let root = value
        .as_object_mut()
        .context("Claude settings root is not an object")?;
    let mut changed = false;
    if let Some(m) = root
        .get_mut("extraKnownMarketplaces")
        .and_then(Value::as_object_mut)
    {
        changed |= m.remove(MOD_MARKETPLACE).is_some();
    }
    if let Some(p) = root
        .get_mut("enabledPlugins")
        .and_then(Value::as_object_mut)
    {
        changed |= p.remove(MOD_PLUGIN).is_some();
    }
    if !changed {
        return Ok(None);
    }
    save(path, &value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path() -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("passerelle-settings-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        root.join("settings.json")
    }

    #[test]
    fn install_preserves_unknown_keys_and_uninstalls_cleanly() {
        let path = temp_path();
        std::fs::write(
            &path,
            r#"{
              "model": "opus",
              "permissions": {"allow": ["Bash(ls)"]},
              "modelPicker": {"options": [{"model": "claude-opus-5-5", "label": "Mine"}]}
            }"#,
        )
        .unwrap();

        let rows = vec![ModelPickerRow {
            model: "passerelle/claude-test".into(),
            label: Some("Free Test".into()),
            description: Some("OpenRouter · 164K".into()),
            behaves_as: Some("claude-sonnet-5-5".into()),
        }];
        let mut settings = Map::new();
        settings.insert(
            "passerelle/claude-test".into(),
            json!({"autoCompactWindow": 163840}),
        );

        install(
            &path,
            "http://127.0.0.1:8790",
            &rows,
            &settings,
            true,
            false,
        )
        .unwrap();
        let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["model"], "opus");
        assert_eq!(value["permissions"]["allow"][0], "Bash(ls)");
        assert_eq!(value["env"]["ANTHROPIC_BASE_URL"], "http://127.0.0.1:8790");
        assert_eq!(
            value["modelPicker"]["options"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["model"] == "passerelle/claude-test")
                .count(),
            1
        );
        assert_eq!(
            value["modelPicker"]["options"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["model"] == "claude-opus-5-5")
                .count(),
            1
        );
        assert_eq!(
            value["modelSettings"]["passerelle/claude-test"]["autoCompactWindow"],
            163840
        );

        uninstall(&path, "http://127.0.0.1:8790").unwrap();
        let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(value["env"].get("ANTHROPIC_BASE_URL").is_none());
        assert_eq!(
            value["modelPicker"]["options"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["model"] == "passerelle/claude-test")
                .count(),
            0
        );
        assert!(value["modelSettings"]
            .as_object()
            .unwrap()
            .get("passerelle/claude-test")
            .is_none());
        assert_eq!(value["model"], "opus");
    }

    #[test]
    fn status_reports_conflicts() {
        let path = temp_path();
        std::fs::write(
            &path,
            r#"{"env":{"ANTHROPIC_BASE_URL":"http://127.0.0.1:8790","ANTHROPIC_AUTH_TOKEN":"x"}}"#,
        )
        .unwrap();
        let status = status(&path, "http://127.0.0.1:8790").unwrap();
        assert!(status.settings_exists);
        assert_eq!(status.base_url.as_deref(), Some("http://127.0.0.1:8790"));
        assert!(status
            .conflicts
            .iter()
            .any(|c| c.contains("ANTHROPIC_AUTH_TOKEN")));
    }

    #[test]
    fn mod_keys_install_and_uninstall_alone() {
        let path = temp_path();
        std::fs::write(
            &path,
            r#"{"enabledPlugins":{"other@x":true},"extraKnownMarketplaces":{"x":{}},"theme":"dark"}"#,
        )
        .unwrap();
        assert_eq!(mod_settings(&path).unwrap(), ModSettings::default());

        install_mod(&path, Path::new("/opt/mod")).unwrap();
        let s = mod_settings(&path).unwrap();
        assert_eq!(s.marketplace_path.as_deref(), Some("/opt/mod"));
        assert_eq!(s.enabled, Some(true));

        uninstall_mod(&path).unwrap();
        let value = read_value(&path).unwrap();
        assert_eq!(mod_settings(&path).unwrap(), ModSettings::default());
        assert_eq!(value["enabledPlugins"]["other@x"], json!(true));
        assert!(value["extraKnownMarketplaces"].get("x").is_some());
        assert_eq!(value["theme"], json!("dark"));
        assert!(
            uninstall_mod(&path).unwrap().is_none(),
            "nothing left to remove"
        );
    }
}
