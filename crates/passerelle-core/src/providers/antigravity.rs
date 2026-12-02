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
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Map, Value};

/// The CLI's OAuth client, used to refresh an expired access token. The
/// credentials are not committed: set them in the environment (or in the
/// systemd unit) so the repository stays free of client secrets.
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

fn client_credentials() -> Result<(String, String)> {
    let id = std::env::var("ANTIGRAVITY_CLIENT_ID")
        .context("ANTIGRAVITY_CLIENT_ID is not set")?;
    let secret = std::env::var("ANTIGRAVITY_CLIENT_SECRET")
        .context("ANTIGRAVITY_CLIENT_SECRET is not set")?;
    Ok((id, secret))
}

/// The keyring bundle stores an absolute `expiry`; treat a token within a
/// minute of it as expired.
fn expired(expiry: Option<&str>) -> bool {
    let Some(expiry) = expiry else { return false };
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(expiry) else { return false };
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
    headers: &HeaderMap,
    bytes: Bytes,
    upstream_id: &str,
    virtual_model: &str,
) -> Result<Response> {
    let original: Value = serde_json::from_slice(&bytes)
        .map_err(|e| anyhow::anyhow!("invalid Anthropic JSON request: {e}"))?;
    let stream = original
        .get("stream")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let body = translate_request(&original, upstream_id)?;
    let token = credential(client).await?;
    let method = if stream { ":streamGenerateContent" } else { ":generateContent" };
    let url = format!("{}/v1internal{method}?alt=sse", base_url());

    let mut request = client
        .post(&url)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream")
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
            format!("Antigravity rejected the credential: {}", text.trim().chars().take(300).collect::<String>()),
        ));
    }
    if !status.is_success() {
        let retry = upstream.headers().get("retry-after").cloned();
        let text = upstream.text().await.unwrap_or_default();
        let mut response = api_error(
            error_status(status, &text),
            format!("Antigravity HTTP {status}: {}", text.trim().chars().take(500).collect::<String>()),
        );
        if let Some(retry) = retry {
            response.headers_mut().insert("retry-after", retry);
        }
        return Ok(response);
    }

    if !stream {
        let value: Value = upstream.json().await.context("parse Antigravity response")?;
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

fn translate_request(original: &Value, upstream_id: &str) -> Result<Value> {
    let mut body = Map::new();
    let mut contents: Vec<Value> = Vec::new();

    let system = collect_text(original.get("system"));
    if !system.is_empty() {
        body.insert("systemInstruction".into(), json!({"parts": [{"text": system}]}));
    }

    if let Some(messages) = original.get("messages").and_then(Value::as_array) {
        for message in messages {
            translate_message(message, &mut contents)?;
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
                    "parameters": tool.get("input_schema").cloned().unwrap_or_else(|| json!({"type": "object"}))
                }))
            })
            .collect();
        if !declarations.is_empty() {
            body.insert("tools".into(), Value::Array(vec![json!({"functionDeclarations": declarations})]));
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
                body.insert("toolConfig".into(), json!({"functionCallingConfig": {"mode": mode}}));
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
    let project = std::env::var("ANTIGRAVITY_PROJECT_ID")
        .unwrap_or_else(|_| "aicode-consumers".into());
    // The proto field is `ide_type` (json name `ideType`) and the CLI always
    // sends ANTIGRAVITY; the license gate reads it.
    Ok(json!({
        // The cloudcode endpoint wants the bare id: `models/…` is a 404.
        "model": upstream_id,
        "project": project,
        "request": Value::Object(body)
    }))
}

fn translate_message(message: &Value, out: &mut Vec<Value>) -> Result<()> {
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
                        parts.push(json!({"functionCall": {
                            "name": block.get("name").and_then(Value::as_str).unwrap_or("tool"),
                            "args": block.get("input").cloned().unwrap_or_else(|| json!({}))
                        }}));
                    }
                    Some("tool_result") => {
                        let name = block
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .unwrap_or("tool");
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

fn finish_reason(reason: Option<&str>) -> &'static str {
    match reason {
        Some("STOP") => "end_turn",
        Some("MAX_TOKENS") => "max_tokens",
        Some("SAFETY") | Some("PROHIBITED_CONTENT") => "refusal",
        _ => "end_turn",
    }
}

fn usage_of(value: &Value) -> (u64, u64) {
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
    let candidate = value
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
                    content.push(json!({"type": "thinking", "thinking": text}));
                } else {
                    content.push(json!({"type": "text", "text": text}));
                }
            }
            if let Some(call) = part.get("functionCall") {
                content.push(json!({
                    "type": "tool_use",
                    "id": format!("toolu_{}", uuid::Uuid::new_v4().simple()),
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
        "stop_reason": finish_reason(candidate.get("finishReason").and_then(Value::as_str)),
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

                    let Some(candidate) = value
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
                        if let Some(text) = part.get("text").and_then(Value::as_str) {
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
                            yield Ok(sse("content_block_start", json!({
                                "type": "content_block_start",
                                "index": block,
                                "content_block": {
                                    "type": "tool_use",
                                    "id": format!("toolu_{}", uuid::Uuid::new_v4().simple()),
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
            "delta": {"stop_reason": finish_reason(finish.as_deref()), "stop_sequence": Value::Null},
            "usage": {"input_tokens": input, "output_tokens": output}
        })));
        yield Ok(sse("message_stop", json!({"type": "message_stop"})));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn upstream_failures_keep_an_error_status() {
        let exhausted = r#"{"error":{"code":503,"status":"UNAVAILABLE","details":[{"reason":"MODEL_CAPACITY_EXHAUSTED"}]}}"#;
        assert_eq!(super::error_status(reqwest::StatusCode::SERVICE_UNAVAILABLE, exhausted).as_u16(), 529);
        assert_eq!(super::error_status(reqwest::StatusCode::TOO_MANY_REQUESTS, "quota").as_u16(), 429);
        assert_eq!(super::error_status(reqwest::StatusCode::BAD_REQUEST, "bad").as_u16(), 400);
        assert_eq!(super::error_status(reqwest::StatusCode::INTERNAL_SERVER_ERROR, "x").as_u16(), 502);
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
        assert_eq!(request["systemInstruction"]["parts"][0]["text"], "You are Claude Code.");
        assert_eq!(request["contents"][0]["role"], "user");
        assert_eq!(request["contents"][1]["role"], "model");
        assert_eq!(request["contents"][1]["parts"][0]["functionCall"]["name"], "Read");
        assert_eq!(request["contents"][2]["parts"][0]["functionResponse"]["name"], "t1");
        assert_eq!(request["tools"][0]["functionDeclarations"][0]["name"], "Read");
        assert_eq!(request["toolConfig"]["functionCallingConfig"]["mode"], "ANY");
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
