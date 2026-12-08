//! OpenAI ChatGPT OAuth (the Codex PKCE flow) and the optional API-key
//! exchange. Experimental: OpenAI does not document this flow for third-party
//! clients, and using it outside Codex may violate their terms.
//!
//! The flow is deliberately isolated: callers receive a token bundle and
//! decide whether the exchanged API key works on the standard API or whether
//! the Codex Responses adapter is needed.

use anyhow::{bail, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use url::Url;

pub const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
const AUTH_URL: &str = "https://auth.openai.com/oauth/authorize";
const TOKEN_URL: &str = "https://auth.openai.com/oauth/token";
const SCOPES: &str =
    "openid profile email offline_access api.connectors.read api.connectors.invoke";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAITokens {
    pub access_token: String,
    pub refresh_token: String,
    pub id_token: String,
    pub account_id: Option<String>,
    /// Unix seconds.
    pub expires_at: Option<i64>,
    /// The API-key token obtained through the token exchange, when OpenAI
    /// accepts it against the standard API.
    pub api_key: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    id_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

fn auth_url() -> String {
    std::env::var("PASSERELLE_OPENAI_AUTH_URL").unwrap_or_else(|_| AUTH_URL.into())
}
fn token_url() -> String {
    std::env::var("PASSERELLE_OPENAI_TOKEN_URL").unwrap_or_else(|_| TOKEN_URL.into())
}
fn client_id() -> String {
    std::env::var("PASSERELLE_OPENAI_CLIENT_ID").unwrap_or_else(|_| CLIENT_ID.into())
}

fn pkce() -> (String, String) {
    let verifier = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

fn id_token_claims(id_token: &str) -> Option<serde_json::Value> {
    let payload = id_token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn account_id_from_id_token(id_token: &str) -> Option<String> {
    id_token_claims(id_token).and_then(|v| {
        v.get("chatgpt_account_id")
            .and_then(|v| v.as_str())
            .map(str::to_string)
    })
}

fn jwt_exp(token: &str) -> Option<i64> {
    id_token_claims(token)?.get("exp")?.as_i64()
}

pub fn cli_auth_path() -> std::path::PathBuf {
    std::env::var("CODEX_AUTH_FILE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::var("HOME")
                .map(|home| std::path::Path::new(&home).join(".codex/auth.json"))
                .unwrap_or_else(|_| std::path::PathBuf::from(".codex/auth.json"))
        })
}

/// Adopt the session stored by the official Codex CLI (`~/.codex/auth.json`).
pub fn from_cli_auth() -> Option<OpenAITokens> {
    let text = std::fs::read_to_string(cli_auth_path()).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    if let Some(tokens) = value.get("tokens") {
        let access_token = tokens.get("access_token")?.as_str()?.to_string();
        let refresh_token = tokens
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let id_token = tokens
            .get("id_token")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let account_id = tokens
            .get("account_id")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| account_id_from_id_token(&id_token));
        let expires_at = jwt_exp(&access_token);
        let api_key = value
            .get("OPENAI_API_KEY")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        return Some(OpenAITokens {
            access_token,
            refresh_token,
            id_token,
            account_id,
            expires_at,
            api_key,
        });
    }
    let api_key = value
        .get("OPENAI_API_KEY")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    Some(OpenAITokens {
        access_token: String::new(),
        refresh_token: String::new(),
        id_token: String::new(),
        account_id: None,
        expires_at: None,
        api_key: Some(api_key),
    })
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

pub async fn login(client: &reqwest::Client) -> Result<OpenAITokens> {
    let (verifier, challenge) = pkce();
    let state = uuid::Uuid::new_v4().simple().to_string();

    // Codex's registered callback ports are 1455 and 1457; fall back to a
    // random loopback port for local builds where those are busy.
    let listener = match tokio::net::TcpListener::bind("127.0.0.1:1455").await {
        Ok(l) => l,
        Err(_) => match tokio::net::TcpListener::bind("127.0.0.1:1457").await {
            Ok(l) => l,
            Err(_) => tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .context("bind OAuth callback")?,
        },
    };
    let port = listener.local_addr()?.port();
    let redirect = format!("http://localhost:{port}/auth/callback");

    let mut url = Url::parse(&auth_url())?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &client_id())
        .append_pair("redirect_uri", &redirect)
        .append_pair("scope", SCOPES)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("id_token_add_organizations", "true")
        .append_pair("codex_cli_simplified_flow", "true")
        .append_pair("originator", "codex_cli_rs");
    open_browser(url.as_str());

    let deadline = tokio::time::Instant::now() + Duration::from_secs(300);
    let (mut socket, query) = loop {
        let (mut socket, _) = tokio::time::timeout_at(deadline, listener.accept())
            .await
            .context("OpenAI login timed out (5 minutes)")??;
        let mut buf = vec![0u8; 16 * 1024];
        let n = socket.read(&mut buf).await.unwrap_or(0);
        if n == 0 {
            continue;
        }
        let request = String::from_utf8_lossy(&buf[..n]);
        let first = request.lines().next().unwrap_or("");
        let path = first.split_whitespace().nth(1).unwrap_or("");
        if !path.starts_with("/auth/callback") {
            let _ = socket
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            continue;
        }
        let query = path
            .split_once('?')
            .map(|(_, q)| q)
            .unwrap_or("")
            .to_string();
        break (socket, query);
    };
    let params: std::collections::HashMap<String, String> =
        url::form_urlencoded::parse(query.as_bytes())
            .into_owned()
            .collect();

    if params.get("state").map(String::as_str) != Some(state.as_str()) {
        let _ = respond(&mut socket, "State mismatch. Close this tab and try again.").await;
        bail!("OpenAI login state mismatch");
    }
    if let Some(error) = params.get("error") {
        let description = params.get("error_description").cloned().unwrap_or_default();
        let _ = respond(
            &mut socket,
            "OpenAI sign-in was refused. You can close this tab.",
        )
        .await;
        bail!("OpenAI login refused: {error} {description}");
    }
    let code = params
        .get("code")
        .cloned()
        .context("OpenAI callback has no code")?;
    let _ = respond(
        &mut socket,
        "Claude Passerelle est connecté à ChatGPT. Tu peux fermer cet onglet.",
    )
    .await;

    let token = exchange_code(client, &code, &redirect, &verifier).await?;
    let account_id = token.id_token.as_deref().and_then(account_id_from_id_token);
    let api_key = exchange_api_key(client, token.id_token.as_deref().unwrap_or(""))
        .await
        .ok()
        .filter(|key| !key.is_empty());

    let expires_at = token
        .expires_in
        .map(|s| now_secs() + s)
        .or_else(|| jwt_exp(&token.access_token));
    Ok(OpenAITokens {
        access_token: token.access_token,
        refresh_token: token.refresh_token.unwrap_or_default(),
        id_token: token.id_token.unwrap_or_default(),
        account_id,
        expires_at,
        api_key,
    })
}

async fn exchange_code(
    client: &reqwest::Client,
    code: &str,
    redirect: &str,
    verifier: &str,
) -> Result<TokenResponse> {
    let params = [
        ("grant_type", "authorization_code"),
        ("client_id", &client_id()),
        ("code", code),
        ("redirect_uri", redirect),
        ("code_verifier", verifier),
    ];
    let response = client
        .post(token_url())
        .form(&params)
        .send()
        .await
        .context("OpenAI token exchange")?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("OpenAI token exchange HTTP {status}: {text}");
    }
    serde_json::from_str(&text).context("parse OpenAI token response")
}

async fn exchange_api_key(client: &reqwest::Client, id_token: &str) -> Result<String> {
    if id_token.is_empty() {
        bail!("no id_token");
    }
    let params = [
        (
            "grant_type",
            "urn:ietf:params:oauth:grant-type:token-exchange",
        ),
        ("client_id", &client_id()),
        ("requested_token", "openai-api-key"),
        ("subject_token", id_token),
        (
            "subject_token_type",
            "urn:ietf:params:oauth:token-type:id_token",
        ),
    ];
    let response = client
        .post(token_url())
        .form(&params)
        .send()
        .await
        .context("OpenAI API key exchange")?;
    if !response.status().is_success() {
        bail!("OpenAI API key exchange HTTP {}", response.status());
    }
    #[derive(Deserialize)]
    struct KeyResponse {
        access_token: String,
    }
    let key: KeyResponse = response.json().await.context("parse API key exchange")?;
    Ok(key.access_token)
}

/// Does the exchanged key work on the standard OpenAI API? If yes, the host
/// can reuse the Chat Completions adapter; if no, the Codex Responses adapter
/// is required.
pub async fn probe_api_key(client: &reqwest::Client, key: &str) -> bool {
    client
        .get("https://api.openai.com/v1/models")
        .bearer_auth(key)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

pub async fn refresh(client: &reqwest::Client, tokens: &OpenAITokens) -> Result<OpenAITokens> {
    if tokens.refresh_token.is_empty() {
        bail!("no OpenAI refresh token");
    }
    let params = [
        ("grant_type", "refresh_token"),
        ("client_id", &client_id()),
        ("refresh_token", &tokens.refresh_token),
    ];
    let response = client
        .post(token_url())
        .form(&params)
        .send()
        .await
        .context("OpenAI token refresh")?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("OpenAI refresh HTTP {status}: {text}");
    }
    let token: TokenResponse = serde_json::from_str(&text).context("parse refresh response")?;
    let id_token = token.id_token.unwrap_or_else(|| tokens.id_token.clone());
    Ok(OpenAITokens {
        access_token: token.access_token,
        refresh_token: token
            .refresh_token
            .unwrap_or_else(|| tokens.refresh_token.clone()),
        account_id: tokens
            .account_id
            .clone()
            .or_else(|| account_id_from_id_token(&id_token)),
        id_token,
        expires_at: token.expires_in.map(|s| now_secs() + s),
        api_key: tokens.api_key.clone(),
    })
}

pub fn is_expired(tokens: &OpenAITokens) -> bool {
    tokens
        .expires_at
        .or_else(|| jwt_exp(&tokens.access_token))
        .map(|at| at <= now_secs() + 60)
        .unwrap_or(false)
}

fn open_browser(url: &str) {
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    };
    let _ = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

async fn respond(socket: &mut tokio::net::TcpStream, message: &str) -> Result<()> {
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Claude Passerelle</title><body style=\"font-family:system-ui;padding:3rem;max-width:40rem;margin:auto\"><h1>Claude Passerelle</h1><p>{message}</p></body>"
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    socket.write_all(response.as_bytes()).await?;
    socket.flush().await?;
    Ok(())
}

/// Wait until the session is usable; used by the daemon to keep a login
/// attempt from leaking a stale token.
pub async fn ensure_fresh(client: &reqwest::Client, tokens: &OpenAITokens) -> Result<OpenAITokens> {
    if is_expired(tokens) {
        refresh(client, tokens).await
    } else {
        Ok(tokens.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_is_valid() {
        let (verifier, challenge) = pkce();
        assert!((43..=128).contains(&verifier.len()));
        assert!(!challenge.is_empty());
        assert!(!challenge.contains('='));
    }

    #[test]
    fn reads_account_id_from_id_token() {
        let payload = serde_json::json!({"chatgpt_account_id": "acc_123", "sub": "u"});
        let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(serde_json::to_vec(&payload).unwrap());
        let token = format!("header.{encoded}.sig");
        assert_eq!(account_id_from_id_token(&token).as_deref(), Some("acc_123"));
    }

    #[test]
    fn detects_expiry() {
        let mut t = OpenAITokens {
            access_token: "a".into(),
            refresh_token: "r".into(),
            id_token: String::new(),
            account_id: None,
            expires_at: Some(now_secs() - 1),
            api_key: None,
        };
        assert!(is_expired(&t));
        t.expires_at = Some(now_secs() + 3600);
        assert!(!is_expired(&t));
    }
}
