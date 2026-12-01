//! Passerelle's mini-app: one window over the daemon's control socket.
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

fn main() {
    #[cfg(target_os = "linux")]
    {
        gtk::glib::set_prgname(Some("passerelle"));
        unsafe { gtk::gdk::ffi::gdk_set_program_class(c"passerelle".as_ptr()) };
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![call, open_url, start_daemon])
        .run(tauri::generate_context!())
        .expect("Passerelle could not start");
}
