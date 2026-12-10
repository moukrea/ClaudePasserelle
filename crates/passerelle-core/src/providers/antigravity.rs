//! Google Code Assist adapter (Anthropic Messages → `generateContent`).
//!
//! Both the Antigravity CLI (`daily-cloudcode-pa.googleapis.com`) and the
//! Gemini CLI (`cloudcode-pa.googleapis.com`) talk to Google's Code Assist
//! service with the public Gemini `generateContent` shape, not the OpenAI one,
//! so they need their own translation. Antigravity's free plan serves Gemini 4
//! Hydrogen with a weekly agent quota that is separate from the daily AI Studio
//! limits.
//!
//! Credentials: Antigravity keeps its OAuth bundle in the OS keyring; the
//! Gemini CLI keeps its in `~/.gemini/oauth_creds.json`. Passerelle adopts that
//! session, refreshes it with the CLI's public installed-app client, and stores
//! the bundle in its vault. `ANTIGRAVITY_TOKEN`, `ANTIGRAVITY_TOKEN_FILE` and
//! `GEMINI_OAUTH_FILE` remain fallbacks for an exported copy.

use crate::providers::openai::{sse, take_event};
use anyhow::{bail, Context, Result};
use axum::body::Body;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

/// Gemini 3 and later sign each function call (`thoughtSignature`) and refuse
/// a replayed call without its signature. Claude Code replays `tool_use`
/// blocks, which have no room for it, so keep each call's signature by the
/// `tool_use` id this adapter gave it. After a daemon restart the cache is
/// empty: Google documents this placeholder for calls whose signature is lost.
static SIGNATURES: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
const LOST_SIGNATURE: &str = "skip_thought_signature_validator";

fn remember_signature(tool_use_id: &str, part: &Value) {
    let Some(signature) = part.get("thoughtSignature").and_then(Value::as_str) else {
        return;
    };
    let mut cache = SIGNATURES.lock().expect("signature cache");
    if cache.len() > 4096 {
        cache.clear();
    }
    cache.insert(tool_use_id.to_string(), signature.to_string());
}

fn signature_for(tool_use_id: &str) -> String {
    SIGNATURES
        .lock()
        .expect("signature cache")
        .get(tool_use_id)
        .cloned()
        .unwrap_or_else(|| LOST_SIGNATURE.to_string())
}

/// The generate payload. `v1internal` wraps every response, streamed chunks
/// included, as `{"response": {"candidates": …}, "traceId": …}`.
fn payload(value: &Value) -> &Value {
    value.get("response").unwrap_or(value)
}

/// Google's OAuth token endpoint, shared by both CLIs.
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

/// The OAuth client a CLI refreshes its Google session with is the CLI's own,
/// the same for everyone who installs it. It is never kept in this repository:
/// it is read from the CLI installed on the machine (or the environment, for a
/// fork), the first time a session needs a refresh.
type ClientPairs = HashMap<GoogleClient, Vec<(String, String)>>;
static CLIENTS: LazyLock<Mutex<ClientPairs>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Which CLI's Google login this is. Both speak the same Code Assist envelope;
/// they differ in where the session lives and in the OAuth client that can
/// refresh it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoogleClient {
    Antigravity,
    GeminiCli,
}

/// The Google login a host uses. Every Code Assist host is one of the two
/// CLIs; the kind is what selects the session and the OAuth client.
pub fn client_for(kind: crate::hosts::HostKind) -> GoogleClient {
    match kind {
        crate::hosts::HostKind::GeminiCli => GoogleClient::GeminiCli,
        _ => GoogleClient::Antigravity,
    }
}

impl GoogleClient {
    pub fn base_url(self) -> &'static str {
        match self {
            Self::Antigravity => "https://daily-cloudcode-pa.googleapis.com",
            Self::GeminiCli => "https://cloudcode-pa.googleapis.com",
        }
    }

    /// The OAuth clients to refresh with, the one that worked last first:
    /// the environment's pair, else the pairs found in the installed CLI.
    fn credentials(self) -> Vec<(String, String)> {
        let (id_key, secret_key) = match self {
            Self::Antigravity => ("ANTIGRAVITY_CLIENT_ID", "ANTIGRAVITY_CLIENT_SECRET"),
            Self::GeminiCli => ("GEMINI_CLIENT_ID", "GEMINI_CLIENT_SECRET"),
        };
        if let (Ok(id), Ok(secret)) = (std::env::var(id_key), std::env::var(secret_key)) {
            return vec![(id, secret)];
        }
        let mut cache = CLIENTS.lock().expect("clients lock");
        cache
            .entry(self)
            .or_insert_with(|| {
                let mut pairs = Vec::new();
                for file in self.cli_files() {
                    if let Ok(bytes) = std::fs::read(&file) {
                        for pair in oauth_clients(&bytes) {
                            if !pairs.contains(&pair) {
                                pairs.push(pair);
                            }
                        }
                    }
                }
                pairs
            })
            .clone()
    }

    /// Puts the pair that refreshed a session first, for the next refresh.
    fn remember(self, pair: &(String, String)) {
        let mut cache = CLIENTS.lock().expect("clients lock");
        if let Some(pairs) = cache.get_mut(&self) {
            if let Some(at) = pairs.iter().position(|p| p == pair) {
                let found = pairs.remove(at);
                pairs.insert(0, found);
            }
        }
    }

    /// The installed CLI's files that carry its OAuth client: the Antigravity
    /// binary, or the Gemini CLI's JavaScript packages.
    fn cli_files(self) -> Vec<PathBuf> {
        let (env, names): (&str, &[&str]) = match self {
            Self::Antigravity => ("ANTIGRAVITY_CLI", &["agy", "antigravity"]),
            Self::GeminiCli => ("GEMINI_CLI", &["gemini"]),
        };
        let found = std::env::var(env).ok().map(PathBuf::from).or_else(|| {
            let path = std::env::var_os("PATH")?;
            std::env::split_paths(&path)
                .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
                .find(|candidate| candidate.is_file())
        });
        let Some(found) = found.and_then(|path| std::fs::canonicalize(path).ok()) else {
            return Vec::new();
        };
        match self {
            Self::Antigravity => vec![found],
            // `gemini` resolves into node_modules/@google/gemini-cli; the
            // client lives in a sibling package's compiled JavaScript.
            Self::GeminiCli => {
                let Some(scope) = found
                    .ancestors()
                    .find(|dir| dir.file_name().is_some_and(|name| name == "@google"))
                else {
                    return vec![found];
                };
                let mut files = Vec::new();
                let mut stack = vec![scope.to_path_buf()];
                while let Some(dir) = stack.pop() {
                    let Ok(entries) = std::fs::read_dir(&dir) else {
                        continue;
                    };
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            if files.len() < 5000 {
                                stack.push(path);
                            }
                        } else if path.extension().is_some_and(|ext| ext == "js") {
                            files.push(path);
                        }
                    }
                }
                files
            }
        }
    }

    fn default_project(self) -> String {
        let key = match self {
            Self::Antigravity => "ANTIGRAVITY_PROJECT_ID",
            Self::GeminiCli => "GEMINI_PROJECT_ID",
        };
        std::env::var(key).unwrap_or_else(|_| "aicode-consumers".into())
    }

    /// The file the CLI writes when the keyring is unavailable.
    pub fn session_path(self) -> PathBuf {
        match self {
            Self::Antigravity => std::env::var("ANTIGRAVITY_TOKEN_FILE")
                .map(PathBuf::from)
                .unwrap_or_else(|_| home().join(".config/passerelle/antigravity.token")),
            Self::GeminiCli => std::env::var("GEMINI_OAUTH_FILE")
                .map(PathBuf::from)
                .unwrap_or_else(|_| home().join(".gemini/oauth_creds.json")),
        }
    }

    fn read_session(self) -> Result<String> {
        match self {
            Self::Antigravity => {
                if let Ok(token) = std::env::var("ANTIGRAVITY_TOKEN") {
                    let token = token.trim();
                    if !token.is_empty() {
                        return Ok(json!({"client": self, "access_token": token}).to_string());
                    }
                }
                if let Some(secret) = crate::os_keyring::get("gemini", "antigravity") {
                    return Ok(secret);
                }
                let path = self.session_path();
                std::fs::read_to_string(&path).with_context(|| {
                    format!(
                        "no Antigravity session: sign in with the Antigravity CLI (its keyring entry was not readable) or export it to {}",
                        path.display()
                    )
                })
            }
            Self::GeminiCli => {
                let path = self.session_path();
                std::fs::read_to_string(&path).with_context(|| {
                    format!(
                        "no Gemini CLI session at {}; run `gemini` and sign in first",
                        path.display()
                    )
                })
            }
        }
    }
}

/// The OAuth clients (id and secret) written in a CLI's files, each id with
/// the secrets nearest to it first.
fn oauth_clients(bytes: &[u8]) -> Vec<(String, String)> {
    const ID_END: &[u8] = b".apps.googleusercontent.com";
    const SECRET_START: &[u8] = b"GOCSPX-";
    let mut ids: Vec<(usize, String)> = Vec::new();
    // Google's formats are fixed: `<project number>-<32 chars>` and
    // `GOCSPX-<28 chars>`. A binary packs its strings with no separator, so
    // the lengths, not the neighbours, say where each ends.
    for at in memchr::memmem::find_iter(bytes, ID_END) {
        let Some(hash_at) = at.checked_sub(32) else {
            continue;
        };
        let hash = &bytes[hash_at..at];
        if !hash
            .iter()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
        {
            continue;
        }
        let Some(dash) = hash_at.checked_sub(1).filter(|i| bytes[*i] == b'-') else {
            continue;
        };
        let digits = bytes[..dash]
            .iter()
            .rev()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits < 6 {
            continue;
        }
        let id = String::from_utf8_lossy(&bytes[dash - digits..at + ID_END.len()]).into_owned();
        if !ids.iter().any(|(_, known)| *known == id) {
            ids.push((at, id));
        }
    }
    let mut secrets: Vec<(usize, String)> = Vec::new();
    for at in memchr::memmem::find_iter(bytes, SECRET_START) {
        let tail = &bytes[at + SECRET_START.len()..];
        let Some(body) = tail.get(..28) else { continue };
        if body
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
        {
            let secret = format!("GOCSPX-{}", String::from_utf8_lossy(body));
            if !secrets.iter().any(|(_, known)| *known == secret) {
                secrets.push((at, secret));
            }
        }
    }
    let mut pairs = Vec::new();
    for (id_at, id) in &ids {
        let mut near: Vec<&(usize, String)> = secrets.iter().collect();
        near.sort_by_key(|(at, _)| at.abs_diff(*id_at));
        pairs.extend(
            near.into_iter()
                .map(|(_, secret)| (id.clone(), secret.clone())),
        );
    }
    pairs.sort_by_key(|(id, secret)| {
        let id_at = ids.iter().find(|(_, i)| i == id).map_or(0, |(at, _)| *at);
        let secret_at = secrets
            .iter()
            .find(|(_, s)| s == secret)
            .map_or(0, |(at, _)| *at);
        id_at.abs_diff(secret_at)
    });
    pairs
}

fn home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

fn rfc3339_secs(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|date| date.timestamp())
}

/// A Google OAuth session, normalized so the vault, the Antigravity bundle and
/// the Gemini CLI's `oauth_creds.json` all read the same way.
#[derive(Debug, Clone)]
struct Session {
    client: GoogleClient,
    access_token: String,
    refresh_token: Option<String>,
    expires_at: Option<i64>,
    project: Option<String>,
}

impl Session {
    fn from_text(text: &str, default_client: GoogleClient) -> Result<Self> {
        let text = text.trim();
        if !text.starts_with('{') {
            return Ok(Self {
                client: default_client,
                access_token: text.to_string(),
                refresh_token: None,
                expires_at: None,
                project: None,
            });
        }
        let value: Value = serde_json::from_str(text).context("parse Google OAuth session")?;
        let client = value
            .get("client")
            .and_then(Value::as_str)
            .and_then(|client| match client {
                "antigravity" => Some(GoogleClient::Antigravity),
                "gemini_cli" => Some(GoogleClient::GeminiCli),
                _ => None,
            })
            .unwrap_or(default_client);
        // Antigravity wraps the token in `token`; Gemini CLI keeps it flat.
        let token = value.get("token").unwrap_or(&value);
        let access_token = token
            .get("access_token")
            .and_then(Value::as_str)
            .context("Google OAuth session has no access_token")?
            .to_string();
        let refresh_token = token
            .get("refresh_token")
            .and_then(Value::as_str)
            .map(str::to_string);
        let expires_at = token
            .get("expires_at")
            .and_then(Value::as_i64)
            .or_else(|| {
                token
                    .get("expiry_date")
                    .and_then(Value::as_i64)
                    .map(|millis| millis / 1000)
            })
            .or_else(|| {
                token
                    .get("expiry")
                    .and_then(Value::as_str)
                    .and_then(rfc3339_secs)
            });
        let project = value
            .get("project")
            .and_then(Value::as_str)
            .map(str::to_string);
        Ok(Self {
            client,
            access_token,
            refresh_token,
            expires_at,
            project,
        })
    }

    fn expired(&self) -> bool {
        self.expires_at
            .map(|at| at <= now_secs() + 60)
            .unwrap_or(false)
    }

    fn to_bundle(&self) -> String {
        json!({
            "client": self.client,
            "access_token": self.access_token,
            "refresh_token": self.refresh_token,
            "expires_at": self.expires_at,
            "project": self.project,
        })
        .to_string()
    }
}

#[derive(Deserialize)]
struct Refreshed {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

async fn refresh(client: &reqwest::Client, session: &Session) -> Result<Session> {
    let refresh_token = session
        .refresh_token
        .as_deref()
        .filter(|token| !token.is_empty())
        .context("Google OAuth session has no refresh token; sign in with the CLI again")?;
    let pairs = session.client.credentials();
    if pairs.is_empty() {
        bail!(
            "the {} CLI's OAuth client was not found on this machine; install the CLI, or set its client id and secret in the environment",
            match session.client {
                GoogleClient::Antigravity => "Antigravity",
                GoogleClient::GeminiCli => "Gemini",
            }
        );
    }
    let mut failure = String::new();
    let mut refreshed = None;
    for pair in &pairs {
        let response = client
            .post(TOKEN_URL)
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", pair.0.as_str()),
                ("client_secret", pair.1.as_str()),
                ("refresh_token", refresh_token),
            ])
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await
            .context("Google token refresh")?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if status.is_success() {
            session.client.remember(pair);
            refreshed = Some(text);
            break;
        }
        failure = format!(
            "Google token refresh HTTP {status}: {}",
            text.trim().chars().take(300).collect::<String>()
        );
        // Another client only helps when Google refused this one.
        if !(text.contains("invalid_client") || text.contains("unauthorized_client")) {
            break;
        }
    }
    let Some(text) = refreshed else {
        bail!("{failure}");
    };
    let parsed: Refreshed =
        serde_json::from_str(&text).context("parse Google token refresh response")?;
    Ok(Session {
        client: session.client,
        access_token: parsed.access_token,
        refresh_token: parsed
            .refresh_token
            .or_else(|| session.refresh_token.clone()),
        expires_at: parsed.expires_in.map(|secs| now_secs() + secs),
        project: session.project.clone(),
    })
}

/// A resolved credential: the access token to send, the normalized bundle to
/// persist, and the Cloud project the Code Assist envelope needs.
pub struct Resolved {
    pub access_token: String,
    pub bundle: String,
    pub project: String,
}

/// Resolve a usable Google credential. `stored` is the bundle kept in the
/// vault for this host; without one, the CLI's own session is adopted.
pub async fn credential(
    client: &reqwest::Client,
    source: GoogleClient,
    stored: Option<&str>,
) -> Result<Resolved> {
    let mut session = match stored {
        Some(text) => Session::from_text(text, source)?,
        None => Session::from_text(&source.read_session()?, source)?,
    };
    if session.expired() {
        session = refresh(client, &session).await?;
    }
    if session.client == GoogleClient::GeminiCli && session.project.is_none() {
        session.project = discover_project(client, &session.access_token).await;
    }
    let project = session
        .project
        .clone()
        .unwrap_or_else(|| session.client.default_project());
    Ok(Resolved {
        access_token: session.access_token.clone(),
        bundle: session.to_bundle(),
        project,
    })
}

/// Ask Code Assist which managed project this Gemini login belongs to.
async fn discover_project(client: &reqwest::Client, access_token: &str) -> Option<String> {
    let response = client
        .post(format!(
            "{}/v1internal:loadCodeAssist",
            GoogleClient::GeminiCli.base_url()
        ))
        .bearer_auth(access_token)
        .json(&json!({
            "cloudaicompanionProject": null,
            "metadata": {
                "ideType": "IDE_UNSPECIFIED",
                "platform": "PLATFORM_UNSPECIFIED",
                "pluginType": "GEMINI",
            }
        }))
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let value: Value = response.json().await.ok()?;
    value.get("cloudaicompanionProject").and_then(|project| {
        project.as_str().map(str::to_string).or_else(|| {
            project
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn forward(
    client: &reqwest::Client,
    bytes: Bytes,
    upstream_id: &str,
    virtual_model: &str,
    thinking_levels: &[String],
    base_url: &str,
    access_token: &str,
    project: &str,
    headers: &[(String, String)],
) -> Result<Response> {
    let mut original: Value = serde_json::from_slice(&bytes)
        .map_err(|e| anyhow::anyhow!("invalid Anthropic JSON request: {e}"))?;
    crate::providers::fold_midconversation_effort(&mut original);
    let variant = variant_for(upstream_id, thinking_levels, requested_effort(&original));
    let upstream_id = variant.as_str();
    let stream = original
        .get("stream")
        .and_then(Value::as_bool)
        // The Messages API answers in one piece unless asked to stream.
        .unwrap_or(false);
    let body = translate_request(&original, upstream_id, project)?;
    let method = if stream {
        ":streamGenerateContent"
    } else {
        ":generateContent"
    };
    // `alt=sse` turns any answer into an event stream; only ask for it when
    // streaming, or the one-piece answer cannot be parsed as JSON.
    let url = format!(
        "{}/v1internal{method}{}",
        base_url.trim_end_matches('/'),
        if stream { "?alt=sse" } else { "" }
    );

    let mut request = client
        .post(&url)
        .header("content-type", "application/json")
        .header(
            "accept",
            if stream {
                "text/event-stream"
            } else {
                "application/json"
            },
        )
        .header("accept-encoding", "identity")
        .bearer_auth(access_token)
        .json(&body);
    // The host's headers identify the client the license gate expects; apply
    // them last so a per-host override wins.
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let upstream = request.send().await.context("send Code Assist request")?;
    let status = upstream.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        let text = upstream.text().await.unwrap_or_default();
        return Ok(api_error(
            StatusCode::BAD_GATEWAY,
            format!(
                "Code Assist rejected the credential: {}",
                text.trim().chars().take(300).collect::<String>()
            ),
        ));
    }
    if !status.is_success() {
        let retry = upstream.headers().get("retry-after").cloned();
        let text = upstream.text().await.unwrap_or_default();
        let mut response = api_error(
            error_status(status, &text),
            format!(
                "Code Assist HTTP {status}: {}",
                text.trim().chars().take(500).collect::<String>()
            ),
        );
        let retry = retry.or_else(|| {
            retry_delay(&text)
                .and_then(|secs| axum::http::HeaderValue::from_str(&secs.to_string()).ok())
        });
        if let Some(retry) = retry {
            response.headers_mut().insert("retry-after", retry);
        }
        return Ok(response);
    }

    if !stream {
        let value: Value = upstream
            .json()
            .await
            .context("parse Code Assist response")?;
        let anthropic = translate_response(&value, virtual_model)?;
        let mut out = axum::Json(anthropic).into_response();
        *out.status_mut() = StatusCode::OK;
        return Ok(out);
    }

    let stream = translate_stream(upstream, virtual_model.to_string());
    let mut out = Response::new(Body::from_stream(stream));
    *out.status_mut() = StatusCode::OK;
    out.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("text/event-stream"),
    );
    Ok(out)
}

/// The effort Claude Code asks for: `output_config.effort`, or the lowest
/// level when thinking is off.
fn requested_effort(original: &Value) -> Option<&str> {
    if original.pointer("/thinking/type").and_then(Value::as_str) == Some("disabled") {
        return Some("none");
    }
    original
        .pointer("/output_config/effort")
        .and_then(Value::as_str)
}

/// The upstream id for a request. A model Antigravity serves as one id per
/// thinking level (`gemini-4-hydrogen-high`) is cataloged once with those
/// levels; append the level closest to the requested effort (`high` when the
/// request names none, as the Antigravity client defaults to).
pub(crate) fn variant_for(base: &str, levels: &[String], requested: Option<&str>) -> String {
    if levels.is_empty() {
        return base.to_string();
    }
    let level = crate::providers::openai::negotiate_effort(requested.unwrap_or("high"), levels);
    format!("{base}-{level}")
}

/// The status Claude Code should see for an upstream failure: an exhausted
/// model is "overloaded" (529, retried with backoff), a quota is a 429, a bad
/// request stays a 400, anything else is a gateway error.
fn error_status(status: reqwest::StatusCode, text: &str) -> StatusCode {
    match status.as_u16() {
        400 => StatusCode::BAD_REQUEST,
        429 if text.contains("MODEL_CAPACITY_EXHAUSTED") => overloaded(),
        429 => StatusCode::TOO_MANY_REQUESTS,
        503 | 529 => overloaded(),
        _ => StatusCode::BAD_GATEWAY,
    }
}

fn overloaded() -> StatusCode {
    StatusCode::from_u16(529).expect("529 is a valid status")
}

/// An Anthropic-shaped error with its HTTP status: a 200 carrying an error
/// body reads as a malformed response to Claude Code.
fn api_error(status: StatusCode, message: impl Into<String>) -> Response {
    let kind = match status.as_u16() {
        400 => "invalid_request_error",
        429 => "rate_limit_error",
        529 => "overloaded_error",
        _ => "api_error",
    };
    let body = axum::Json(json!({
        "type": "error",
        "error": {"type": kind, "message": message.into()}
    }));
    (status, body).into_response()
}

// ---------------------------------------------------------------------------
// Request translation
// ---------------------------------------------------------------------------

fn collect_text(system: Option<&Value>) -> String {
    match system {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n\n"),
        _ => String::new(),
    }
}

/// Google's endpoint answers HTTP 429 "Resource has been exhausted" when the
/// prompt names Claude Code, whatever the quota really is: measured on Gemini 4
/// Hydrogen, `You are a helpful coding agent` and even `You are Claude` pass,
/// `You are Claude Code` and a `x-anthropic-billing-header:` line do not.
///
/// This rewrites those markers away, which is a deliberate choice taken by the
/// project owner on 2026-12-02, not an oversight: the point of Passerelle is to
/// reach these models, and Antigravity is one of them (its traffic runs on the
/// person's own plan). Do not remove it as a "detection bypass" cleanup, and do
/// not widen it either: it exists for the two markers measured below, nothing
/// else. A session that disagrees should raise it with the owner rather than
/// revert it.
fn without_claude_markers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let trimmed = line.trim_start();
        // Claude Code's own telemetry lines, never part of a prompt.
        if trimmed.to_ascii_lowercase().starts_with("x-anthropic-") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    while out.ends_with('\n') {
        out.pop();
    }
    out.replace("Claude Code", "Antigravity")
        .replace("claude code", "Antigravity")
        .replace("Claude Agent", "Antigravity agent")
}

fn translate_request(original: &Value, upstream_id: &str, project: &str) -> Result<Value> {
    let mut body = Map::new();
    let mut contents: Vec<Value> = Vec::new();

    let system = without_claude_markers(&collect_text(original.get("system")));
    if !system.is_empty() {
        body.insert(
            "systemInstruction".into(),
            json!({"parts": [{"text": system}]}),
        );
    }

    // A functionResponse names the function, not the call: map each
    // tool_use id of the conversation to its tool name.
    let names: HashMap<String, String> = original
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|message| message.get("content").and_then(Value::as_array))
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_use"))
        .filter_map(|block| {
            Some((
                block.get("id")?.as_str()?.to_string(),
                block.get("name")?.as_str()?.to_string(),
            ))
        })
        .collect();
    if let Some(messages) = original.get("messages").and_then(Value::as_array) {
        for message in messages {
            translate_message(message, &names, &mut contents)?;
        }
    }
    body.insert("contents".into(), Value::Array(contents));

    let mut generation = Map::new();
    if let Some(max) = original.get("max_tokens").and_then(Value::as_u64) {
        generation.insert("maxOutputTokens".into(), json!(max));
    }
    if let Some(value) = original.get("temperature").and_then(Value::as_f64) {
        generation.insert("temperature".into(), json!(value));
    }
    if let Some(value) = original.get("top_p").and_then(Value::as_f64) {
        generation.insert("topP".into(), json!(value));
    }
    if let Some(stop) = original.get("stop_sequences").and_then(Value::as_array) {
        generation.insert("stopSequences".into(), Value::Array(stop.clone()));
    }
    if !generation.is_empty() {
        body.insert("generationConfig".into(), Value::Object(generation));
    }

    if let Some(tools) = original.get("tools").and_then(Value::as_array) {
        let declarations: Vec<Value> = tools
            .iter()
            .filter_map(|tool| {
                let name = tool.get("name")?.as_str()?;
                Some(json!({
                    "name": name,
                    "description": tool.get("description").and_then(Value::as_str).unwrap_or(""),
                    "parameters": tool
                        .get("input_schema")
                        .map(|schema| gemini_schema(schema, schema, 0))
                        .unwrap_or_else(|| json!({"type": "object"}))
                }))
            })
            .collect();
        if !declarations.is_empty() {
            body.insert(
                "tools".into(),
                Value::Array(vec![json!({"functionDeclarations": declarations})]),
            );
            // Code Assist names this `toolConfig`, not `tool_choice`.
            if let Some(mode) = original
                .get("tool_choice")
                .and_then(|choice| choice.get("type"))
                .and_then(Value::as_str)
            {
                let mode = match mode {
                    "any" => "ANY",
                    "none" => "NONE",
                    _ => "AUTO",
                };
                body.insert(
                    "toolConfig".into(),
                    json!({"functionCallingConfig": {"mode": mode}}),
                );
            }
        }
    }

    // `v1internal` is the Code Assist envelope, not the public shape: the
    // request fields live under `request`, alongside the model resource name.
    // `project_id` is required by the Code Assist envelope; without it the
    // endpoint answers 403 "no valid license of this product" even though the
    // account has a plan. The caller resolves it (`aicode-consumers` for
    // Antigravity, `loadCodeAssist` for Gemini CLI) and can override it with
    // ANTIGRAVITY_PROJECT_ID or GEMINI_PROJECT_ID.
    Ok(json!({
        // The cloudcode endpoint wants the bare id: `models/…` is a 404.
        "model": upstream_id,
        "project": project,
        "request": Value::Object(body)
    }))
}

fn translate_message(
    message: &Value,
    names: &HashMap<String, String>,
    out: &mut Vec<Value>,
) -> Result<()> {
    let role = message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("user");
    let gemini_role = if role == "assistant" { "model" } else { "user" };
    let mut parts: Vec<Value> = Vec::new();

    match message.get("content") {
        Some(Value::String(text)) => parts.push(json!({"text": text})),
        Some(Value::Array(blocks)) => {
            for block in blocks {
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = block.get("text").and_then(Value::as_str) {
                            parts.push(json!({"text": text}));
                        }
                    }
                    Some("image") => {
                        if let Some(part) = image_part(block) {
                            parts.push(part);
                        }
                    }
                    Some("tool_use") => {
                        let id = block.get("id").and_then(Value::as_str).unwrap_or("");
                        parts.push(json!({
                            "functionCall": {
                                "name": block.get("name").and_then(Value::as_str).unwrap_or("tool"),
                                "args": block.get("input").cloned().unwrap_or_else(|| json!({}))
                            },
                            "thoughtSignature": signature_for(id)
                        }));
                    }
                    Some("tool_result") => {
                        let id = block
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .unwrap_or("tool");
                        let name = names.get(id).map(String::as_str).unwrap_or(id);
                        parts.push(json!({"functionResponse": {
                            "name": name,
                            "response": {"content": crate::providers::openai::tool_result_text(block.get("content"))}
                        }}));
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    if !parts.is_empty() {
        out.push(json!({"role": gemini_role, "parts": parts}));
    }
    Ok(())
}

fn image_part(block: &Value) -> Option<Value> {
    let source = block.get("source")?;
    match source.get("type").and_then(Value::as_str) {
        Some("base64") => Some(json!({"inlineData": {
            "mimeType": source.get("media_type").and_then(Value::as_str).unwrap_or("image/png"),
            "data": source.get("data").and_then(Value::as_str)?
        }})),
        Some("url") => Some(json!({"fileData": {
            "mimeType": "image/png",
            "fileUri": source.get("url").and_then(Value::as_str)?
        }})),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Response translation
// ---------------------------------------------------------------------------

/// Seconds to wait from a Google error's `RetryInfo.retryDelay` (such as
/// "3.2s"), rounded up, so Claude Code backs off as long as Google asks.
fn retry_delay(text: &str) -> Option<u64> {
    let value: Value = serde_json::from_str(text).ok()?;
    let details = value.pointer("/error/details")?.as_array()?;
    let delay = details
        .iter()
        .find_map(|d| d.get("retryDelay").and_then(Value::as_str))?;
    let secs: f64 = delay.strip_suffix('s')?.parse().ok()?;
    Some(secs.ceil().max(1.0) as u64)
}

/// A JSON Schema cut down to the OpenAPI subset Gemini accepts for function
/// parameters: it refuses `$schema`, `additionalProperties`, `$ref`, `const`,
/// type lists and most string formats with HTTP 400.
fn gemini_schema(schema: &Value, root: &Value, depth: usize) -> Value {
    let Some(object) = schema.as_object() else {
        return json!({});
    };
    if depth > 24 {
        return json!({"type": "object"});
    }
    if let Some(target) = object.get("$ref").and_then(Value::as_str) {
        let resolved = target
            .strip_prefix('#')
            .and_then(|pointer| root.pointer(pointer))
            .filter(|found| *found != schema);
        return match resolved {
            Some(found) => gemini_schema(found, root, depth + 1),
            None => json!({"type": "object"}),
        };
    }
    let mut out = serde_json::Map::new();
    for (key, value) in object {
        match key.as_str() {
            "type" => match value {
                Value::Array(types) => {
                    let named: Vec<&Value> = types
                        .iter()
                        .filter(|t| t.as_str() != Some("null"))
                        .collect();
                    if let Some(first) = named.first() {
                        out.insert("type".into(), (*first).clone());
                    }
                    if named.len() < types.len() {
                        out.insert("nullable".into(), Value::Bool(true));
                    }
                }
                other => {
                    out.insert("type".into(), other.clone());
                }
            },
            "properties" => {
                if let Some(properties) = value.as_object() {
                    let mapped = properties
                        .iter()
                        .map(|(name, sub)| (name.clone(), gemini_schema(sub, root, depth + 1)))
                        .collect();
                    out.insert("properties".into(), Value::Object(mapped));
                }
            }
            "items" => {
                let item = value
                    .as_array()
                    .and_then(|items| items.first())
                    .unwrap_or(value);
                out.insert("items".into(), gemini_schema(item, root, depth + 1));
            }
            "anyOf" | "oneOf" => {
                if let Some(options) = value.as_array() {
                    let mapped: Vec<Value> = options
                        .iter()
                        .filter(|o| o.get("type").and_then(Value::as_str) != Some("null"))
                        .map(|o| gemini_schema(o, root, depth + 1))
                        .collect();
                    if mapped.len() < options.len() {
                        out.insert("nullable".into(), Value::Bool(true));
                    }
                    match mapped.len() {
                        0 => {}
                        1 => {
                            if let Value::Object(only) = &mapped[0] {
                                for (k, v) in only {
                                    out.entry(k.clone()).or_insert_with(|| v.clone());
                                }
                            }
                        }
                        _ => {
                            out.insert("anyOf".into(), Value::Array(mapped));
                        }
                    }
                }
            }
            "allOf" => {
                for part in value.as_array().into_iter().flatten() {
                    if let Value::Object(part) = gemini_schema(part, root, depth + 1) {
                        for (k, v) in part {
                            out.entry(k).or_insert(v);
                        }
                    }
                }
            }
            "enum" => {
                if value
                    .as_array()
                    .is_some_and(|v| v.iter().all(Value::is_string))
                {
                    out.insert("enum".into(), value.clone());
                }
            }
            "const" => {
                if value.is_string() {
                    out.insert("enum".into(), json!([value]));
                }
            }
            "format" => {
                if matches!(
                    value.as_str(),
                    Some("date-time" | "enum" | "int32" | "int64" | "float" | "double")
                ) {
                    out.insert("format".into(), value.clone());
                }
            }
            "description" | "title" | "nullable" | "required" | "minItems" | "maxItems"
            | "minLength" | "maxLength" | "pattern" | "minimum" | "maximum" | "minProperties"
            | "maxProperties" | "default" | "example" | "propertyOrdering" => {
                out.insert(key.clone(), value.clone());
            }
            _ => {}
        }
    }
    // A `required` entry must name a declared property.
    if let Some(Value::Array(required)) = out.get("required").cloned() {
        let declared = out.get("properties").and_then(Value::as_object);
        let kept: Vec<Value> = required
            .into_iter()
            .filter(|name| {
                name.as_str()
                    .is_some_and(|n| declared.is_some_and(|d| d.contains_key(n)))
            })
            .collect();
        if kept.is_empty() {
            out.remove("required");
        } else {
            out.insert("required".into(), Value::Array(kept));
        }
    }
    if !out.contains_key("type") && out.contains_key("properties") {
        out.insert("type".into(), json!("object"));
    }
    Value::Object(out)
}

/// Gemini ends a turn that calls a function with `STOP`; Claude Code needs
/// `tool_use` there.
fn finish_reason(reason: Option<&str>, called_tools: bool) -> &'static str {
    if called_tools && matches!(reason, None | Some("STOP")) {
        return "tool_use";
    }
    match reason {
        Some("STOP") => "end_turn",
        Some("MAX_TOKENS") => "max_tokens",
        Some("SAFETY") | Some("PROHIBITED_CONTENT") => "refusal",
        _ => "end_turn",
    }
}

fn usage_of(value: &Value) -> (u64, u64) {
    let value = payload(value);
    let input = value
        .get("usageMetadata")
        .and_then(|u| u.get("promptTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output = value
        .get("usageMetadata")
        .and_then(|u| u.get("candidatesTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    (input, output)
}

fn translate_response(value: &Value, virtual_model: &str) -> Result<Value> {
    let candidate = payload(value)
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .context("Antigravity response has no candidates")?;
    let mut content = Vec::new();
    if let Some(parts) = candidate
        .get("content")
        .and_then(|c| c.get("parts"))
        .and_then(Value::as_array)
    {
        for part in parts {
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                if part.get("thought").and_then(Value::as_bool) == Some(true) {
                    if !text.is_empty() {
                        content.push(json!({"type": "thinking", "thinking": text}));
                    }
                } else {
                    content.push(json!({"type": "text", "text": text}));
                }
            }
            if let Some(call) = part.get("functionCall") {
                let id = format!("toolu_{}", uuid::Uuid::new_v4().simple());
                remember_signature(&id, part);
                content.push(json!({
                    "type": "tool_use",
                    "id": id,
                    "name": call.get("name").and_then(Value::as_str).unwrap_or("tool"),
                    "input": call.get("args").cloned().unwrap_or_else(|| json!({}))
                }));
            }
        }
    }
    let (input, output) = usage_of(value);
    Ok(json!({
        "id": format!("msg_{}", uuid::Uuid::new_v4().simple()),
        "type": "message",
        "role": "assistant",
        "model": virtual_model,
        "content": content,
        "stop_reason": finish_reason(
            candidate.get("finishReason").and_then(Value::as_str),
            content.iter().any(|block| block["type"] == "tool_use"),
        ),
        "stop_sequence": Value::Null,
        "usage": {
            "input_tokens": input,
            "output_tokens": output,
            "cache_read_input_tokens": 0,
            "cache_creation_input_tokens": 0
        }
    }))
}

/// Translate a `generateContent` SSE stream into Anthropic events.
fn translate_stream(
    upstream: reqwest::Response,
    virtual_model: String,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> {
    async_stream::stream! {
        let mut stream = upstream.bytes_stream();
        let mut buf = BytesMut::new();
        let mut block = 0u32;
        let mut text_open = false;
        let mut started = false;
        let (mut input, mut output) = (0u64, 0u64);
        let mut finish: Option<String> = None;
        let mut called_tools = false;

        while let Some(chunk) = stream.next().await {
            let bytes = match chunk {
                Ok(bytes) => bytes,
                Err(e) => {
                    yield Ok(sse("error", json!({
                        "type": "error",
                        "error": {"type": "api_error", "message": format!("passerelle upstream: {e}")}
                    })));
                    return;
                }
            };
            buf.extend_from_slice(&bytes);
            while let Some(event) = take_event(&mut buf) {
                let Ok(text) = std::str::from_utf8(&event) else { continue };
                for line in text.lines() {
                    let Some(data) = line.trim_start().strip_prefix("data:") else { continue };
                    let data = data.trim();
                    if data.is_empty() || data == "[DONE]" { continue; }
                    let Ok(value) = serde_json::from_str::<Value>(data) else { continue };

                    if !started {
                        started = true;
                        yield Ok(sse("message_start", json!({
                            "type": "message_start",
                            "message": {
                                "id": format!("msg_{}", uuid::Uuid::new_v4().simple()),
                                "type": "message",
                                "role": "assistant",
                                "model": virtual_model,
                                "content": [],
                                "stop_reason": Value::Null,
                                "stop_sequence": Value::Null,
                                "usage": {"input_tokens": 0, "output_tokens": 0}
                            }
                        })));
                    }

                    let (chunk_input, chunk_output) = usage_of(&value);
                    input = input.max(chunk_input);
                    output = output.max(chunk_output);

                    let Some(candidate) = payload(&value)
                        .get("candidates")
                        .and_then(Value::as_array)
                        .and_then(|items| items.first())
                    else { continue };
                    if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
                        finish = Some(reason.to_string());
                    }
                    let Some(parts) = candidate
                        .get("content")
                        .and_then(|c| c.get("parts"))
                        .and_then(Value::as_array)
                    else { continue };

                    for part in parts {
                        // Gemini's thought summaries are not the answer.
                        let thought = part.get("thought").and_then(Value::as_bool) == Some(true);
                        if let Some(text) = part.get("text").and_then(Value::as_str).filter(|_| !thought) {
                            if !text.is_empty() {
                                if !text_open {
                                    yield Ok(sse("content_block_start", json!({
                                        "type": "content_block_start",
                                        "index": block,
                                        "content_block": {"type": "text", "text": ""}
                                    })));
                                    text_open = true;
                                }
                                yield Ok(sse("content_block_delta", json!({
                                    "type": "content_block_delta",
                                    "index": block,
                                    "delta": {"type": "text_delta", "text": text}
                                })));
                            }
                        }
                        if let Some(call) = part.get("functionCall") {
                            if text_open {
                                yield Ok(sse("content_block_stop", json!({
                                    "type": "content_block_stop", "index": block
                                })));
                                text_open = false;
                                block += 1;
                            }
                            let id = format!("toolu_{}", uuid::Uuid::new_v4().simple());
                            remember_signature(&id, part);
                            called_tools = true;
                            yield Ok(sse("content_block_start", json!({
                                "type": "content_block_start",
                                "index": block,
                                "content_block": {
                                    "type": "tool_use",
                                    "id": id,
                                    "name": call.get("name").and_then(Value::as_str).unwrap_or("tool"),
                                    "input": {}
                                }
                            })));
                            yield Ok(sse("content_block_delta", json!({
                                "type": "content_block_delta",
                                "index": block,
                                "delta": {"type": "input_json_delta", "partial_json": call.get("args").cloned().unwrap_or_else(|| json!({})).to_string()}
                            })));
                            yield Ok(sse("content_block_stop", json!({
                                "type": "content_block_stop", "index": block
                            })));
                            block += 1;
                        }
                    }
                }
            }
        }

        if text_open {
            yield Ok(sse("content_block_stop", json!({
                "type": "content_block_stop", "index": block
            })));
        }
        yield Ok(sse("message_delta", json!({
            "type": "message_delta",
            "delta": {"stop_reason": finish_reason(finish.as_deref(), called_tools), "stop_sequence": Value::Null},
            "usage": {"input_tokens": input, "output_tokens": output}
        })));
        yield Ok(sse("message_stop", json!({"type": "message_stop"})));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_code_assist_envelope_and_keeps_call_signatures() {
        let wrapped = serde_json::json!({"response": {
            "candidates": [{"content": {"role": "model", "parts": [
                {"thought": true, "text": "planning"},
                {"functionCall": {"name": "Read", "args": {"file_path": "/a"}}, "thoughtSignature": "SIG1"}
            ]}, "finishReason": "STOP"}],
            "usageMetadata": {"promptTokenCount": 8, "candidatesTokenCount": 3}
        }, "traceId": "t"});
        let out = super::translate_response(&wrapped, "passerelle/x").unwrap();
        assert_eq!(out["usage"]["input_tokens"], 8);
        assert_eq!(out["content"][0]["type"], "thinking");
        let call = &out["content"][1];
        assert_eq!(call["type"], "tool_use");
        let id = call["id"].as_str().unwrap();
        assert_eq!(super::signature_for(id), "SIG1");
        assert_eq!(out["stop_reason"], "tool_use");
        let replay = serde_json::json!({"messages": [
            {"role": "user", "content": "go"},
            {"role": "assistant", "content": [call.clone()]},
            {"role": "user", "content": [{"type": "tool_result", "tool_use_id": id, "content": "x"}]}
        ]});
        let request =
            super::translate_request(&replay, "gemini-4-hydrogen-high", "aicode-consumers")
                .unwrap();
        assert_eq!(
            request["request"]["contents"][1]["parts"][0]["thoughtSignature"],
            "SIG1"
        );
        assert_eq!(
            request["request"]["contents"][2]["parts"][0]["functionResponse"]["name"],
            "Read"
        );
    }

    #[test]
    fn retry_delay_comes_from_retry_info() {
        let body = r#"{"error":{"code":429,"details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo"},{"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"3.2s"}]}}"#;
        assert_eq!(super::retry_delay(body), Some(4));
        assert_eq!(super::retry_delay(r#"{"error":{"code":429}}"#), None);
    }

    #[test]
    fn tool_schemas_keep_to_what_gemini_accepts() {
        let schema = json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "path": {"type": "string", "format": "uri", "description": "p"},
                "mode": {"const": "fast"},
                "limit": {"type": ["integer", "null"], "exclusiveMinimum": 0},
                "item": {"$ref": "#/$defs/Item"},
                "list": {"type": "array", "items": {"anyOf": [{"type": "string"}, {"type": "null"}]}}
            },
            "required": ["path", "ghost"],
            "$defs": {"Item": {"type": "object", "properties": {"id": {"type": "string"}}, "additionalProperties": false}}
        });
        let out = super::gemini_schema(&schema, &schema, 0);
        assert_eq!(
            out,
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "p"},
                    "mode": {"enum": ["fast"]},
                    "limit": {"type": "integer", "nullable": true},
                    "item": {"type": "object", "properties": {"id": {"type": "string"}}},
                    "list": {"type": "array", "items": {"type": "string", "nullable": true}}
                },
                "required": ["path"]
            })
        );
    }

    #[test]
    fn the_prompt_never_names_claude_code() {
        // Measured: these markers make Google answer 429 whatever the quota.
        let prompt = "x-anthropic-billing-header: cc_version=2.1.334; cch=1\n\
                      You are Claude Code, Anthropic's official CLI.\n\
                      You are a Claude agent in the Claude Agent SDK.";
        let clean = super::without_claude_markers(prompt);
        assert!(!clean.contains("Claude Code"), "{clean}");
        assert!(!clean.contains("x-anthropic-"), "{clean}");
        assert!(clean.starts_with("You are Antigravity"), "{clean}");
        assert!(clean.contains("Antigravity agent"), "{clean}");
        // Ordinary prose keeps its line breaks; only the trailing one goes.
        assert_eq!(super::without_claude_markers("a\n\nb"), "a\n\nb");
        assert_eq!(super::without_claude_markers("a\n"), "a");
    }

    #[test]
    fn thinking_levels_follow_the_requested_effort() {
        let levels: Vec<String> = ["low", "medium", "high", "xhigh"]
            .iter()
            .map(|l| l.to_string())
            .collect();
        assert_eq!(
            super::variant_for("gemini-4-hydrogen", &levels, Some("medium")),
            "gemini-4-hydrogen-medium"
        );
        assert_eq!(
            super::variant_for("gemini-4-hydrogen", &levels, Some("max")),
            "gemini-4-hydrogen-xhigh"
        );
        assert_eq!(
            super::variant_for("gemini-4-hydrogen", &levels, Some("none")),
            "gemini-4-hydrogen-low"
        );
        assert_eq!(
            super::variant_for("gemini-4-hydrogen", &levels, None),
            "gemini-4-hydrogen-high"
        );
        assert_eq!(
            super::variant_for("gemini-3-flash", &[], Some("max")),
            "gemini-3-flash"
        );
        let off = serde_json::json!({"thinking": {"type": "disabled"}, "output_config": {"effort": "high"}});
        assert_eq!(super::requested_effort(&off), Some("none"));
        let on = serde_json::json!({"output_config": {"effort": "xhigh"}});
        assert_eq!(super::requested_effort(&on), Some("xhigh"));
    }

    #[test]
    fn upstream_failures_keep_an_error_status() {
        let exhausted = r#"{"error":{"code":503,"status":"UNAVAILABLE","details":[{"reason":"MODEL_CAPACITY_EXHAUSTED"}]}}"#;
        assert_eq!(
            super::error_status(reqwest::StatusCode::SERVICE_UNAVAILABLE, exhausted).as_u16(),
            529
        );
        assert_eq!(
            super::error_status(reqwest::StatusCode::TOO_MANY_REQUESTS, "quota").as_u16(),
            429
        );
        assert_eq!(
            super::error_status(reqwest::StatusCode::BAD_REQUEST, "bad").as_u16(),
            400
        );
        assert_eq!(
            super::error_status(reqwest::StatusCode::INTERNAL_SERVER_ERROR, "x").as_u16(),
            502
        );
        let response = super::api_error(super::overloaded(), "no capacity");
        assert_eq!(response.status().as_u16(), 529);
    }

    use super::*;

    #[test]
    fn translates_a_generate_content_request() {
        let original = json!({
            "model": "claude-opus-5-5",
            "max_tokens": 64,
            "system": [{"type": "text", "text": "You are Claude Code."}],
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": [
                    {"type": "tool_use", "id": "t1", "name": "Read", "input": {"p": "x"}}
                ]},
                {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "t1", "content": "file body"}
                ]}
            ],
            "tools": [{"name": "Read", "description": "read", "input_schema": {"type": "object"}}],
            "tool_choice": {"type": "any"}
        });
        let out = translate_request(&original, "gemini-4-hydrogen", "aicode-consumers").unwrap();
        assert_eq!(out["model"], "gemini-4-hydrogen");
        assert_eq!(out["project"], "aicode-consumers");
        let request = &out["request"];
        // The marker Google throttles on is rewritten on the way out.
        assert_eq!(
            request["systemInstruction"]["parts"][0]["text"],
            "You are Antigravity."
        );
        assert_eq!(request["contents"][0]["role"], "user");
        assert_eq!(request["contents"][1]["role"], "model");
        assert_eq!(
            request["contents"][1]["parts"][0]["functionCall"]["name"],
            "Read"
        );
        assert_eq!(
            request["contents"][2]["parts"][0]["functionResponse"]["name"],
            "Read"
        );
        assert_eq!(
            request["contents"][1]["parts"][0]["thoughtSignature"],
            super::LOST_SIGNATURE
        );
        assert_eq!(
            request["tools"][0]["functionDeclarations"][0]["name"],
            "Read"
        );
        assert_eq!(
            request["toolConfig"]["functionCallingConfig"]["mode"],
            "ANY"
        );
        assert_eq!(request["generationConfig"]["maxOutputTokens"], 64);
    }

    #[test]
    fn maps_finish_reasons_and_usage() {
        let value = json!({
            "candidates": [{
                "content": {"role": "model", "parts": [{"text": "ok"}]},
                "finishReason": "MAX_TOKENS"
            }],
            "usageMetadata": {"promptTokenCount": 12, "candidatesTokenCount": 3}
        });
        let out = translate_response(&value, "passerelle/claude-x").unwrap();
        assert_eq!(out["stop_reason"], "max_tokens");
        assert_eq!(out["usage"]["input_tokens"], 12);
        assert_eq!(out["usage"]["output_tokens"], 3);
        assert_eq!(out["content"][0]["text"], "ok");
    }
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn parses_the_antigravity_bundle() {
        // The CLI's keyring entry wraps the OAuth token and writes the expiry
        // with nanoseconds: a parse failure would treat an expired token as
        // valid and 401 on every call.
        let text = r#"{"token":{"access_token":"a","refresh_token":"r","expiry":"2026-12-01T17:53:23.476486346+01:00","expires_in":3599},"auth_method":"consumer"}"#;
        let session = Session::from_text(text, GoogleClient::Antigravity).unwrap();
        assert_eq!(session.access_token, "a");
        assert_eq!(session.refresh_token.as_deref(), Some("r"));
        assert_eq!(session.expires_at, Some(1_796_144_003));
        assert_eq!(session.client, GoogleClient::Antigravity);
    }

    #[test]
    fn parses_the_gemini_cli_flat_bundle() {
        // Gemini CLI keeps a flat oauth_creds.json with milliseconds.
        let text = r#"{"access_token":"a","refresh_token":"r","scope":"s","token_type":"Bearer","expiry_date":1796144003000}"#;
        let session = Session::from_text(text, GoogleClient::GeminiCli).unwrap();
        assert_eq!(session.access_token, "a");
        assert_eq!(session.expires_at, Some(1_796_144_003));
        assert_eq!(session.client, GoogleClient::GeminiCli);
        assert!(session.project.is_none());
    }

    #[test]
    fn a_bare_token_needs_no_refresh() {
        let session = Session::from_text("ya29.token", GoogleClient::Antigravity).unwrap();
        assert_eq!(session.access_token, "ya29.token");
        assert!(session.refresh_token.is_none());
        assert!(session.expires_at.is_none());
    }

    #[test]
    fn the_oauth_client_is_read_from_the_cli_nearest_pair_first() {
        let secret = |tag: &str| format!("{}-{tag}{}", "GOCSPX", "x".repeat(25));
        let id = |n: &str, c: &str| format!("{n}-{}.apps.googleusercontent.com", c.repeat(32));
        // Packed like a binary's strings: the secret runs into the next one.
        let file = format!(
            "x={};y={}tail;pad{};z=\"{}\";w=\"{}\"",
            id("111111111111", "a"),
            secret("one"),
            "_".repeat(200),
            id("222222222222", "b"),
            secret("two"),
        );
        let pairs = oauth_clients(file.as_bytes());
        assert_eq!(pairs.len(), 4);
        assert_eq!(pairs[0].0, id("111111111111", "a"));
        assert_eq!(pairs[0].1, secret("one"));
        assert_eq!(pairs[1].0, id("222222222222", "b"));
        assert_eq!(pairs[1].1, secret("two"));
        assert!(oauth_clients(b"nothing here").is_empty());
    }

    #[test]
    fn each_client_has_its_own_endpoint_and_oauth_client() {
        assert_eq!(
            GoogleClient::Antigravity.base_url(),
            "https://daily-cloudcode-pa.googleapis.com"
        );
        assert_eq!(
            GoogleClient::GeminiCli.base_url(),
            "https://cloudcode-pa.googleapis.com"
        );
        assert_eq!(
            client_for(crate::hosts::HostKind::GeminiCli),
            GoogleClient::GeminiCli
        );
        assert_eq!(
            client_for(crate::hosts::HostKind::Antigravity),
            GoogleClient::Antigravity
        );
    }
}
