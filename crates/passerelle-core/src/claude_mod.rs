//! The passerelle mod for Claude Code: a plugin that gives third-party models
//! the Claude Code know-how Claude models learn in training (full system
//! prompt, field manual, runtime coaching). Its source lives in
//! `integrations/claude-code/`; this module embeds it in the binary, so an
//! installed Passerelle carries the mod of its own version.
//!
//! Installing writes the files to `<state>/claude-code/` and declares that
//! folder as the `passerelle` marketplace in Claude Code's settings, with the
//! plugin enabled: Claude Code installs it at its next start and reads the
//! folder in place, so a Passerelle update only rewrites the folder. Nothing
//! is installed without the person asking; a mod they turned off in
//! `/plugin` is never turned back on.

use crate::config::Settings;
use crate::paths::Paths;
use crate::settings::claude;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

macro_rules! bundled {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_str!(concat!("../../../integrations/claude-code/", $path)))),*]
    };
}

/// Every file of the mod, relative to the marketplace folder. Tests stay in
/// the repository.
const FILES: &[(&str, &str)] = bundled![
    ".claude-plugin/marketplace.json",
    "passerelle/.claude-plugin/plugin.json",
    "passerelle/hooks/hooks.json",
    "passerelle/hooks/register.ts",
    "passerelle/hooks/catalog.ts",
    "passerelle/hooks/coach.ts",
    "passerelle/hooks/manual.ts",
    "passerelle/hooks/confirm.ts",
    "passerelle/skills/claude-code-handbook/SKILL.md",
    "passerelle/skills/claude-code-handbook/references/cli-and-headless.md",
    "passerelle/skills/claude-code-handbook/references/hooks.md",
    "passerelle/skills/claude-code-handbook/references/mcp.md",
    "passerelle/skills/claude-code-handbook/references/memory.md",
    "passerelle/skills/claude-code-handbook/references/models-and-context.md",
    "passerelle/skills/claude-code-handbook/references/mods.md",
    "passerelle/skills/claude-code-handbook/references/plugins-and-marketplaces.md",
    "passerelle/skills/claude-code-handbook/references/settings-and-permissions.md",
    "passerelle/skills/claude-code-handbook/references/skills-and-commands.md",
    "passerelle/skills/claude-code-handbook/references/subagents.md",
    "passerelle/skills/claude-code-handbook/references/ui-and-shortcuts.md",
];

const PLUGIN_JSON: &str = "passerelle/.claude-plugin/plugin.json";

/// The Claude Code release the mod's hooks were verified on.
pub const VERIFIED_ON: (u64, u64, u64) = (2, 1, 334);

/// The version of the mod this binary carries.
pub fn bundled_version() -> String {
    let manifest = FILES
        .iter()
        .find(|(path, _)| *path == PLUGIN_JSON)
        .map(|(_, text)| *text)
        .unwrap_or("{}");
    version_of(manifest).unwrap_or_default()
}

fn version_of(manifest: &str) -> Option<String> {
    serde_json::from_str::<Value>(manifest)
        .ok()?
        .get("version")?
        .as_str()
        .map(str::to_string)
}

/// Where the mod is written: the marketplace folder Claude Code reads.
pub fn folder(paths: &Paths) -> PathBuf {
    paths.state.join("claude-code")
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModState {
    /// Not declared in Claude Code's settings.
    Absent,
    /// Declared and enabled, folder up to date.
    Installed,
    /// Declared, but turned off in `/plugin`: the person's last word.
    Disabled,
    /// Declared, but the folder is missing or differs from this binary's mod.
    Stale,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModStatus {
    pub state: ModState,
    pub installed: bool,
    pub enabled: bool,
    /// The version in the folder, when there is one.
    pub version: Option<String>,
    pub bundled_version: String,
    /// Whether the GUI offers the mod (`[claude_mod] prompt`).
    pub prompt: bool,
    pub folder: String,
}

/// True when the folder holds exactly this binary's files.
fn folder_matches(folder: &Path) -> bool {
    FILES.iter().all(|(path, text)| {
        std::fs::read_to_string(folder.join(path)).is_ok_and(|on_disk| on_disk == *text)
    })
}

pub fn status(paths: &Paths, config: &Settings) -> Result<ModStatus> {
    let folder = folder(paths);
    let settings = claude::mod_settings(&paths.claude_settings_file())?;
    let ours = settings
        .marketplace_path
        .as_deref()
        .is_some_and(|p| Path::new(p) == folder);
    let installed = ours && settings.enabled.is_some();
    let enabled = installed && settings.enabled == Some(true);
    let version = std::fs::read_to_string(folder.join(PLUGIN_JSON))
        .ok()
        .and_then(|text| version_of(&text));
    let state = if !installed {
        ModState::Absent
    } else if !folder_matches(&folder) {
        ModState::Stale
    } else if enabled {
        ModState::Installed
    } else {
        ModState::Disabled
    };
    Ok(ModStatus {
        state,
        installed,
        enabled,
        version,
        bundled_version: bundled_version(),
        prompt: config.claude_mod.prompt,
        folder: folder.display().to_string(),
    })
}

/// Write the mod's files, replacing the folder whole so no file of an older
/// version stays behind.
pub fn write_folder(folder: &Path) -> Result<()> {
    let parent = folder.parent().context("mod folder has no parent")?;
    std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    let staging = folder.with_extension(format!("new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    for (path, text) in FILES {
        let target = staging.join(path);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        std::fs::write(&target, text).with_context(|| format!("write {}", target.display()))?;
    }
    if folder.exists() {
        std::fs::remove_dir_all(folder)
            .with_context(|| format!("remove old {}", folder.display()))?;
    }
    std::fs::rename(&staging, folder)
        .with_context(|| format!("rename {} -> {}", staging.display(), folder.display()))?;
    Ok(())
}

/// Install on the person's request: write the folder, declare it, enable it.
pub fn install(paths: &Paths, config: &Settings) -> Result<Value> {
    let folder = folder(paths);
    write_folder(&folder)?;
    let backup = claude::install_mod(&paths.claude_settings_file(), &folder)?;
    Ok(json!({
        "ok": true,
        "status": status(paths, config)?,
        "backup": backup.map(|b| b.display().to_string()),
        "next": "New Claude Code sessions load the mod; in an open one, run /reload-plugins.",
    }))
}

/// Uninstall: let Claude Code forget its installed copy when its CLI is at
/// hand, then remove the settings keys and the folder whatever it answered.
pub fn uninstall(paths: &Paths, config: &Settings, cli: Option<&Path>) -> Result<Value> {
    let mut actions = Vec::new();
    if let Some(cli) = cli {
        for args in [
            &[
                "plugin",
                "uninstall",
                claude::MOD_PLUGIN,
                "--scope",
                "user",
                "--json",
            ][..],
            &[
                "plugin",
                "marketplace",
                "remove",
                claude::MOD_MARKETPLACE,
                "--json",
            ][..],
        ] {
            match run_cli(cli, &paths.claude_config, args) {
                Ok(()) => actions.push(format!("claude {}", args[..args.len() - 1].join(" "))),
                Err(e) => actions.push(format!("claude {}: {e:#}", args[1])),
            }
        }
    }
    if let Some(backup) = claude::uninstall_mod(&paths.claude_settings_file())? {
        actions.push(format!("backup {}", backup.display()));
    }
    let folder = folder(paths);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).with_context(|| format!("remove {}", folder.display()))?;
        actions.push(format!("removed {}", folder.display()));
    }
    Ok(json!({"ok": true, "actions": actions, "status": status(paths, config)?}))
}

/// At daemon start: an installed mod whose folder differs from this binary's
/// is rewritten. The person agreed to the mod, not to one version of it. The
/// settings are left alone, so a mod turned off stays off.
pub fn refresh(paths: &Paths) -> Result<bool> {
    let folder = folder(paths);
    let settings = claude::mod_settings(&paths.claude_settings_file())?;
    let ours = settings
        .marketplace_path
        .as_deref()
        .is_some_and(|p| Path::new(p) == folder);
    if !ours || folder_matches(&folder) {
        return Ok(false);
    }
    write_folder(&folder)?;
    Ok(true)
}

/// The `claude` executable, when it can be found.
pub fn find_cli(paths: &Paths) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "claude.exe"
    } else {
        "claude"
    };
    let from_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|dir| dir.join(name));
    let known = [
        paths.home.join(".local").join("bin").join(name),
        paths.home.join(".claude").join("local").join(name),
    ];
    from_path.chain(known).find(|p| p.is_file())
}

fn run_cli(cli: &Path, claude_config: &Path, args: &[&str]) -> Result<()> {
    let mut child = Command::new(cli)
        .args(args)
        .env("CLAUDE_CONFIG_DIR", claude_config)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .with_context(|| format!("run {}", cli.display()))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            bail!("exited with {status}");
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            bail!("timed out");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Control methods `mod.*`.
pub async fn dispatch(
    state: &crate::state::SharedState,
    method: &str,
    params: &Value,
) -> Result<Value> {
    let (paths, config) = {
        let st = state.read().expect("state lock");
        (st.paths.clone(), st.config.clone())
    };
    match method {
        "mod.status" => Ok(serde_json::to_value(status(&paths, &config)?)?),
        "mod.install" => install(&paths, &config),
        "mod.uninstall" => {
            tokio::task::spawn_blocking(move || {
                let cli = find_cli(&paths);
                uninstall(&paths, &config, cli.as_deref())
            })
            .await?
        }
        "mod.prompt" => {
            let enabled = params
                .get("enabled")
                .and_then(Value::as_bool)
                .context("mod.prompt needs enabled")?;
            let mut st = state.write().expect("state lock");
            st.config.claude_mod.prompt = enabled;
            st.config.save(&st.paths.config_file())?;
            Ok(json!({"prompt": enabled}))
        }
        _ => bail!("unknown method {method}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> Paths {
        Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-mod-test-{}", uuid::Uuid::new_v4())),
        )
    }

    #[test]
    fn the_bundle_is_a_marketplace_with_the_plugin() {
        let market: Value = serde_json::from_str(FILES[0].1).unwrap();
        assert_eq!(market["name"], claude::MOD_MARKETPLACE);
        assert_eq!(market["plugins"][0]["source"], "./passerelle");
        assert!(!bundled_version().is_empty());
        let hooks: Value = serde_json::from_str(
            FILES
                .iter()
                .find(|(p, _)| p.ends_with("hooks.json"))
                .unwrap()
                .1,
        )
        .unwrap();
        assert_eq!(hooks["modules"][0], "./register.ts");
    }

    #[test]
    fn install_refresh_disable_uninstall() {
        let paths = paths();
        let config = Settings::default();
        assert_eq!(status(&paths, &config).unwrap().state, ModState::Absent);
        assert!(
            !refresh(&paths).unwrap(),
            "nothing to refresh before install"
        );

        install(&paths, &config).unwrap();
        let st = status(&paths, &config).unwrap();
        assert_eq!(st.state, ModState::Installed);
        assert_eq!(st.version.as_deref(), Some(bundled_version().as_str()));

        // An older version on disk is rewritten at daemon start.
        let register = folder(&paths).join("passerelle/hooks/register.ts");
        std::fs::write(&register, "old").unwrap();
        std::fs::write(folder(&paths).join("passerelle/stale.ts"), "x").unwrap();
        assert_eq!(status(&paths, &config).unwrap().state, ModState::Stale);
        assert!(refresh(&paths).unwrap());
        assert_eq!(status(&paths, &config).unwrap().state, ModState::Installed);
        assert!(!folder(&paths).join("passerelle/stale.ts").exists());

        // Turned off in /plugin: reported, and refresh leaves it off.
        let settings = paths.claude_settings_file();
        let mut value: Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        value["enabledPlugins"][claude::MOD_PLUGIN] = json!(false);
        std::fs::write(&settings, value.to_string()).unwrap();
        refresh(&paths).unwrap();
        assert_eq!(status(&paths, &config).unwrap().state, ModState::Disabled);

        uninstall(&paths, &config, None).unwrap();
        assert_eq!(status(&paths, &config).unwrap().state, ModState::Absent);
        assert!(!folder(&paths).exists());
    }
}
