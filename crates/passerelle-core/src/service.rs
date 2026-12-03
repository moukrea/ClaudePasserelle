//! The background service that runs the daemon for the person's session.
//!
//!   Linux    a systemd user unit, `claude-passerelle.service`
//!   macOS    a LaunchAgent, `io.github.moukrea.claudepasserelle`
//!   Windows  a `Run` entry that starts `passerelle-app --service` at sign-in
//!            (the app has no console window; the daemon would open one)

use crate::paths::Paths;
use anyhow::{bail, Context, Result};
use std::process::Command;

/// What `passerelle doctor` and `passerelle service status` report.
pub struct ServiceState {
    pub running: bool,
    pub detail: String,
}

/// Run a program, failing with its error output.
pub(crate) fn run(program: &str, args: &[&str]) -> Result<()> {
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

// ---------- Linux ----------

#[cfg(target_os = "linux")]
const UNIT: &str = "claude-passerelle.service";
/// The unit's name before the app became Claude Passerelle: removed at install.
#[cfg(target_os = "linux")]
const OLD_UNIT: &str = "passerelle.service";

#[cfg(target_os = "linux")]
fn unit_path(name: &str) -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| crate::install::home_dir().join(".config"))
        .join("systemd")
        .join("user")
        .join(name)
}

#[cfg(target_os = "linux")]
pub fn install(_paths: &Paths, actions: &mut Vec<String>) -> Result<()> {
    let unit = unit_path(UNIT);
    let content = format!(
        r#"[Unit]
Description=Claude Passerelle proxy for Claude Code
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
ExecStart={} serve
Restart=on-failure
RestartSec=2
Environment=RUST_LOG=info

[Install]
WantedBy=default.target
"#,
        crate::install::daemon_path().display()
    );
    crate::store::atomic_write(&unit, content.as_bytes(), 0o600)?;
    actions.push(format!("wrote {}", unit.display()));
    let old = unit_path(OLD_UNIT);
    if old.exists() {
        // The unit of an install made before the rename: stop it without
        // waiting (this install may run under it) and let the new one start.
        let _ = run("systemctl", &["--user", "disable", OLD_UNIT]);
        let _ = std::fs::remove_file(&old);
        let _ = run("systemctl", &["--user", "--no-block", "stop", OLD_UNIT]);
        actions.push(format!("removed the former {OLD_UNIT}"));
    }
    run("systemctl", &["--user", "daemon-reload"])?;
    run("systemctl", &["--user", "enable", UNIT])?;
    run("systemctl", &["--user", "restart", UNIT])?;
    actions.push("systemd user service enabled and restarted".into());
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn uninstall(_paths: &Paths, actions: &mut Vec<String>) -> Result<()> {
    for name in [UNIT, OLD_UNIT] {
        let _ = run("systemctl", &["--user", "disable", "--now", name]);
        let _ = std::fs::remove_file(unit_path(name));
    }
    let _ = run("systemctl", &["--user", "daemon-reload"]);
    actions.push("systemd user service stopped and removed".into());
    Ok(())
}

#[cfg(target_os = "linux")]
fn systemctl(action: &str) -> Result<()> {
    run("systemctl", &["--user", action, UNIT])
}

#[cfg(target_os = "linux")]
pub fn start(_paths: &Paths) -> Result<()> {
    systemctl("start")
}

#[cfg(target_os = "linux")]
pub fn stop(_paths: &Paths) -> Result<()> {
    systemctl("stop")
}

#[cfg(target_os = "linux")]
pub fn restart(_paths: &Paths) -> Result<()> {
    systemctl("restart")
}

#[cfg(target_os = "linux")]
pub fn status(_paths: &Paths) -> ServiceState {
    match Command::new("systemctl")
        .args(["--user", "is-active", UNIT])
        .output()
    {
        Ok(out) => {
            let state = String::from_utf8_lossy(&out.stdout).trim().to_string();
            ServiceState {
                running: state == "active",
                detail: format!("{UNIT} is {state}"),
            }
        }
        Err(e) => ServiceState {
            running: false,
            detail: format!("cannot run systemctl: {e}"),
        },
    }
}

// ---------- macOS ----------

#[cfg(target_os = "macos")]
const LABEL: &str = "io.github.moukrea.claudepasserelle";

#[cfg(target_os = "macos")]
fn plist_path() -> std::path::PathBuf {
    crate::install::home_dir()
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{LABEL}.plist"))
}

#[cfg(target_os = "macos")]
extern "C" {
    fn getuid() -> u32;
}

#[cfg(target_os = "macos")]
fn domain() -> String {
    // SAFETY: getuid has no preconditions and cannot fail.
    format!("gui/{}", unsafe { getuid() })
}

#[cfg(target_os = "macos")]
fn target() -> String {
    format!("{}/{LABEL}", domain())
}

/// The PATH the service gets: launchd's own is bare, and the mod installer
/// runs `claude`, often from Homebrew or ~/.local/bin.
#[cfg(target_os = "macos")]
fn service_path() -> String {
    let home = crate::install::home_dir();
    let mut dirs: Vec<String> = vec![home.join(".local").join("bin").display().to_string()];
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if dir.join("claude").exists() {
                dirs.push(dir.display().to_string());
            }
        }
    }
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        dirs.push(d.to_string());
    }
    let mut seen = std::collections::BTreeSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    dirs.join(":")
}

#[cfg(target_os = "macos")]
fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(target_os = "macos")]
pub fn install(_paths: &Paths, actions: &mut Vec<String>) -> Result<()> {
    let plist = plist_path();
    let logs = crate::install::home_dir().join("Library").join("Logs");
    std::fs::create_dir_all(&logs)?;
    if let Some(parent) = plist.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array><string>{daemon}</string><string>serve</string></array>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key><string>{path}</string>
    <key>RUST_LOG</key><string>info</string>
  </dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ProcessType</key><string>Background</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#,
        daemon = xml(&crate::install::daemon_path().display().to_string()),
        path = xml(&service_path()),
        log = xml(&logs.join("ClaudePasserelle.log").display().to_string()),
    );
    crate::store::atomic_write(&plist, content.as_bytes(), 0o644)?;
    actions.push(format!("wrote {}", plist.display()));
    let _ = run("launchctl", &["bootout", &target()]);
    run(
        "launchctl",
        &["bootstrap", &domain(), &plist.display().to_string()],
    )?;
    actions.push("LaunchAgent loaded".into());
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn uninstall(_paths: &Paths, actions: &mut Vec<String>) -> Result<()> {
    let _ = run("launchctl", &["bootout", &target()]);
    let _ = std::fs::remove_file(plist_path());
    actions.push("LaunchAgent stopped and removed".into());
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn start(_paths: &Paths) -> Result<()> {
    if run("launchctl", &["kickstart", &target()]).is_ok() {
        return Ok(());
    }
    run(
        "launchctl",
        &["bootstrap", &domain(), &plist_path().display().to_string()],
    )
}

#[cfg(target_os = "macos")]
pub fn stop(_paths: &Paths) -> Result<()> {
    // SIGTERM ends the daemon cleanly (exit 0), which KeepAlive leaves alone.
    run("launchctl", &["kill", "SIGTERM", &target()])
}

#[cfg(target_os = "macos")]
pub fn restart(_paths: &Paths) -> Result<()> {
    run("launchctl", &["kickstart", "-k", &target()])
}

#[cfg(target_os = "macos")]
pub fn status(_paths: &Paths) -> ServiceState {
    match Command::new("launchctl")
        .args(["print", &target()])
        .output()
    {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            let running = text.lines().any(|l| l.trim() == "state = running");
            ServiceState {
                running,
                detail: format!(
                    "LaunchAgent {LABEL} is {}",
                    if running {
                        "running"
                    } else {
                        "loaded, not running"
                    }
                ),
            }
        }
        Ok(_) => ServiceState {
            running: false,
            detail: format!("LaunchAgent {LABEL} is not loaded"),
        },
        Err(e) => ServiceState {
            running: false,
            detail: format!("cannot run launchctl: {e}"),
        },
    }
}

// ---------- Windows ----------

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
pub fn install(paths: &Paths, actions: &mut Vec<String>) -> Result<()> {
    let app = crate::install::app_path();
    let value = format!("\"{}\" --service", app.display());
    run(
        "reg",
        &[
            "add",
            RUN_KEY,
            "/v",
            "ClaudePasserelle",
            "/t",
            "REG_SZ",
            "/d",
            &value,
            "/f",
        ],
    )?;
    actions.push("starts with your Windows session".into());
    let _ = stop(paths);
    start(paths)?;
    actions.push("service started".into());
    Ok(())
}

#[cfg(windows)]
pub fn uninstall(paths: &Paths, actions: &mut Vec<String>) -> Result<()> {
    let _ = stop(paths);
    let _ = run("reg", &["delete", RUN_KEY, "/v", "ClaudePasserelle", "/f"]);
    actions.push("service stopped and removed from the session start".into());
    Ok(())
}

#[cfg(windows)]
pub fn start(_paths: &Paths) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new(crate::install::app_path())
        .arg("--service")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
        .spawn()
        .context("start passerelle-app --service")?;
    Ok(())
}

#[cfg(windows)]
fn service_pid(paths: &Paths) -> Option<u32> {
    std::fs::read_to_string(paths.pid_file())
        .ok()?
        .trim()
        .parse()
        .ok()
}

#[cfg(windows)]
pub fn stop(paths: &Paths) -> Result<()> {
    let Some(pid) = service_pid(paths) else {
        return Ok(());
    };
    // The pid file outlives a crash; a pid since reused is not ours to kill.
    if !alive(pid) {
        let _ = std::fs::remove_file(paths.pid_file());
        return Ok(());
    }
    run("taskkill", &["/PID", &pid.to_string(), "/F"])?;
    let _ = std::fs::remove_file(paths.pid_file());
    Ok(())
}

#[cfg(windows)]
pub fn restart(paths: &Paths) -> Result<()> {
    let _ = stop(paths);
    std::thread::sleep(std::time::Duration::from_millis(500));
    start(paths)
}

/// True when `pid` is a running Passerelle program.
#[cfg(windows)]
fn alive(pid: u32) -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_ascii_lowercase()
                .contains("passerelle")
        })
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn status(paths: &Paths) -> ServiceState {
    match service_pid(paths) {
        Some(pid) if alive(pid) => ServiceState {
            running: true,
            detail: format!("the service runs (pid {pid})"),
        },
        _ => ServiceState {
            running: false,
            detail: "the service is not running".into(),
        },
    }
}
