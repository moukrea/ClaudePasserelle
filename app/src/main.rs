//! Claude Passerelle's mini-app: one window over the daemon's control socket.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use passerelle_core::control;
use passerelle_core::paths::Paths;
use serde_json::Value;
use std::process::{Command, Stdio};

#[tauri::command]
async fn call(method: String, params: Value) -> Result<Value, String> {
    let paths = Paths::from_env();
    let logged = passerelle_core::logs::redact_json(&params);
    control::call(&paths, &method, params).await.map_err(|e| {
        let error = format!("{e:#}");
        tracing::warn!(
            target: "passerelle_app::call",
            method,
            params = %passerelle_core::logs::clip(&logged.to_string()),
            "control call failed: {}",
            passerelle_core::logs::redact(&error)
        );
        error
    })
}

/// What the window reports: JavaScript errors and the error toasts the person
/// saw, with the screen they were on.
#[tauri::command]
fn ui_log(level: String, message: String, context: Option<Value>) {
    let context = context
        .map(|c| passerelle_core::logs::clip(&passerelle_core::logs::redact_json(&c).to_string()))
        .unwrap_or_default();
    let message = passerelle_core::logs::clip(&message);
    match level.as_str() {
        "error" => tracing::error!(target: "passerelle_app::ui", context, "{message}"),
        "warn" => tracing::warn!(target: "passerelle_app::ui", context, "{message}"),
        _ => tracing::info!(target: "passerelle_app::ui", context, "{message}"),
    }
}

/// Opens the journal folder in the file manager.
#[tauri::command]
fn open_logs() -> Result<(), String> {
    let dir = Paths::from_env().logs_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    open_url(dir.display().to_string())
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(&url);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(&url);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", &url]);
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Start the daemon when the app is opened before `passerelle install`, or
/// after a manual stop. The real installation path uses the user service.
#[tauri::command]
fn start_daemon() -> Result<(), String> {
    let paths = Paths::from_env();
    // Windows: the daemon is this app without a window, so no console opens.
    #[cfg(windows)]
    return passerelle_core::service::start(&paths).map_err(|e| format!("{e:#}"));
    #[cfg(not(windows))]
    start_daemon_unix(paths)
}

#[cfg(not(windows))]
fn start_daemon_unix(paths: Paths) -> Result<(), String> {
    let _ = std::fs::create_dir_all(&paths.state);
    let log = paths.update_log();
    let log_file = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    let log_err = log_file.try_clone().map_err(|e| e.to_string())?;

    let sibling = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("passerelle")))
        .filter(|p| p.exists());
    let mut cmd = if let Some(bin) = sibling {
        Command::new(bin)
    } else {
        Command::new("passerelle")
    };
    cmd.arg("serve")
        .stdin(Stdio::null())
        .stdout(log_file)
        .stderr(log_err);
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Install the latest release over this one: the platform's install command,
/// detached, which replaces the binaries, restarts the service and opens the
/// app again (as Claude Bascule does).
#[tauri::command]
fn apply_update() -> Result<(), String> {
    let (program, args) = passerelle_core::update::install_command();
    // Linux: the window often runs in its own systemd unit, whose processes
    // all stop with it; the installer closes the window, so it runs in a unit
    // of its own, with the session's display to open the new window.
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("systemd-run");
        cmd.args(["--user", "--collect", "--quiet", "--unit"])
            .arg(format!("claude-passerelle-update-{}", std::process::id()));
        for k in [
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "XDG_RUNTIME_DIR",
            "DBUS_SESSION_BUS_ADDRESS",
            "XDG_CURRENT_DESKTOP",
            "XDG_SESSION_TYPE",
            "PATH",
            "HOME",
        ] {
            if let Ok(v) = std::env::var(k) {
                cmd.arg(format!("--setenv={k}={v}"));
            }
        }
        // The installer's output goes to update.log, as on the other systems.
        let paths = Paths::from_env();
        if std::fs::create_dir_all(&paths.state).is_ok() {
            let log = paths.update_log();
            let _ = std::fs::write(&log, b"");
            cmd.arg(format!("--property=StandardOutput=file:{}", log.display()))
                .arg(format!("--property=StandardError=file:{}", log.display()));
        }
        cmd.arg(&program).args(&args);
        if cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return Ok(());
        }
    }
    // The installer's output goes to update.log (state folder), for when an
    // update does not finish.
    let paths = Paths::from_env();
    let _ = std::fs::create_dir_all(&paths.state);
    let log = paths.update_log();
    let spawn = |extra_flags: u32| {
        let mut cmd = Command::new(&program);
        cmd.args(&args).stdin(Stdio::null());
        match std::fs::File::create(&log) {
            Ok(f) => {
                if let Ok(f2) = f.try_clone() {
                    cmd.stdout(f2);
                }
                cmd.stderr(f);
            }
            Err(_) => {
                cmd.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        // Windows: PowerShell needs a (hidden) console, and its own process
        // group out of the window's job, so closing the window does not stop it.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW | extra_flags);
        }
        #[cfg(not(windows))]
        let _ = extra_flags;
        cmd.spawn()
    };
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    spawn(if cfg!(windows) {
        CREATE_BREAKAWAY_FROM_JOB
    } else {
        0
    })
    .or_else(|_| spawn(0))
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// `passerelle-app --service`: the daemon itself, with no window. Windows
/// starts it this way at sign-in, since `passerelle.exe` is a console program.
fn serve() -> ! {
    let paths = Paths::from_env();
    // No console to write to: the daemon's journal, in the state folder.
    passerelle_core::logs::init(&paths, passerelle_core::logs::Component::Daemon, false);
    let code = match tokio::runtime::Runtime::new() {
        Ok(rt) => match rt.block_on(async {
            let config = passerelle_core::config::Settings::load(&paths.config_file())?;
            passerelle_core::daemon::run(paths, config).await
        }) {
            Ok(()) => 0,
            Err(e) => {
                tracing::error!("daemon stopped: {e:#}");
                eprintln!("passerelle: {e:#}");
                1
            }
        },
        Err(e) => {
            eprintln!("passerelle: {e}");
            1
        }
    };
    std::process::exit(code)
}

fn main() {
    if std::env::args().any(|a| a == "--service") {
        serve();
    }
    passerelle_core::logs::init(
        &Paths::from_env(),
        passerelle_core::logs::Component::App,
        cfg!(debug_assertions),
    );
    #[cfg(target_os = "linux")]
    {
        gtk::glib::set_prgname(Some("claude-passerelle"));
        unsafe { gtk::gdk::ffi::gdk_set_program_class(c"claude-passerelle".as_ptr()) };
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            call,
            open_url,
            open_logs,
            ui_log,
            start_daemon,
            apply_update
        ])
        .run(tauri::generate_context!())
        .expect("Claude Passerelle could not start");
}
