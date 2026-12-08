//! x.ai (Grok Build) OAuth.
//!
//! The Grok CLI signs in with an OIDC device flow and talks to a subscription
//! proxy at `cli-chat-proxy.grok.com`, which bills the plan's quota. That proxy
//! rejects any request without an `x-grok-client-version` header with HTTP 426.
//!
//! Endpoints and client id are the ones the official CLI uses.

use anyhow::{bail, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::device::{self, DeviceConfig, DeviceStart, TokenSet};

pub const CLIENT_ID: &str = "b1a00492-073a-47ea-816f-4c329264a828";
const DEVICE_URL: &str = "https://auth.x.ai/oauth2/device/code";
const TOKEN_URL: &str = "https://auth.x.ai/oauth2/token";
/// The CLI's documented scope is rejected with `invalid_scope` by the device
/// endpoint, which accepts an empty scope instead. The key the CLI uses in
/// auth.json is kept separately.
const SCOPE: &str = "";
const AUTH_KEY: &str = "https://auth.x.ai::b1a00492-073a-47ea-816f-4c329264a828";

/// Sent on every inference request; the proxy answers 426 without it.
/// These are the exact values the official CLI (grok-shell 1.0.97) sends.
pub const CLIENT_VERSION: &str = "1.0.97";
pub const CLIENT_IDENTIFIER: &str = "grok-shell";
pub const CLIENT_MODE: &str = "headless";

/// Where the official CLI stores its session, so Passerelle can reuse the
/// token it already obtained instead of asking for a second login.
pub fn cli_auth_path() -> std::path::PathBuf {
    std::env::var("GROK_AUTH_FILE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::var("HOME")
                .map(|home| std::path::Path::new(&home).join(".grok/auth.json"))
                .unwrap_or_else(|_| std::path::PathBuf::from(".grok/auth.json"))
        })
}

/// Read the CLI's session so a host can adopt it.
pub fn from_cli_auth() -> Option<GrokTokens> {
    parse_cli_auth(&std::fs::read_to_string(cli_auth_path()).ok()?)
}

/// Parse the CLI's `auth.json`. Exposed for tests: the shape varies between
/// builds (RFC 3339 or epoch `expires_at`), so both are covered.
fn parse_cli_auth(text: &str) -> Option<GrokTokens> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let entry = match value.get(AUTH_KEY) {
        Some(entry) => entry,
        // A flat object is the entry itself; otherwise the first account wins.
        None if value.get("key").is_some() => &value,
        None => value.as_object().and_then(|map| map.values().next())?,
    };
    let access_token = entry.get("key")?.as_str()?.to_string();
    // The CLI writes `expires_at` as an RFC 3339 string; older builds wrote a
    // number. Accept both, then trust the token's own `exp` claim.
    let expires_at = entry
        .get("expires_at")
        .and_then(|value| match value {
            Value::String(text) => chrono::DateTime::parse_from_rfc3339(text)
                .ok()
                .map(|date| date.timestamp())
                .or_else(|| text.parse::<i64>().ok()),
            Value::Number(number) => number
                .as_i64()
                .or_else(|| number.as_f64().map(|secs| secs as i64)),
            _ => None,
        })
        .or_else(|| jwt_exp(&access_token));
    Some(GrokTokens {
        access_token,
        refresh_token: entry
            .get("refresh_token")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        expires_at,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrokTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Unix seconds.
    pub expires_at: Option<i64>,
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Read `exp` from a JWT access token, the x.ai token's own expiry.
fn jwt_exp(token: &str) -> Option<i64> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    serde_json::from_slice::<Value>(&bytes)
        .ok()?
        .get("exp")?
        .as_i64()
}

fn config() -> DeviceConfig {
    DeviceConfig {
        client_id: std::env::var("PASSERELLE_GROK_CLIENT_ID").unwrap_or_else(|_| CLIENT_ID.into()),
        device_url: std::env::var("PASSERELLE_GROK_DEVICE_URL")
            .unwrap_or_else(|_| DEVICE_URL.into()),
        token_url: std::env::var("PASSERELLE_GROK_TOKEN_URL").unwrap_or_else(|_| TOKEN_URL.into()),
        scope: std::env::var("PASSERELLE_GROK_SCOPE").unwrap_or_else(|_| SCOPE.into()),
    }
}

pub async fn start(client: &reqwest::Client) -> Result<DeviceStart> {
    device::start(client, &config()).await
}

pub async fn finish(client: &reqwest::Client, start: &DeviceStart) -> Result<GrokTokens> {
    let set: TokenSet = device::poll(client, &config(), start).await?;
    Ok(GrokTokens {
        access_token: set.access_token,
        refresh_token: set.refresh_token,
        expires_at: set.expires_at,
    })
}

pub async fn refresh(client: &reqwest::Client, tokens: &GrokTokens) -> Result<GrokTokens> {
    let Some(refresh_token) = tokens.refresh_token.as_deref().filter(|t| !t.is_empty()) else {
        bail!("no Grok refresh token; sign in again");
    };
    let response = client
        .post(&config().token_url)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", &config().client_id),
            ("refresh_token", refresh_token),
        ])
        .header("accept", "application/json")
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .context("Grok token refresh")?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Grok refresh HTTP {status}: {}", text.trim());
    }
    // Parse the raw body: x.ai answers `expires_in`, and the access token is a
    // JWT whose `exp` is authoritative when the field is absent.
    #[derive(Deserialize)]
    struct Refreshed {
        access_token: String,
        #[serde(default)]
        refresh_token: Option<String>,
        #[serde(default)]
        expires_in: Option<i64>,
    }
    let parsed: Refreshed = serde_json::from_str(&text).context("parse Grok refresh response")?;
    let expires_at = parsed
        .expires_in
        .map(|s| now_secs() + s)
        .or_else(|| jwt_exp(&parsed.access_token))
        .or(tokens.expires_at);
    Ok(GrokTokens {
        access_token: parsed.access_token,
        refresh_token: parsed.refresh_token.or(tokens.refresh_token.clone()),
        expires_at,
    })
}

pub async fn ensure_fresh(client: &reqwest::Client, tokens: &GrokTokens) -> Result<GrokTokens> {
    if device::is_expired(tokens.expires_at) {
        refresh(client, tokens).await
    } else {
        Ok(tokens.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_version_is_never_empty() {
        // The proxy returns 426 without it, so it must not be blank.
        assert!(!CLIENT_VERSION.trim().is_empty());
    }

    #[test]
    fn parses_the_cli_rfc3339_expiry() {
        let text = r#"{
            "https://auth.x.ai::b1a00492-073a-47ea-816f-4c329264a828": {
                "key": "not-a-jwt",
                "refresh_token": "refresh",
                "expires_at": "2026-12-01T16:53:59.658719374Z"
            }
        }"#;
        let tokens = parse_cli_auth(text).expect("parse");
        assert_eq!(tokens.access_token, "not-a-jwt");
        assert_eq!(tokens.refresh_token.as_deref(), Some("refresh"));
        assert_eq!(tokens.expires_at, Some(1_796_144_039));
    }

    #[test]
    fn parses_a_numeric_expiry() {
        let text = r#"{"key": "token", "expires_at": 1796144039}"#;
        let tokens = parse_cli_auth(text).expect("parse");
        assert_eq!(tokens.expires_at, Some(1_796_144_039));
    }
}
