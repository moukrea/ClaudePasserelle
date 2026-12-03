//! The Claude Bascule integration. Every Claude Code request goes through
//! Claude Passerelle, so a quota refusal on the Claude account is seen here
//! first; with the setting on, Bascule is told at once and moves Claude Code
//! to the next account that has quota left.
//!
//! The contract is Bascule's (its docs/internals.md, "Reporting a usage
//! limit"): `bascule limit --source passerelle --claim <claim>
//! --resets-at <unix s> --request-at-ms <unix ms>`, answering one JSON line.
//! No token, email or account name is sent: Bascule knows which account is
//! active, and `request_at_ms` lets it ignore a refusal that concerned the
//! account before its last switch. Claude Code picks the new account up at its
//! next request, so the refused request is not replayed.

use serde::Serialize;
use serde_json::{json, Value};
use std::path::PathBuf;

/// The last report and its answer, for the GUI.
#[derive(Debug, Clone, Default, Serialize)]
pub struct BasculeState {
    pub reported_at: Option<u64>,
    /// Bascule's JSON answer (`switched`, `from`, `to`, `reason`, `back`).
    pub answer: Option<Value>,
    pub error: Option<String>,
    /// A report is running: concurrent refusals send one.
    #[serde(skip)]
    pub busy: bool,
}

/// The `bascule` command, on the PATH or where its installer puts it.
pub fn binary() -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        "bascule.exe"
    } else {
        "bascule"
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let home = dirs_home()?;
    let mut places = vec![home.join(".local/bin").join(exe)];
    if cfg!(target_os = "macos") {
        places.push(home.join("Applications/Claude Bascule.app/Contents/MacOS/bascule"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        places.push(
            PathBuf::from(local)
                .join("Programs/ClaudeBascule")
                .join(exe),
        );
    }
    places.into_iter().find(|p| p.is_file())
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn status(st: &crate::state::AppState) -> Value {
    json!({
        "enabled": st.config.bascule.enabled,
        "installed": binary().is_some(),
        "last": st.bascule,
    })
}

/// Is this native answer a real quota refusal? Warnings and overage are not:
/// Claude Code itself ignores `representative-claim = overage`.
pub fn is_refusal(status: u16, quota: &crate::tiers::ClaudeQuota) -> bool {
    status == 429
        && quota.status.as_deref() == Some("rejected")
        && quota.claim.as_deref() != Some("overage")
}

/// Tell Bascule, in the background. On a switch, the quota Claude Passerelle
/// read belonged to the previous account: it is forgotten, so the tier rows
/// try Claude again rather than the providers.
pub fn report(state: crate::state::SharedState, request_at_ms: u64) {
    let (claim, resets_at) = {
        let mut st = state.write().expect("state lock");
        if !st.config.bascule.enabled || st.bascule.busy {
            return;
        }
        st.bascule.busy = true;
        (st.tiers.quota.claim.clone(), st.tiers.quota.resets_at)
    };
    tokio::spawn(async move {
        let outcome = run(claim, resets_at, request_at_ms).await;
        let mut st = state.write().expect("state lock");
        st.bascule.busy = false;
        st.bascule.reported_at = Some(crate::ranking::now_ms());
        match outcome {
            Ok(answer) => {
                let switched = answer.get("switched").and_then(Value::as_bool) == Some(true);
                tracing::info!("Claude Bascule answered {answer}");
                st.bascule.answer = Some(answer);
                st.bascule.error = None;
                if switched {
                    st.tiers.quota.status = None;
                    st.tiers.quota.resets_at = None;
                    st.tiers.clear_pause("anthropic");
                    st.save_pauses();
                    let path = st.paths.quota_file();
                    let _ = crate::store::write_json(&path, &st.tiers.quota);
                }
            }
            Err(e) => {
                tracing::warn!("Claude Bascule not told: {e:#}");
                st.bascule.error = Some(format!("{e:#}"));
            }
        }
    });
}

async fn run(
    claim: Option<String>,
    resets_at_ms: Option<u64>,
    request_at_ms: u64,
) -> anyhow::Result<Value> {
    use anyhow::Context;
    let bin = binary().context("the bascule command is not installed")?;
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args(["limit", "--source", "passerelle"]);
    if let Some(claim) = claim {
        cmd.args(["--claim", &claim]);
    }
    if let Some(ms) = resets_at_ms {
        cmd.args(["--resets-at", &(ms / 1000).to_string()]);
    }
    cmd.args(["--request-at-ms", &request_at_ms.to_string()]);
    cmd.stdin(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    // Bascule reads the candidate accounts' quotas before choosing: up to
    // about two minutes in the worst case.
    let out = tokio::time::timeout(std::time::Duration::from_secs(180), cmd.output())
        .await
        .context("bascule did not answer within 3 minutes")?
        .context("run bascule")?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().rev().find(|l| l.trim_start().starts_with('{'));
    match line {
        Some(line) => serde_json::from_str(line).context("read bascule's answer"),
        None => anyhow::bail!(no_answer(&String::from_utf8_lossy(&out.stderr))),
    }
}

/// Why bascule gave no answer, in plain words: no switch happened.
fn no_answer(stderr: &str) -> String {
    let stderr = stderr.trim();
    if stderr.contains("unrecognized subcommand") {
        "this Claude Bascule is too old to take reports: update it".into()
    } else if stderr.contains("not running") {
        "the Claude Bascule service is not running".into()
    } else if stderr.is_empty() {
        "bascule gave no answer".into()
    } else {
        stderr.lines().last().unwrap_or(stderr).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_answer_reads_plainly() {
        assert!(no_answer("error: unrecognized subcommand 'limit'\n").contains("too old"));
        assert!(no_answer("the Claude Bascule service is not running").contains("not running"));
    }

    #[test]
    fn only_a_real_refusal_is_reported() {
        let mut q = crate::tiers::ClaudeQuota {
            status: Some("rejected".into()),
            claim: Some("five_hour".into()),
            ..Default::default()
        };
        assert!(is_refusal(429, &q));
        assert!(!is_refusal(200, &q));
        q.claim = Some("overage".into());
        assert!(!is_refusal(429, &q));
        q.claim = None;
        q.status = Some("allowed_warning".into());
        assert!(!is_refusal(429, &q));
    }
}
