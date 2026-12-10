//! Mistral Vibe CLI sign-in.
//!
//! Vibe keeps an API key in the OS keyring (or the environment / `~/.vibe/.env`),
//! or an OIDC bundle from its `vibe` login. Passerelle adopts whichever one is
//! there. The OIDC client id is read from that bundle or from the installed
//! CLI: it is never copied into this repository.
//!
//! A Vibe-provisioned API key bills the Vibe subscription only when the request
//! carries `metadata.call_source = "vibe_code"`; without it the same key is
//! refused with `402 billing_api_budget_exhausted`. That header is added by the
//! OpenAI-compatible adapter for hosts flagged `vibe`.

use anyhow::{bail, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

const KEYRING_SERVICE: &str = "ai.mistral.vibe";
const LEGACY_KEYRING_SERVICE: &str = "vibe";
const KEYRING_USERNAME: &str = "MISTRAL_API_KEY";
const OIDC_KEYRING_SERVICE: &str = "ai.mistral.vibe.oidc";
const OIDC_KEYRING_ENTRY: &str = "cli-oidc:v1:tokens";
const DEFAULT_TOKEN_URL: &str = "https://auth.mistral.ai/oauth2/token";
const CLIENT_ID_ENV: &str = "VIBE_CLI_OIDC_CLIENT_ID";
/// Issuers Vibe's own CLI is registered with; a stored bundle naming another
/// one is not trusted with its refresh token.
const KNOWN_ISSUERS: [&str; 1] = ["https://auth.mistral.ai"];

/// The token bundle Vibe stores after `vibe` sign-in.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VibeTokens {
    pub version: Option<u32>,
    pub issuer: Option<String>,
    pub client_id: Option<String>,
    pub audience: Option<String>,
    pub subject: Option<String>,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    /// Unix seconds, fractional.
    pub expires_at: Option<f64>,
    pub id_token_expires_at: Option<f64>,
    pub tenant: Option<Value>,
    pub session_id: Option<String>,
    pub nonce: Option<String>,
}

fn now_secs() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.0
}

/// A Vibe API key: its OS keyring first (what the CLI writes), then the
/// environment, then `~/.vibe/.env`. The second value names where it came from.
pub fn cli_api_key() -> Option<(String, &'static str)> {
    for service in [KEYRING_SERVICE, LEGACY_KEYRING_SERVICE] {
        if let Some(key) = crate::os_keyring::get(service, KEYRING_USERNAME) {
            let key = key.trim().to_string();
            if !key.is_empty() {
                return Some((key, "keyring"));
            }
        }
    }
    if let Ok(key) = std::env::var(KEYRING_USERNAME) {
        let key = key.trim().to_string();
        if !key.is_empty() {
            return Some((key, "environment"));
        }
    }
    let key = env_file_key(&vibe_home().join(".env"))?;
    Some((key, "~/.vibe/.env"))
}

/// The OIDC bundle Vibe stores for `vibe` sign-in: its keyring slot first,
/// else the private JSON file. The second value names where it came from.
pub fn cli_tokens() -> Option<(VibeTokens, &'static str)> {
    if let Some(raw) = crate::os_keyring::get(OIDC_KEYRING_SERVICE, OIDC_KEYRING_ENTRY) {
        if let Some(tokens) = parse_bundle(&decode_stored(&raw)) {
            return Some((tokens, "keyring"));
        }
    }
    let text = std::fs::read_to_string(vibe_home().join("oidc_tokens.json")).ok()?;
    Some((parse_bundle(&text)?, "~/.vibe/oidc_tokens.json"))
}

/// Where Vibe keeps its state; `VIBE_HOME` overrides it, as for the CLI.
fn vibe_home() -> PathBuf {
    std::env::var("VIBE_HOME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|home| Path::new(&home).join(".vibe"))
        })
        .unwrap_or_else(|| PathBuf::from(".vibe"))
}

/// `MISTRAL_API_KEY=…` in Vibe's `.env`, with optional `export` and quotes.
fn env_file_key(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name.trim() != KEYRING_USERNAME {
            continue;
        }
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

/// macOS `security -w` prints hex for some stored values; Vibe decodes that on
/// read. Accept both encodings.
fn decode_stored(raw: &str) -> String {
    let raw = raw.trim();
    if raw.starts_with('{') {
        return raw.to_string();
    }
    if !raw.is_ascii() || !raw.len().is_multiple_of(2) {
        return raw.to_string();
    }
    let decoded = (0..raw.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&raw[i..i + 2], 16).ok())
        .collect::<Option<Vec<u8>>>()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    decoded
        .filter(|text| text.trim_start().starts_with('{'))
        .unwrap_or_else(|| raw.to_string())
}

/// Vibe's file store wraps the bundle in `{"version":1,"entries":{…}}`; the
/// keyring stores it directly. Accept both, plus a JSON-string entry.
fn parse_bundle(text: &str) -> Option<VibeTokens> {
    let value: Value = serde_json::from_str(text).ok()?;
    let mut tokens = if let Some(entries) = value.get("entries").and_then(Value::as_object) {
        entries
            .iter()
            .find_map(|(key, entry)| {
                if !key.starts_with("cli-oidc:") {
                    return None;
                }
                parse_entry(entry)
            })
            .or_else(|| entries.values().find_map(parse_entry))?
    } else {
        serde_json::from_value(value).ok()?
    };
    if tokens.expires_at.is_none() {
        tokens.expires_at = jwt_exp(&tokens.access_token);
    }
    if tokens.access_token.trim().is_empty() {
        return None;
    }
    Some(tokens)
}

fn parse_entry(entry: &Value) -> Option<VibeTokens> {
    match entry {
        Value::String(text) => serde_json::from_str(text).ok(),
        other => serde_json::from_value(other.clone()).ok(),
    }
}

fn jwt_exp(token: &str) -> Option<f64> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    serde_json::from_slice::<Value>(&bytes)
        .ok()?
        .get("exp")?
        .as_i64()
        .map(|exp| exp as f64)
}

/// The OIDC client id from the installed Vibe CLI's own registration, when the
/// stored bundle does not carry one.
fn cli_client_id() -> Option<String> {
    let text = std::fs::read_to_string(cli_oidc_config_path()?).ok()?;
    let at = text.find("https://auth.mistral.ai")?;
    // Stay inside this registration's block so another issuer's client id
    // further down the file cannot be picked up.
    let tail = &text[at..];
    let block = tail
        .find("https://auth.")
        .filter(|next| *next > 0)
        .map(|next| &tail[..next])
        .unwrap_or(tail);
    let start = block.find("client_id=\"")? + "client_id=\"".len();
    let end = block[start..].find('"')? + start;
    let id = block[start..end].trim();
    (!id.is_empty()).then(|| id.to_string())
}

fn cli_oidc_config_path() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let home = Path::new(&home);
    // uv tool installs and pipx keep the package under a venv `lib/pythonX`.
    for root in [
        home.join(".local/share/uv/tools/mistral-vibe/lib"),
        home.join(".local/pipx/venvs/mistral-vibe/lib"),
        home.join(".local/lib"),
    ] {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let candidate = entry
                .path()
                .join("site-packages/vibe/setup/auth/_oidc_config.py");
            if candidate.is_file() {
                return Some(candidate);
            }
            let user = entry.path().join("vibe/setup/auth/_oidc_config.py");
            if user.is_file() {
                return Some(user);
            }
        }
    }
    None
}

fn token_url(tokens: &VibeTokens) -> Result<String> {
    let Some(issuer) = tokens.issuer.as_deref() else {
        return Ok(DEFAULT_TOKEN_URL.to_string());
    };
    let issuer = issuer.trim_end_matches('/');
    if !KNOWN_ISSUERS.contains(&issuer) {
        bail!("Mistral Vibe session names an unknown issuer: {issuer}");
    }
    Ok(format!("{issuer}/oauth2/token"))
}

pub async fn refresh(client: &reqwest::Client, tokens: &VibeTokens) -> Result<VibeTokens> {
    let refresh_token = tokens
        .refresh_token
        .as_deref()
        .filter(|token| !token.is_empty())
        .context("no Mistral Vibe refresh token; sign in with `vibe` again")?;
    let client_id = tokens
        .client_id
        .clone()
        .filter(|id| !id.trim().is_empty())
        .or_else(|| {
            std::env::var(CLIENT_ID_ENV)
                .ok()
                .filter(|id| !id.trim().is_empty())
        })
        .or_else(cli_client_id)
        .context("no Mistral Vibe OIDC client id; set VIBE_CLI_OIDC_CLIENT_ID")?;
    let response = client
        .post(token_url(tokens)?)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id.as_str()),
        ])
        .header("accept", "application/json")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .context("Mistral Vibe token refresh")?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Mistral Vibe refresh HTTP {status}: {}", text.trim());
    }
    #[derive(Deserialize)]
    struct Refreshed {
        access_token: String,
        #[serde(default)]
        refresh_token: Option<String>,
        #[serde(default)]
        expires_in: Option<f64>,
        #[serde(default)]
        id_token: Option<String>,
    }
    let parsed: Refreshed =
        serde_json::from_str(&text).context("parse Mistral Vibe refresh response")?;
    let expires_at = parsed
        .expires_in
        .map(|secs| now_secs() + secs)
        .or_else(|| jwt_exp(&parsed.access_token))
        .or(tokens.expires_at);
    Ok(VibeTokens {
        access_token: parsed.access_token,
        refresh_token: parsed
            .refresh_token
            .or_else(|| tokens.refresh_token.clone()),
        id_token: parsed.id_token.or_else(|| tokens.id_token.clone()),
        expires_at,
        ..tokens.clone()
    })
}

pub async fn ensure_fresh(client: &reqwest::Client, tokens: &VibeTokens) -> Result<VibeTokens> {
    let fresh = tokens.expires_at.is_some_and(|exp| exp > now_secs() + 30.0);
    if fresh {
        Ok(tokens.clone())
    } else {
        refresh(client, tokens).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_single_file_entry() {
        let bundle = r#"{"version":1,"issuer":"https://auth.mistral.ai",
            "client_id":"cid","audience":"https://api.mistral.ai","subject":"s",
            "access_token":"token","refresh_token":"refresh","id_token":"id",
            "expires_at":1796144039.5}"#;
        let text = format!(r#"{{"version":1,"entries":{{"cli-oidc:v1:tokens":{bundle:?}}}}}"#);
        let tokens = parse_bundle(&text).expect("parse");
        assert_eq!(tokens.access_token, "token");
        assert_eq!(tokens.refresh_token.as_deref(), Some("refresh"));
        assert_eq!(tokens.expires_at, Some(1_796_144_039.5));
    }

    #[test]
    fn reads_a_plain_bundle() {
        let tokens = parse_bundle(r#"{"access_token":"token"}"#).expect("parse");
        assert_eq!(tokens.access_token, "token");
        assert_eq!(tokens.refresh_token, None);
    }

    #[test]
    fn reads_vibes_env_file() {
        let dir = std::env::temp_dir().join(format!("passerelle-vibe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join(".env");
        std::fs::write(&path, "OTHER=1\nexport MISTRAL_API_KEY=\" secret \"\n").expect("write");
        assert_eq!(env_file_key(&path).as_deref(), Some("secret"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
