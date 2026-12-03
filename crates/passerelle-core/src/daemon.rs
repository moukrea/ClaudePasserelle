//! The long-running daemon: proxy + control socket + pid file.

use crate::config::Settings;
use crate::paths::Paths;
use crate::state::AppState;
use anyhow::{Context, Result};
use std::sync::{Arc, RwLock};

pub async fn run(paths: Paths, config: Settings) -> Result<()> {
    paths.ensure()?;
    match crate::claude_mod::refresh(&paths) {
        Ok(true) => tracing::info!(
            "Claude Code mod updated to {}",
            crate::claude_mod::bundled_version()
        ),
        Ok(false) => {}
        Err(e) => tracing::warn!("Claude Code mod not updated: {e:#}"),
    }

    let state = Arc::new(RwLock::new(AppState::load(paths.clone(), config)?));
    let proxy = crate::proxy::start(state.clone()).await?;
    let base_url = proxy.base_url();
    tracing::info!("proxy listening on {base_url}");

    crate::store::atomic_write(
        &paths.pid_file(),
        std::process::id().to_string().as_bytes(),
        0o600,
    )?;

    let update_task = tokio::spawn(crate::update::watch(state.clone()));

    let control_state = state.clone();
    let control_task = tokio::spawn(async move {
        if let Err(e) = crate::control::serve(control_state).await {
            tracing::error!("control socket stopped: {e:#}");
        }
    });

    wait_for_shutdown().await?;
    tracing::info!("shutting down");

    proxy.stop().await;
    control_task.abort();
    update_task.abort();
    crate::control::cleanup_socket(&paths.control_socket());
    let _ = std::fs::remove_file(paths.pid_file());
    Ok(())
}

async fn wait_for_shutdown() -> Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut term = signal(SignalKind::terminate()).context("install SIGTERM handler")?;
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c()
            .await
            .context("install Ctrl-C handler")?;
    }
    Ok(())
}
