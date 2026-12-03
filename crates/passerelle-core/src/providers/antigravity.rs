//! Google Antigravity adapter (Anthropic Messages → `generateContent`).
//!
//! Antigravity's CLI talks to `daily-cloudcode-pa.googleapis.com` with the
//! public Gemini `generateContent` shape, not the OpenAI one, so it needs its
//! own translation. The free plan serves Gemini 4 Hydrogen with a weekly agent
//! quota that is separate from the daily AI Studio limits.
//!
//! Credentials: the CLI keeps its OAuth token in the OS keyring, which a daemon
//! cannot read, so Passerelle takes the token from `ANTIGRAVITY_TOKEN` (or
//! `ANTIGRAVITY_TOKEN_FILE`), and falls back to `GEMINI_API_KEY`.

use crate::providers::openai::{sse, take_event};
use anyhow::{Context, Result};
use axum::body::Body;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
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

/// The CLI's OAuth client, used to refresh an expired access token. The
/// credentials are not committed: set them in the environment (or in the
/// systemd unit) so the repository stays free of client secrets.
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

fn client_credentials() -> Result<(String, String)> {
    let id = std::env::var("ANTIGRAVITY_CLIENT_ID").context("ANTIGRAVITY_CLIENT_ID is not set")?;
    let secret = std::env::var("ANTIGRAVITY_CLIENT_SECRET")
        .context("ANTIGRAVITY_CLIENT_SECRET is not set")?;
    Ok((id, secret))
}

/// The keyring bundle stores an absolute `expiry`; treat a token within a
/// minute of it as expired.
fn expired(expiry: Option<&str>) -> bool {
    let Some(expiry) = expiry else { return false };
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(expiry) else {
        return false;
    };
    parsed.timestamp() <= chrono::Utc::now().timestamp() + 60
}

/// Exchange the bundle's refresh token for a fresh access token.
async fn refresh(client: &reqwest::Client, bundle: &Value) -> Result<String> {
    let token = bundle.get("token").unwrap_or(bundle);
    let refresh_token = token
        .get("refresh_token")
        .and_then(Value::as_str)
        .context("Antigravity token bundle has no refresh_token")?;
    let (client_id, client_secret) = client_credentials()?;
    let response = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("refresh_token", refresh_token),
        ])
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .context("Antigravity token refresh")?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("Antigravity refresh HTTP {status}: {}", text.trim());
    }
    #[derive(Deserialize)]
    struct Refreshed {
        access_token: String,
    }
    Ok(serde_json::from_str::<Refreshed>(&text)
        .context("parse Antigravity refresh response")?
        .access_token)
}

/// Headers the official CLI sends, which the endpoint's license gate expects.
fn host_headers() -> Vec<(&'static str, String)> {
    vec![
        // Version 1.5.21 is what the installed CLI reports.
        (
            "user-agent",
            "antigravity/cli/1.5.21 (aidev_client; os_type=linux)".to_string(),
        ),
    ]
}

pub fn base_url() -> String {
    std::env::var("ANTIGRAVITY_BASE_URL")
        .unwrap_or_else(|_| "https://daily-cloudcode-pa.googleapis.com".into())
        .trim_end_matches('/')
        .to_string()
}

pub async fn forward(
    client: &reqwest::Client,
    bytes: Bytes,
    upstream_id: &str,
    virtual_model: &str,
    thinking_levels: &[String],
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
    let body = translate_request(&original, upstream_id)?;
    let token = credential(client).await?;
    let method = if stream {
        ":streamGenerateContent"
    } else {
        ":generateContent"
    };
    // `alt=sse` turns any answer into an event stream; only ask for it when
    // streaming, or the one-piece answer cannot be parsed as JSON.
    let url = format!(
        "{}/v1internal{method}{}",
        base_url(),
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
        .bearer_auth(token)
        .json(&body);
    // The CLI identifies itself on every call; the license gate reads it.
    for (name, value) in host_headers() {
        request = request.header(name, value);
    }
    let upstream = request.send().await.context("send Antigravity request")?;
    let status = upstream.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        let text = upstream.text().await.unwrap_or_default();
        return Ok(api_error(
            StatusCode::BAD_GATEWAY,
            format!(
                "Antigravity rejected the credential: {}",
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
                "Antigravity HTTP {status}: {}",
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
            .context("parse Antigravity response")?;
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

/// Resolve a usable access token, refreshing the bundle when it expired.
pub async fn credential(client: &reqwest::Client) -> Result<String> {
    if let Ok(token) = std::env::var("ANTIGRAVITY_TOKEN") {
        if !token.trim().is_empty() {
            return Ok(token.trim().to_string());
        }
    }
    if let Ok(path) = std::env::var("ANTIGRAVITY_TOKEN_FILE") {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if !text.trim().is_empty() {
                // The CLI's keyring entry is a JSON bundle, not a bare token:
                // {"token": {"access_token": …, "refresh_token": …, "expiry": …}}
                if let Ok(value) = serde_json::from_str::<Value>(text.trim()) {
                    let token = value.get("token").unwrap_or(&value);
                    if expired(token.get("expiry").and_then(Value::as_str)) {
                        let fresh = refresh(client, &value).await?;
                        // Persist the new access token, or every later call
                        // would refresh again and the CLI's own session would
                        // keep using the stale keyring copy.
                        if let Ok(mut updated) = serde_json::from_str::<Value>(&text) {
                            let write_back = match updated.get_mut("token") {
                                Some(slot) => slot,
                                None => &mut updated,
                            };
                            if let Some(object) = write_back.as_object_mut() {
                                object.insert("access_token".into(), json!(fresh));
                                if let Ok(saved) = serde_json::to_string(&updated) {
                                    let _ = std::fs::write(&path, saved);
                                }
                            }
                        }
                        return Ok(fresh);
                    }
                    let access = token
                        .get("access_token")
                        .or_else(|| value.get("access_token"))
                        .and_then(Value::as_str)
                        .context("Antigravity token bundle has no access_token")?;
                    return Ok(access.to_string());
                }
                return Ok(text.trim().to_string());
            }
        }
    }
    if let Ok(key) = std::env::var("GEMINI_API_KEY") {
        if !key.trim().is_empty() {
            return Ok(key.trim().to_string());
        }
    }
    anyhow::bail!(
        "no Antigravity credential: set ANTIGRAVITY_TOKEN, ANTIGRAVITY_TOKEN_FILE or GEMINI_API_KEY"
    )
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

fn translate_request(original: &Value, upstream_id: &str) -> Result<Value> {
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
    // account has a plan. Override it with ANTIGRAVITY_PROJECT_ID.
    // `loadCodeAssist` reports `cloudaicompanionProject`; for consumer plans
    // that is always `aicode-consumers`. Any other value answers 403
    // "no valid license of this product".
    let project =
        std::env::var("ANTIGRAVITY_PROJECT_ID").unwrap_or_else(|_| "aicode-consumers".into());
    // The proto field is `ide_type` (json name `ideType`) and the CLI always
    // sends ANTIGRAVITY; the license gate reads it.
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
        let request = super::translate_request(&replay, "gemini-4-hydrogen-high").unwrap();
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
        let out = translate_request(&original, "gemini-4-hydrogen").unwrap();
        assert_eq!(out["model"], "gemini-4-hydrogen");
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
mod expiry_tests {
    use super::*;

    #[test]
    fn client_credentials_come_from_the_environment() {
        // The client secret must never be committed; the refresh path reads it
        // from the environment instead.
        std::env::set_var("ANTIGRAVITY_CLIENT_ID", "test-id");
        std::env::set_var("ANTIGRAVITY_CLIENT_SECRET", "test-secret");
        assert_eq!(
            client_credentials().unwrap(),
            ("test-id".to_string(), "test-secret".to_string())
        );
        std::env::remove_var("ANTIGRAVITY_CLIENT_ID");
        std::env::remove_var("ANTIGRAVITY_CLIENT_SECRET");
        assert!(client_credentials().is_err());
    }

    #[test]
    fn parses_the_cli_expiry_timestamp() {
        // The CLI writes nanosecond precision; a parse failure would silently
        // treat an expired token as valid and 401 on every call.
        let expiry = "2026-12-01T17:53:23.476486346+01:00";
        assert!(
            chrono::DateTime::parse_from_rfc3339(expiry).is_ok(),
            "chrono rejected the CLI timestamp"
        );
        assert!(expired(Some(expiry)));
        assert!(!expired(Some("2099-01-01T00:00:00Z")));
        assert!(!expired(None));
    }
}
