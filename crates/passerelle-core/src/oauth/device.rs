//! Generic OAuth 2.0 device-authorization flow (RFC 8628).
//!
//! Several CLI vendors hand out their free tier through a device login rather
//! than an API key: GitHub Copilot, x.ai and Google all use one. The flow is
//! identical, so it lives here once and each provider supplies its endpoints.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct DeviceConfig {
    pub client_id: String,
    pub device_url: String,
    pub token_url: String,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub interval_secs: u64,
    pub expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenSet {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Unix seconds.
    pub expires_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct DeviceResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default)]
    verification_uri_complete: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    interval: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Ask the provider for a device code. The caller shows `user_code` and
/// `verification_url` to the user, then calls [`poll`].
pub async fn start(client: &reqwest::Client, config: &DeviceConfig) -> Result<DeviceStart> {
    let mut form: Vec<(&str, &str)> = vec![("client_id", &config.client_id)];
    if !config.scope.is_empty() {
        form.push(("scope", &config.scope));
    }
    let response = client
        .post(&config.device_url)
        .form(&form)
        .header("accept", "application/json")
        .header(
            "user-agent",
            concat!("passerelle/", env!("CARGO_PKG_VERSION")),
        )
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .context("device authorization request")?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("device authorization HTTP {status}: {text}");
    }
    let parsed: DeviceResponse =
        serde_json::from_str(&text).context("parse device authorization response")?;
    Ok(DeviceStart {
        device_code: parsed.device_code,
        user_code: parsed.user_code,
        verification_url: parsed
            .verification_uri_complete
            .unwrap_or(parsed.verification_uri),
        interval_secs: parsed.interval.unwrap_or(5).clamp(1, 30),
        expires_in_secs: parsed.expires_in.unwrap_or(900),
    })
}

/// Poll the token endpoint until the user finishes the login, the code
/// expires, or the deadline passes.
pub async fn poll(
    client: &reqwest::Client,
    config: &DeviceConfig,
    start: &DeviceStart,
) -> Result<TokenSet> {
    let deadline = now_secs() + start.expires_in_secs as i64;
    loop {
        if now_secs() > deadline {
            bail!("device login expired before it was completed");
        }
        let response = client
            .post(&config.token_url)
            .form(&[
                ("client_id", config.client_id.as_str()),
                ("device_code", start.device_code.as_str()),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ])
            .header("accept", "application/json")
            .header(
                "user-agent",
                concat!("passerelle/", env!("CARGO_PKG_VERSION")),
            )
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .context("device token request")?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let parsed: TokenResponse = match serde_json::from_str(&text) {
            Ok(parsed) => parsed,
            Err(_) => bail!("device token HTTP {status}: {text}"),
        };
        if let Some(token) = parsed.access_token {
            return Ok(TokenSet {
                access_token: token,
                refresh_token: parsed.refresh_token,
                expires_at: parsed.expires_in.map(|s| now_secs() + s),
            });
        }
        match parsed.error.as_deref() {
            // The user has not confirmed yet: keep waiting.
            Some("authorization_pending") | Some("slow_down") => {
                tokio::time::sleep(Duration::from_secs(start.interval_secs)).await;
            }
            Some(other) => bail!(
                "device login refused: {other} {}",
                parsed.error_description.unwrap_or_default()
            ),
            None => bail!("device token response has no access_token (HTTP {status})"),
        }
    }
}

/// An unknown expiry is treated as expired: the CLI's device flow does not
/// always report `expires_in`, and assuming validity turns every later call
/// into a 401 instead of a silent refresh.
pub fn is_expired(expires_at: Option<i64>) -> bool {
    expires_at.map(|at| at <= now_secs() + 60).unwrap_or(true)
}

#[cfg(test)]
mod parse_tests {
    use super::*;

    #[test]
    fn reads_expires_in_from_a_refresh_response() {
        // The x.ai token endpoint answers `expires_in: 21600`; a parse that
        // drops it leaves the bundle with no expiry forever.
        let raw = r#"{"access_token":"a","expires_in":21600,"refresh_token":"r"}"#;
        let parsed: TokenResponse = serde_json::from_str(raw).expect("parse");
        assert_eq!(parsed.expires_in, Some(21600));
        assert!(parsed.access_token.is_some());
        assert!(!is_expired(Some(now_secs() + 21600)));
        assert!(is_expired(None));
    }
}
