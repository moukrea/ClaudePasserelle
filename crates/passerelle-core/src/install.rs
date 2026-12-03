//! Install the daemon as a user service and wire Claude Code to it.

use crate::catalog::CatalogCache;
use crate::config::Settings;
use crate::hosts::Hosts;
use crate::paths::Paths;
use crate::settings::claude;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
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
        install_binary(&mut actions)?;
        install_app(&mut actions)?;
        install_service(paths, &mut actions)?;
        crate::proxy::wait_healthy(&base_url, Duration::from_secs(10))
            .await
            .context("service did not become healthy; Claude settings were not modified")?;
    } else {
        actions.push("service install skipped".into());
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
        if let Err(e) = uninstall_service(&mut actions) {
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
        "removed Passerelle keys from {}",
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
    std::fs::rename(&tmp, target)
        .with_context(|| format!("rename {} -> {}", tmp.display(), target.display()))?;
    Ok(())
}

fn install_app(actions: &mut Vec<String>) -> Result<()> {
    let current = std::env::current_exe().context("resolve current binary")?;
    let Some(parent) = current.parent() else {
        actions.push("GUI binary not found next to the daemon".into());
        return Ok(());
    };
    let source = parent.join("passerelle-app");
    if !source.exists() {
        actions.push("GUI binary not found next to the daemon; install it separately".into());
        return Ok(());
    }
    let bin_dir = home_dir().join(".local").join("bin");
    let target = bin_dir.join("passerelle-app");
    std::fs::create_dir_all(&bin_dir)?;
    replace_file(&source, &target)?;
    actions.push(format!("installed {}", target.display()));

    // The brand icon (tools/make-icons.py), named in the desktop entry.
    let icons = home_dir()
        .join(".local")
        .join("share")
        .join("icons")
        .join("hicolor");
    for (dir, bytes) in [
        (
            "256x256/apps",
            &include_bytes!("../../../assets/icon-256.png")[..],
        ),
        (
            "scalable/apps",
            &include_bytes!("../../../assets/icon.svg")[..],
        ),
    ] {
        let folder = icons.join(dir);
        std::fs::create_dir_all(&folder)?;
        let name = if dir.starts_with("scalable") {
            "passerelle.svg"
        } else {
            "passerelle.png"
        };
        crate::store::atomic_write(&folder.join(name), bytes, 0o644)?;
    }

    let desktop_dir = home_dir().join(".local").join("share").join("applications");
    crate::store::private_dir(&desktop_dir)?;
    let desktop = desktop_dir.join("passerelle.desktop");
    let _ = std::fs::remove_file(desktop_dir.join("claude-passerelle.desktop"));
    let content = format!(
        "[Desktop Entry]\nType=Application\nName=Passerelle\nComment=Use any model in Claude Code\nExec={}/.local/bin/passerelle-app\nIcon=passerelle\nTerminal=false\nCategories=Development;Utility;\n",
        home_dir().display()
    );
    crate::store::atomic_write(&desktop, content.as_bytes(), 0o644)?;
    actions.push(format!("wrote {}", desktop.display()));
    Ok(())
}

fn uninstall_app(actions: &mut Vec<String>) {
    let bin = home_dir().join(".local").join("bin").join("passerelle-app");
    let applications = home_dir().join(".local").join("share").join("applications");
    let desktop = applications.join("passerelle.desktop");
    let legacy_desktop = applications.join("claude-passerelle.desktop");
    let _ = std::fs::remove_file(&bin);
    let _ = std::fs::remove_file(&desktop);
    let _ = std::fs::remove_file(&legacy_desktop);
    let icons = home_dir()
        .join(".local")
        .join("share")
        .join("icons")
        .join("hicolor");
    let _ = std::fs::remove_file(icons.join("256x256/apps/passerelle.png"));
    let _ = std::fs::remove_file(icons.join("scalable/apps/passerelle.svg"));
    actions.push("removed GUI binary, icon and desktop entry".into());
}

fn install_binary(actions: &mut Vec<String>) -> Result<()> {
    let current = std::env::current_exe().context("resolve current binary")?;
    let bin_dir = home_dir().join(".local").join("bin");
    let target = bin_dir.join("passerelle");
    std::fs::create_dir_all(&bin_dir)?;
    if current != target {
        replace_file(&current, &target)?;
        actions.push(format!("installed {}", target.display()));
    } else {
        actions.push(format!("binary already at {}", target.display()));
    }
    Ok(())
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
}

fn service_unit_path() -> PathBuf {
    config_home()
        .join("systemd")
        .join("user")
        .join("passerelle.service")
}

#[cfg(target_os = "linux")]
fn install_service(_paths: &Paths, actions: &mut Vec<String>) -> Result<()> {
    let unit = service_unit_path();
    let content = r#"[Unit]
Description=Passerelle proxy for Claude Code
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
ExecStart=%h/.local/bin/passerelle serve
Restart=on-failure
RestartSec=2
Environment=RUST_LOG=info

[Install]
WantedBy=default.target
"#;
    crate::store::atomic_write(&unit, content.as_bytes(), 0o600)?;
    actions.push(format!("wrote {}", unit.display()));
    run("systemctl", &["--user", "daemon-reload"])?;
    run("systemctl", &["--user", "enable", "passerelle.service"])?;
    run("systemctl", &["--user", "restart", "passerelle.service"])?;
    actions.push("systemd user service enabled and restarted".into());
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn install_service(_paths: &Paths, _actions: &mut Vec<String>) -> Result<()> {
    bail!("service install is only implemented on Linux in this slice")
}

#[cfg(target_os = "linux")]
fn uninstall_service(actions: &mut Vec<String>) -> Result<()> {
    let _ = run(
        "systemctl",
        &["--user", "disable", "--now", "passerelle.service"],
    );
    let unit = service_unit_path();
    let _ = std::fs::remove_file(&unit);
    let _ = run("systemctl", &["--user", "daemon-reload"]);
    actions.push("systemd user service stopped and removed".into());
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn uninstall_service(_actions: &mut Vec<String>) -> Result<()> {
    Ok(())
}

#[cfg(target_os = "linux")]
fn run(program: &str, args: &[&str]) -> Result<()> {
    let out = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("run {program} {}", args.join(" ")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!(
            "{} {} failed: {}{}",
            program,
            args.join(" "),
            out.status,
            if stderr.trim().is_empty() {
                String::new()
            } else {
                format!(": {}", stderr.trim())
            }
        );
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn run(_program: &str, _args: &[&str]) -> Result<()> {
    Ok(())
}

/// True when the current process is the installed daemon (not a dev build).
pub fn installed_binary() -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let target = home_dir().join(".local").join("bin").join("passerelle");
    (current == target).then_some(target)
}

pub fn service_unit() -> PathBuf {
    service_unit_path()
}

pub fn is_service_file(path: &Path) -> bool {
    path == service_unit_path()
}
