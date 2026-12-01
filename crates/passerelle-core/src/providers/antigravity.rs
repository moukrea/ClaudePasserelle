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
use serde_json::{json, Map, Value};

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
    let token = credential()?;
    let method = if stream { ":streamGenerateContent" } else { ":generateContent" };
    let url = format!("{}/v1internal{method}?alt=sse", base_url());

    let upstream = client
        .post(&url)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream")
        .header("accept-encoding", "identity")
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .context("send Antigravity request")?;
    let status = upstream.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        let text = upstream.text().await.unwrap_or_default();
        return Ok(api_error(
            StatusCode::BAD_GATEWAY,
            format!("Antigravity rejected the credential: {}", text.trim().chars().take(300).collect::<String>()),
        ));
    }
    if !status.is_success() {
        let text = upstream.text().await.unwrap_or_default();
        return Ok(api_error(
            if status == reqwest::StatusCode::BAD_REQUEST { StatusCode::BAD_REQUEST } else { StatusCode::BAD_GATEWAY },
            format!("Antigravity HTTP {status}: {}", text.trim().chars().take(500).collect::<String>()),
        ));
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

pub fn credential() -> Result<String> {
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
                    let access = value
                        .get("token")
                        .and_then(|t| t.get("access_token"))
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

fn api_error(status: StatusCode, message: impl Into<String>) -> Response {
    axum::Json(json!({
        "type": "error",
        "error": {"type": "api_error", "message": message.into()}
    }))
    .into_response()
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
    Ok(json!({
        "model": format!("models/{upstream_id}"),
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
        assert_eq!(out["model"], "models/gemini-4-hydrogen");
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
