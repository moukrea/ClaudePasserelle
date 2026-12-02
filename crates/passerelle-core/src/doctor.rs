//! `passerelle doctor`: one line per check with the fix, for the CLI and the GUI.

use crate::settings::claude;
use crate::state::SharedState;
use anyhow::Result;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub name: String,
    pub status: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

impl Check {
    fn ok(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Check {
            name: name.into(),
            status: "ok".into(),
            detail: detail.into(),
            fix: None,
        }
    }

    fn warn(name: impl Into<String>, detail: impl Into<String>, fix: impl Into<String>) -> Self {
        Check {
            name: name.into(),
            status: "warn".into(),
            detail: detail.into(),
            fix: Some(fix.into()),
        }
    }

    fn error(name: impl Into<String>, detail: impl Into<String>, fix: impl Into<String>) -> Self {
        Check {
            name: name.into(),
            status: "error".into(),
            detail: detail.into(),
            fix: Some(fix.into()),
        }
    }
}

pub async fn run(state: SharedState) -> Result<Value> {
    let (paths, config) = {
        let st = state.read().expect("state lock");
        (st.paths.clone(), st.config.clone())
    };

    let mut checks = Vec::new();

    checks.push(Check::ok(
        "config",
        format!("{}", paths.config_file().display()),
    ));

    // Claude Code settings and our integration.
    let settings_path = paths.claude_settings_file();
    match claude::status(&settings_path, &config.base_url()) {
        Ok(status) => {
            if !status.settings_exists {
                checks.push(Check::error(
                    "claude settings",
                    format!("{} does not exist", settings_path.display()),
                    "run `passerelle install` or open Claude Code once",
                ));
            } else if !status.conflicts.is_empty() {
                checks.push(Check::error(
                    "claude settings",
                    status.conflicts.join("; "),
                    "remove the conflicting env keys or run `passerelle install --repair`",
                ));
            } else {
                checks.push(Check::ok(
                    "claude settings",
                    format!(
                        "{} picker rows, {} model settings",
                        status.picker_rows, status.model_settings
                    ),
                ));
            }
            checks.push(if status.first_party {
                Check::ok(
                    "first-party flag",
                    "_CLAUDE_CODE_ASSUME_FIRST_PARTY_BASE_URL=1",
                )
            } else {
                Check::warn(
                    "first-party flag",
                    "not set: native 1M/tool search may be off",
                    "run `passerelle install --repair`",
                )
            });
            checks.push(if status.hint_headers {
                Check::ok("request-class headers", "enabled")
            } else {
                Check::warn(
                    "request-class headers",
                    "disabled: tier mapping falls back to model IDs only",
                    "run `passerelle install --repair`",
                )
            });
        }
        Err(e) => checks.push(Check::error(
            "claude settings",
            format!("{e:#}"),
            "fix or remove the invalid settings.json",
        )),
    }

    // Proxy health.
    let health_url = format!("{}/passerelle/health", config.base_url());
    match reqwest::Client::new()
        .get(&health_url)
        .timeout(Duration::from_secs(2))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
            checks.push(Check::ok(
                "proxy",
                format!(
                    "{} (upstream {})",
                    config.base_url(),
                    body.get("upstream")
                        .and_then(Value::as_str)
                        .unwrap_or(&config.proxy.native_upstream)
                ),
            ));
        }
        Ok(resp) => checks.push(Check::error(
            "proxy",
            format!("{} answered HTTP {}", config.base_url(), resp.status()),
            "restart the service: `passerelle service restart`",
        )),
        Err(e) => checks.push(Check::error(
            "proxy",
            format!("{} is unreachable: {e}", config.base_url()),
            "start the service: `passerelle service start`",
        )),
    }
    // Claude Code itself.
    match std::process::Command::new("claude")
        .arg("--version")
        .output()
    {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            checks.push(Check::ok("claude code", &version));
            if let Some(v) = parse_version(&version) {
                if v < crate::claude_mod::VERIFIED_ON {
                    checks.push(Check::warn(
                        "claude mod api",
                        format!("{version} is older than the Claude Code the mod was verified on"),
                        "run `claude update` so the passerelle mod loads",
                    ));
                }
                if v < (2, 1, 288) {
                    checks.push(Check::warn(
                        "claude version",
                        format!("{version} is older than 2.1.288"),
                        "run `claude update` for modelSettings/autoCompactWindow",
                    ));
                }
            }
        }
        Ok(out) => checks.push(Check::error(
            "claude code",
            format!("`claude --version` exited with {}", out.status),
            "install Claude Code and put it on PATH",
        )),
        Err(e) => checks.push(Check::error(
            "claude code",
            format!("cannot run `claude`: {e}"),
            "install Claude Code and put it on PATH",
        )),
    }

    // The passerelle mod for third-party models.
    match crate::claude_mod::status(&paths, &config) {
        Ok(m) => checks.push(match m.state {
            crate::claude_mod::ModState::Installed => Check::ok(
                "claude mod",
                format!("passerelle {} installed", m.bundled_version),
            ),
            crate::claude_mod::ModState::Disabled => Check::warn(
                "claude mod",
                "installed, turned off in Claude Code",
                "turn it back on in /plugin if third-party models should get help",
            ),
            crate::claude_mod::ModState::Stale => Check::warn(
                "claude mod",
                format!(
                    "folder {} differs from the bundled version {}",
                    m.folder, m.bundled_version
                ),
                "passerelle mod install",
            ),
            crate::claude_mod::ModState::Absent => Check::ok(
                "claude mod",
                "not installed (optional: passerelle mod install helps third-party models)",
            ),
        }),
        Err(e) => checks.push(Check::warn(
            "claude mod",
            format!("cannot read the mod status: {e:#}"),
            "check ~/.claude/settings.json",
        )),
    }

    checks.push(if paths.claude_credentials_file().exists() {
        Check::ok("claude login", "credentials file found")
    } else {
        Check::warn(
            "claude login",
            format!("{} not found", paths.claude_credentials_file().display()),
            "run `claude` and sign in with your Claude account",
        )
    });

    // Service, Linux only for now.
    #[cfg(target_os = "linux")]
    {
        let out = std::process::Command::new("systemctl")
            .args(["--user", "is-active", "passerelle.service"])
            .output();
        match out {
            Ok(out) => {
                let state = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if state == "active" {
                    checks.push(Check::ok("service", "passerelle.service active"));
                } else {
                    checks.push(Check::warn(
                        "service",
                        format!("passerelle.service is {state:?}"),
                        "run `passerelle service start` or `passerelle install`",
                    ));
                }
            }
            Err(e) => checks.push(Check::warn(
                "service",
                format!("cannot run systemctl: {e}"),
                "start the daemon manually: `passerelle serve`",
            )),
        }
    }

    // Preset endpoints: a free provider is only useful if its /models answers.
    // One line per preset, so a glance says which are usable right now.
    for preset in crate::hosts::catalog::PRESETS {
        let name = format!("preset {}", preset.key);
        let url = match preset.base_url {
            Some(base) => format!("{}/models", base.trim_end_matches('/')),
            None => continue,
        };
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .build()?;
        match client
            .get(&url)
            .header("accept", "application/json")
            .timeout(Duration::from_secs(15))
            .send()
            .await
        {
            Ok(response) => {
                let status = response.status();
                if status.is_success() {
                    checks.push(Check::ok(name, format!("{url} répond")));
                } else if status == reqwest::StatusCode::UNAUTHORIZED
                    || status == reqwest::StatusCode::FORBIDDEN
                {
                    // The endpoint exists; only the credential is missing.
                    checks.push(Check::warn(
                        name,
                        format!("{url} répond {status} (clé requise)"),
                        "ajoute une clé API à cet hôte",
                    ));
                } else {
                    checks.push(Check::warn(
                        name,
                        format!("{url} répond {status}"),
                        "vérifie l'URL de base de ce fournisseur",
                    ));
                }
            }
            Err(e) => checks.push(Check::warn(
                name,
                format!("{url} injoignable: {e}"),
                "vérifie le réseau ou l'URL de base",
            )),
        }
    }

    let has_error = checks.iter().any(|c| c.status == "error");
    Ok(json!({
        "ok": !has_error,
        "checks": checks,
    }))
}

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let first = text.split_whitespace().next()?;
    let mut it = first.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next()?.parse().ok()?;
    let patch = it.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version() {
        assert_eq!(parse_version("2.1.330"), Some((2, 1, 330)));
        assert_eq!(parse_version("2.1.330 (Claude Code)"), Some((2, 1, 330)));
        assert_eq!(parse_version("nope"), None);
    }
}
