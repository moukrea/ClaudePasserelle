//! Tencent CodeBuddy Code login.
//!
//! The CLI's first run opens a browser and polls for the result; no API key is
//! needed for the Free plan (the key is only for key-based or enterprise auth).
//! The flow is a `state` handshake rather than RFC 8628, so it lives here.
//!
//! The endpoints below are the ones the community CLI wrappers use; they are
//! not published by Tencent, so each is overridable by environment variable.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

const BASE_URL: &str = "https://www.codebuddy.ai";
const STATE_PATH: &str = "/v2/plugin/auth/state?platform=CLI";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeBuddyStart {
    pub state: String,
    pub verification_url: String,
    pub interval_secs: u64,
    pub expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeBuddyTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Unix seconds.
    pub expires_at: Option<i64>,
}

fn base_url() -> String {
    std::env::var("CODEBUDDY_BASE_URL")
        .unwrap_or_else(|_| BASE_URL.into())
        .trim_end_matches('/')
        .to_string()
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Ask for a login state. Show `verification_url` to the user, then poll.
pub async fn start(client: &reqwest::Client) -> Result<CodeBuddyStart> {
    let url = format!("{}{}", base_url(), STATE_PATH);
    let response = client
        .post(&url)
        .header("accept", "application/json")
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .with_context(|| format!("CodeBuddy state request to {url}"))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("CodeBuddy state HTTP {status}: {}", text.trim());
    }
    #[derive(Deserialize)]
    struct StateResponse {
        #[serde(default)]
        data: Option<Box<StateResponse>>,
        #[serde(default)]
        state: Option<String>,
        #[serde(default)]
        auth_url: Option<String>,
        #[serde(default, rename = "authUrl")]
        auth_url_camel: Option<String>,
        #[serde(default)]
        expires_in: Option<u64>,
        #[serde(default)]
        interval: Option<u64>,
    }
    let parsed: StateResponse =
        serde_json::from_str(&text).context("parse CodeBuddy state response")?;
    // The API wraps its payload: {"code":0,"msg":"OK","data":{...}}.
    let parsed = match parsed.data {
        Some(data) => *data,
        None => parsed,
    };
    let state = parsed
        .state
        .clone()
        .context("CodeBuddy state response has no state")?;
    let verification_url = parsed
        .auth_url
        .or(parsed.auth_url_camel)
        .unwrap_or_else(|| format!("{}/login?state={state}", base_url()));
    Ok(CodeBuddyStart {
        state,
        verification_url,
        interval_secs: parsed.interval.unwrap_or(5).clamp(1, 30),
        expires_in_secs: parsed.expires_in.unwrap_or(1800),
    })
}

/// Poll until the browser login completes.
pub async fn poll(client: &reqwest::Client, start: &CodeBuddyStart) -> Result<CodeBuddyTokens> {
    let token_url = std::env::var("CODEBUDDY_TOKEN_URL")
        .unwrap_or_else(|_| format!("{}/v2/plugin/auth/token?platform=CLI", base_url()));
    let deadline = now_secs() + start.expires_in_secs as i64;
    loop {
        if now_secs() > deadline {
            bail!("CodeBuddy login expired before it was completed");
        }
        let response = client
            .post(&token_url)
            .form(&[("state", start.state.as_str())])
            .header("accept", "application/json")
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await
            .context("CodeBuddy token request")?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if status.is_success() {
            #[derive(Deserialize)]
            struct TokenResponse {
                #[serde(default)]
                access_token: Option<String>,
                #[serde(default)]
                token: Option<String>,
                #[serde(default)]
                refresh_token: Option<String>,
                #[serde(default)]
                expires_in: Option<i64>,
            }
            if let Ok(parsed) = serde_json::from_str::<TokenResponse>(&text) {
                if let Some(token) = parsed.access_token.or(parsed.token) {
                    return Ok(CodeBuddyTokens {
                        access_token: token,
                        refresh_token: parsed.refresh_token,
                        expires_at: parsed.expires_in.map(|s| now_secs() + s),
                    });
                }
            }
            bail!(
                "CodeBuddy token response has no access_token: {}",
                text.trim()
            );
        }
        if status.as_u16() == 404 {
            bail!("CodeBuddy token endpoint not found (is CODEBUDDY_TOKEN_URL set?)");
        }
        tokio::time::sleep(std::time::Duration::from_secs(start.interval_secs)).await;
    }
}
