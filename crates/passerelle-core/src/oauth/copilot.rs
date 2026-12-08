//! GitHub Copilot OAuth.
//!
//! The Copilot CLI signs in with a GitHub device flow, then exchanges the
//! GitHub access token for a short-lived Copilot token. That Copilot token is
//! what `api.githubcopilot.com` accepts, and it is the only credential the
//! free ("0x") models are served to: a plain `gh auth token` is refused with
//! `model_not_supported`.
//!
//! Endpoints and client id are the ones the official CLI uses.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::device::{self, DeviceConfig, DeviceStart, TokenSet};

pub const CLIENT_ID: &str = "Iv1.b507a08c87ecfe98";
const DEVICE_URL: &str = "https://github.com/login/device/code";
const GITHUB_TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
const COPILOT_TOKEN_URL: &str = "https://api.github.com/copilot_internal/v2/token";

/// The integration id the API accepts for a raw GitHub/OAuth bearer token.
/// `vscode-chat` is rejected for those with `model_not_supported`.
pub const INTEGRATION_ID: &str = "copilot-developer-cli";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopilotTokens {
    /// The long-lived GitHub OAuth access token.
    pub github_access_token: String,
    /// The short-lived Copilot token (`tid=…`).
    pub copilot_token: String,
    /// Unix seconds.
    pub expires_at: Option<i64>,
    /// Account-specific Copilot API base URL returned by `copilot_internal/v2/token`.
    #[serde(default)]
    pub api_base: Option<String>,
}

fn config() -> DeviceConfig {
    DeviceConfig {
        client_id: std::env::var("PASSERELLE_COPILOT_CLIENT_ID")
            .unwrap_or_else(|_| CLIENT_ID.into()),
        device_url: std::env::var("PASSERELLE_COPILOT_DEVICE_URL")
            .unwrap_or_else(|_| DEVICE_URL.into()),
        token_url: std::env::var("PASSERELLE_COPILOT_GITHUB_TOKEN_URL")
            .unwrap_or_else(|_| GITHUB_TOKEN_URL.into()),
        scope: String::new(),
    }
}

fn copilot_token_url() -> String {
    std::env::var("PASSERELLE_COPILOT_TOKEN_URL").unwrap_or_else(|_| COPILOT_TOKEN_URL.into())
}

/// Begin the device login. Show `user_code` and `verification_url` to the user.
pub async fn start(client: &reqwest::Client) -> Result<DeviceStart> {
    device::start(client, &config()).await
}

/// Finish the device login and exchange the GitHub token for a Copilot token.
pub async fn finish(client: &reqwest::Client, start: &DeviceStart) -> Result<CopilotTokens> {
    let github: TokenSet = device::poll(client, &config(), start).await?;
    exchange(client, &github.access_token).await
}

#[derive(Debug, Deserialize)]
struct CopilotEndpoints {
    #[serde(default)]
    api: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CopilotTokenResponse {
    token: String,
    #[serde(default)]
    expires_at: Option<i64>,
    #[serde(default)]
    endpoints: Option<CopilotEndpoints>,
}

/// Swap a GitHub access token for a short-lived Copilot token.
pub async fn exchange(
    client: &reqwest::Client,
    github_access_token: &str,
) -> Result<CopilotTokens> {
    let response = client
        .get(copilot_token_url())
        .header("authorization", format!("token {github_access_token}"))
        .header("accept", "application/json")
        .header("user-agent", "GitHubCopilotChat/0.26.7")
        .header("editor-version", "vscode/1.96.0")
        .header("editor-plugin-version", "copilot-chat/0.26.7")
        .header("copilot-integration-id", INTEGRATION_ID)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .context("Copilot token exchange")?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Copilot token exchange HTTP {status}: {}", text.trim());
    }
    let parsed: CopilotTokenResponse =
        serde_json::from_str(&text).context("parse Copilot token response")?;
    let api_base = parsed
        .endpoints
        .and_then(|e| e.api)
        .map(|u| u.trim().trim_end_matches('/').to_string())
        .filter(|u| !u.is_empty());
    Ok(CopilotTokens {
        github_access_token: github_access_token.to_string(),
        copilot_token: parsed.token,
        expires_at: parsed.expires_at,
        api_base,
    })
}

/// Re-exchange when the Copilot token is close to expiry. The GitHub token is
/// long-lived, so no user interaction is needed.
pub async fn ensure_fresh(
    client: &reqwest::Client,
    tokens: &CopilotTokens,
) -> Result<CopilotTokens> {
    if device::is_expired(tokens.expires_at) {
        exchange(client, &tokens.github_access_token).await
    } else {
        Ok(tokens.clone())
    }
}
