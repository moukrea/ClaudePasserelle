//! Install the daemon as a user service and wire Claude Code to it.
//!
//! Where the programs go:
//!   Linux    ~/.local/bin/passerelle, ~/.local/bin/passerelle-app, a desktop entry
//!   macOS    ~/Applications/Claude Passerelle.app (put there by dist/install.sh), the
//!            command linked from ~/.local/bin/passerelle
//!   Windows  %LOCALAPPDATA%\Programs\ClaudePasserelle, a Start menu shortcut
//! The service itself is in `service.rs`.

use crate::catalog::CatalogCache;
use crate::config::Settings;
use crate::hosts::Hosts;
use crate::paths::Paths;
use crate::settings::claude;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct InstallOptions {
    pub no_service: bool,
    pub settings_only: bool,
    pub dry_run: bool,
    pub listen: Option<String>,
}

pub async fn install(paths: &Paths, config: &mut Settings, opts: &InstallOptions) -> Result<Value> {
    paths.ensure()?;
    if let Some(listen) = &opts.listen {
        config.proxy.listen = listen.clone();
        if !opts.dry_run {
            config.save(&paths.config_file())?;
        }
    }
    let base_url = config.base_url();
    let mut actions = Vec::new();

    if opts.dry_run {
        actions.push(format!("write {}", paths.config_file().display()));
        if !opts.settings_only {
            actions.push("install binary and user service".to_string());
        }
        actions.push(format!(
            "write {} (ANTHROPIC_BASE_URL={base_url})",
            paths.claude_settings_file().display()
        ));
        return Ok(json!({"dry_run": true, "actions": actions}));
    }

    if !opts.settings_only && !opts.no_service {
        // Windows cannot replace a running program: stop the old service first.
        #[cfg(windows)]
        crate::service::stop(paths).ok();
        install_binary(&mut actions)?;
        install_app(&mut actions)?;
        crate::service::install(paths, &mut actions)?;
        crate::proxy::wait_healthy(&base_url, Duration::from_secs(10))
            .await
            .context("service did not become healthy; Claude settings were not modified")?;
    } else {
        actions.push("service install skipped".into());
    }

    // The running daemon writes `/model` itself: it holds the ranking, so the
    // tier rows are kept. Built here, from the files alone, they would be
    // lost at every install and update.
    if crate::control::call(paths, "picker.apply", json!({}))
        .await
        .is_ok()
    {
        actions.push("model picker written by the service".into());
        let status = claude::status(&paths.claude_settings_file(), &base_url)?;
        if !crate::claude_mod::status(paths, config)?.installed {
            actions.push(
                "Claude Code mod available for third-party models: passerelle mod install".into(),
            );
        }
        return Ok(json!({
            "ok": true,
            "base_url": base_url,
            "settings": status,
            "actions": actions,
        }));
    }

    let build = {
        let hosts = Hosts::load(&paths.hosts_file())?;
        let catalog = CatalogCache::load(&paths.models_cache())?;
        crate::projection::build(&hosts, &catalog, &config.picker)
    };
    let model_settings: serde_json::Map<String, serde_json::Value> = build
        .model_settings
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let backup = claude::install(
        &paths.claude_settings_file(),
        &base_url,
        &build.rows,
        &model_settings,
        config.safety.auto_mode_native,
        config.safety.bypass_permissions,
    )?;
    if let Some(backup) = backup {
        actions.push(format!("backup {}", backup.display()));
    }
    let status = claude::status(&paths.claude_settings_file(), &base_url)?;
    // The mod is the person's choice: say it exists, install nothing.
    if !crate::claude_mod::status(paths, config)?.installed {
        actions.push(
            "Claude Code mod available for third-party models: passerelle mod install".into(),
        );
    }
    Ok(json!({
        "ok": true,
        "base_url": base_url,
        "settings": status,
        "actions": actions,
    }))
}

pub async fn uninstall(paths: &Paths, config: &Settings, opts: &InstallOptions) -> Result<Value> {
    let mut actions = Vec::new();
    if !opts.settings_only {
        if let Err(e) = crate::service::uninstall(paths, &mut actions) {
            actions.push(format!("service removal warning: {e:#}"));
        }
        uninstall_app(&mut actions);
    }
    let cli = crate::claude_mod::find_cli(paths);
    let removed = crate::claude_mod::uninstall(paths, config, cli.as_deref())?;
    if let Some(done) = removed["actions"].as_array() {
        actions.extend(done.iter().filter_map(Value::as_str).map(String::from));
    }
    claude::uninstall(&paths.claude_settings_file(), &config.base_url())?;
    actions.push(format!(
        "removed Claude Passerelle keys from {}",
        paths.claude_settings_file().display()
    ));
    Ok(json!({"ok": true, "actions": actions}))
}

fn replace_file(source: &Path, target: &Path) -> Result<()> {
    let tmp = target.with_extension(format!("new-{}", std::process::id()));
    std::fs::copy(source, &tmp)
        .with_context(|| format!("copy {} -> {}", source.display(), tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    // A running program cannot be overwritten on Windows, but it can be
    // renamed out of the way.
    #[cfg(windows)]
    if target.exists() {
        let old = target.with_extension("old");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(target, &old);
    }
    std::fs::rename(&tmp, target)
        .with_context(|| format!("rename {} -> {}", tmp.display(), target.display()))?;
    Ok(())
}

/// `name` with the platform's program suffix.
pub fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

pub(crate) fn home_dir() -> PathBuf {
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(key)
        .or_else(|| std::env::var_os("HOME"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Where `passerelle` and `passerelle-app` are installed (the command's folder
/// on macOS, where the real programs stay in the app bundle).
pub fn bin_dir() -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join("AppData").join("Local"))
            .join("Programs")
            .join("ClaudePasserelle")
    } else {
        home_dir().join(".local").join("bin")
    }
}

/// The app bundle this program runs from (`…/Claude Passerelle.app/Contents/MacOS/passerelle`).
#[cfg(target_os = "macos")]
fn bundle_dir() -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let macos = current.parent()?;
    let bundle = macos.parent()?.parent()?;
    (bundle.extension().is_some_and(|e| e == "app") && macos.ends_with("Contents/MacOS"))
        .then(|| bundle.to_path_buf())
}

/// The daemon the service runs: the installed copy, or on macOS the one inside
/// the app bundle.
pub fn daemon_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Some(bundle) = bundle_dir() {
        return bundle.join("Contents").join("MacOS").join("passerelle");
    }
    bin_dir().join(exe("passerelle"))
}

/// The app next to the daemon.
pub fn app_path() -> PathBuf {
    daemon_path().with_file_name(exe("passerelle-app"))
}

fn install_binary(actions: &mut Vec<String>) -> Result<()> {
    let current = std::env::current_exe().context("resolve current binary")?;
    let bin_dir = bin_dir();
    let target = bin_dir.join(exe("passerelle"));
    std::fs::create_dir_all(&bin_dir)?;
    #[cfg(target_os = "macos")]
    if bundle_dir().is_some() {
        // The program stays in the bundle; the command is a link to it.
        let _ = std::fs::remove_file(&target);
        std::os::unix::fs::symlink(&current, &target)
            .with_context(|| format!("link {}", target.display()))?;
        actions.push(format!(
            "linked {} -> {}",
            target.display(),
            current.display()
        ));
        return Ok(());
    }
    if current != target {
        replace_file(&current, &target)?;
        actions.push(format!("installed {}", target.display()));
    } else {
        actions.push(format!("binary already at {}", target.display()));
    }
    #[cfg(windows)]
    add_to_user_path(&bin_dir, actions);
    Ok(())
}

fn install_app(actions: &mut Vec<String>) -> Result<()> {
    #[cfg(target_os = "macos")]
    if bundle_dir().is_some() {
        actions.push("app already in its bundle".into());
        return Ok(());
    }
    let current = std::env::current_exe().context("resolve current binary")?;
    let Some(parent) = current.parent() else {
        actions.push("GUI binary not found next to the daemon".into());
        return Ok(());
    };
    let source = parent.join(exe("passerelle-app"));
    let target = bin_dir().join(exe("passerelle-app"));
    if source != target {
        if !source.exists() {
            actions.push("GUI binary not found next to the daemon; install it separately".into());
            return Ok(());
        }
        std::fs::create_dir_all(bin_dir())?;
        replace_file(&source, &target)?;
        actions.push(format!("installed {}", target.display()));
    }
    launcher(&target, actions)
}

/// The desktop entry and its icon.
#[cfg(target_os = "linux")]
fn launcher(app: &Path, actions: &mut Vec<String>) -> Result<()> {
    // The brand icon (tools/make-icons.py), named in the desktop entry.
    let icons = home_dir()
        .join(".local")
        .join("share")
        .join("icons")
        .join("hicolor");
    for (dir, name, bytes) in [
        (
            "256x256/apps",
            "claude-passerelle.png",
            &include_bytes!("../../../assets/icon-256.png")[..],
        ),
        (
            "scalable/apps",
            "claude-passerelle.svg",
            &include_bytes!("../../../assets/icon.svg")[..],
        ),
    ] {
        let folder = icons.join(dir);
        std::fs::create_dir_all(&folder)?;
        crate::store::atomic_write(&folder.join(name), bytes, 0o644)?;
        // The icon's name before the app became Claude Passerelle.
        let _ = std::fs::remove_file(folder.join(name.trim_start_matches("claude-")));
    }

    let desktop_dir = home_dir().join(".local").join("share").join("applications");
    crate::store::private_dir(&desktop_dir)?;
    let desktop = desktop_dir.join("claude-passerelle.desktop");
    // The entry's name before the app became Claude Passerelle.
    let _ = std::fs::remove_file(desktop_dir.join("passerelle.desktop"));
    let content = format!(
        "[Desktop Entry]\nType=Application\nName=Claude Passerelle\nGenericName=Model router for Claude Code\nComment=Give Claude Code more models, with tiers that take over when your quota runs out\nExec={}\nIcon=claude-passerelle\nTerminal=false\nCategories=Utility;Development;\nStartupWMClass=claude-passerelle\n",
        app.display()
    );
    crate::store::atomic_write(&desktop, content.as_bytes(), 0o644)?;
    actions.push(format!("wrote {}", desktop.display()));
    Ok(())
}

/// A Start menu shortcut.
#[cfg(windows)]
fn launcher(app: &Path, actions: &mut Vec<String>) -> Result<()> {
    let lnk = start_menu_shortcut();
    let quote = |p: &Path| p.display().to_string().replace('\'', "''");
    let script = format!(
        "$s = (New-Object -ComObject WScript.Shell).CreateShortcut('{lnk}'); $s.TargetPath = '{app}'; $s.WorkingDirectory = '{dir}'; $s.IconLocation = '{app},0'; $s.Description = 'Give Claude Code more models'; $s.Save()",
        lnk = quote(&lnk),
        app = quote(app),
        dir = quote(app.parent().unwrap_or(app)),
    );
    crate::service::run(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )?;
    actions.push(format!("wrote {}", lnk.display()));
    Ok(())
}

#[cfg(not(any(target_os = "linux", windows)))]
fn launcher(_app: &Path, _actions: &mut Vec<String>) -> Result<()> {
    Ok(())
}

#[cfg(windows)]
fn start_menu_shortcut() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join("AppData").join("Roaming"))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Claude Passerelle.lnk")
}

/// Put the install folder on the user's PATH, for the `passerelle` command.
#[cfg(windows)]
fn add_to_user_path(dir: &Path, actions: &mut Vec<String>) {
    let dir = dir.display().to_string().replace('\'', "''");
    let script = format!(
        "$d = '{dir}'; $p = [Environment]::GetEnvironmentVariable('Path', 'User'); if (-not (($p -split ';') -contains $d)) {{ [Environment]::SetEnvironmentVariable('Path', ((@($p, $d) | Where-Object {{ $_ }}) -join ';'), 'User'); 'added' }}"
    );
    if let Ok(out) = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
    {
        if String::from_utf8_lossy(&out.stdout).contains("added") {
            actions.push(format!("added {dir} to your PATH"));
        }
    }
}

fn uninstall_app(actions: &mut Vec<String>) {
    #[cfg(target_os = "linux")]
    {
        let _ = std::fs::remove_file(bin_dir().join("passerelle-app"));
        let applications = home_dir().join(".local").join("share").join("applications");
        let _ = std::fs::remove_file(applications.join("passerelle.desktop"));
        let _ = std::fs::remove_file(applications.join("claude-passerelle.desktop"));
        let icons = home_dir()
            .join(".local")
            .join("share")
            .join("icons")
            .join("hicolor");
        for name in ["passerelle", "claude-passerelle"] {
            let _ = std::fs::remove_file(icons.join(format!("256x256/apps/{name}.png")));
            let _ = std::fs::remove_file(icons.join(format!("scalable/apps/{name}.svg")));
        }
        actions.push("removed GUI binary, icon and desktop entry".into());
    }
    #[cfg(target_os = "macos")]
    {
        // The command link; the app bundle is the person's to move to the bin.
        let link = bin_dir().join("passerelle");
        if link.is_symlink() {
            let _ = std::fs::remove_file(&link);
            actions.push(format!("removed {}", link.display()));
        }
    }
    #[cfg(windows)]
    {
        // The running programs cannot delete themselves: the folder stays.
        let _ = std::fs::remove_file(start_menu_shortcut());
        actions.push("removed the Start menu shortcut".into());
    }
}

/// True when the current process is the installed daemon (not a dev build).
pub fn installed_binary() -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let target = daemon_path();
    (current == target).then_some(target)
}
