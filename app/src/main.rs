//! Claude Passerelle's mini-app: one window over the daemon's control socket.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use passerelle_core::control;
use passerelle_core::paths::Paths;
use serde_json::Value;
use std::process::{Command, Stdio};

#[tauri::command]
async fn call(method: String, params: Value) -> Result<Value, String> {
    control::call(&Paths::from_env(), &method, params)
        .await
        .map_err(|e| format!("{e:#}"))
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

/// `passerelle-app --service`: the daemon itself, with no window. Windows
/// starts it this way at sign-in, since `passerelle.exe` is a console program.
fn serve() -> ! {
    let paths = Paths::from_env();
    // No console to write to: the log goes to service.log in the state folder.
    let _ = std::fs::create_dir_all(&paths.state);
    if let Ok(log) = std::fs::File::create(paths.state.join("service.log")) {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::new("info"))
            .with_target(false)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(log))
            .init();
    }
    let code = match tokio::runtime::Runtime::new() {
        Ok(rt) => match rt.block_on(async {
            let config = passerelle_core::config::Settings::load(&paths.config_file())?;
            passerelle_core::daemon::run(paths, config).await
        }) {
            Ok(()) => 0,
            Err(e) => {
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
    #[cfg(target_os = "linux")]
    {
        gtk::glib::set_prgname(Some("claude-passerelle"));
        unsafe { gtk::gdk::ffi::gdk_set_program_class(c"claude-passerelle".as_ptr()) };
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![call, open_url, start_daemon])
        .run(tauri::generate_context!())
        .expect("Claude Passerelle could not start");
}
