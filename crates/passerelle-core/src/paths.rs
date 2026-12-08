//! Where Passerelle keeps its files.
//!
//! Linux:
//!   config  ~/.config/passerelle
//!   state   ~/.local/state/passerelle
//! macOS:
//!   config  ~/Library/Application Support/Passerelle
//!   state   ~/Library/Application Support/Passerelle
//! Windows:
//!   config  %APPDATA%\Passerelle
//!   state   %LOCALAPPDATA%\Passerelle
//!
//! `CLAUDE_CONFIG_DIR` (or `PASSERELLE_CLAUDE_DIR`) selects the Claude Code
//! settings directory, so tests and spikes never touch the real `~/.claude`.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    pub home: PathBuf,
    /// Private runtime state: socket, pid, usage, catalog cache.
    pub state: PathBuf,
    /// Configuration: config.toml, hosts.toml.
    pub config: PathBuf,
    /// Claude Code configuration directory.
    pub claude_config: PathBuf,
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn home_dir() -> PathBuf {
    env_path(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .or_else(|| env_path("HOME"))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn linux_config(home: &Path) -> PathBuf {
    env_path("XDG_CONFIG_HOME")
        .unwrap_or_else(|| home.join(".config"))
        .join("passerelle")
}

fn linux_state(home: &Path) -> PathBuf {
    env_path("XDG_STATE_HOME")
        .unwrap_or_else(|| home.join(".local").join("state"))
        .join("passerelle")
}

impl Paths {
    pub fn from_env() -> Self {
        let home = home_dir();
        let (config_default, state_default) = if cfg!(windows) {
            let local =
                env_path("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData").join("Local"));
            let roaming =
                env_path("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
            (
                roaming.join("ClaudePasserelle"),
                local.join("ClaudePasserelle"),
            )
        } else if cfg!(target_os = "macos") {
            let d = home
                .join("Library")
                .join("Application Support")
                .join("ClaudePasserelle");
            (d.clone(), d)
        } else {
            (linux_config(&home), linux_state(&home))
        };

        let config = env_path("PASSERELLE_CONFIG").unwrap_or(config_default);
        let state = env_path("PASSERELLE_STATE").unwrap_or(state_default);
        let claude_config = env_path("PASSERELLE_CLAUDE_DIR")
            .or_else(|| env_path("CLAUDE_CONFIG_DIR"))
            .unwrap_or_else(|| home.join(".claude"));

        Paths {
            home,
            state,
            config,
            claude_config,
        }
    }

    /// A paths value rooted in a temporary directory, for tests and spikes.
    pub fn for_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Paths {
            home: root.clone(),
            state: root.join("state"),
            config: root.join("config"),
            claude_config: root.join("claude"),
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config.join("config.toml")
    }

    pub fn hosts_file(&self) -> PathBuf {
        self.config.join("hosts.toml")
    }

    pub fn claude_settings_file(&self) -> PathBuf {
        self.claude_config.join("settings.json")
    }

    pub fn claude_credentials_file(&self) -> PathBuf {
        self.claude_config.join(".credentials.json")
    }

    pub fn models_cache(&self) -> PathBuf {
        self.state.join("models.json")
    }

    pub fn usage_file(&self) -> PathBuf {
        self.state.join("usage.jsonl")
    }

    /// The `data/passerelle.json` export the daemon fetched, and the ETag it
    /// answered with, so a daily check costs one 304.
    pub fn ranking_cache(&self) -> PathBuf {
        self.state.join("ranking.json")
    }

    pub fn ranking_etag(&self) -> PathBuf {
        self.state.join("ranking.etag")
    }

    /// The last quota picture the native API gave, and the pauses put on
    /// candidates. Both outlive a restart: they describe the outside world.
    pub fn quota_file(&self) -> PathBuf {
        self.state.join("quota.json")
    }

    pub fn pauses_file(&self) -> PathBuf {
        self.state.join("pauses.json")
    }

    /// The session pins, for the mod: it reads this file to know whether a row
    /// is being served by Claude or by something else.
    pub fn pins_file(&self) -> PathBuf {
        self.state.join("pins.json")
    }

    pub fn events_file(&self) -> PathBuf {
        self.state.join("events.jsonl")
    }

    /// The journal (see `logs`): one rolling file per process.
    pub fn logs_dir(&self) -> PathBuf {
        self.state.join("logs")
    }

    pub fn vault_file(&self) -> PathBuf {
        self.state.join("vault.json")
    }

    pub fn pid_file(&self) -> PathBuf {
        self.state.join("passerelle.pid")
    }

    pub fn control_socket(&self) -> PathBuf {
        self.state.join("control.sock")
    }

    /// Windows has no Unix sockets: `{port, key, pid}` for the loopback API.
    pub fn control_json(&self) -> PathBuf {
        self.state.join("control.json")
    }

    pub fn update_log(&self) -> PathBuf {
        self.state.join("update.log")
    }

    pub fn ensure(&self) -> anyhow::Result<()> {
        crate::store::private_dir(&self.config)?;
        crate::store::private_dir(&self.state)?;
        Ok(())
    }
}
