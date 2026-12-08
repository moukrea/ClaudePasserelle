//! ChatGPT/Codex Responses adapter for OpenAI OAuth hosts.
//!
//! The ChatGPT subscription flow (Codex PKCE) exposes a Responses API at
//! `chatgpt.com/backend-api/codex`. This module translates Anthropic Messages
//! to Responses input items and translates the Responses event stream back to
//! Anthropic SSE. It is experimental: OpenAI does not document this endpoint
//! for third-party clients.

use crate::providers::openai;
use anyhow::{Context, Result};
use axum::body::Body;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub fn base_url() -> String {
    std::env::var("PASSERELLE_CODEX_BASE_URL")
        .unwrap_or_else(|_| "https://chatgpt.com/backend-api/codex".into())
        .trim_end_matches('/')
        .to_string()
}

#[allow(clippy::too_many_arguments)]
pub async fn forward(
    client: &reqwest::Client,
    base: &str,
    host_label: &str,
    access_token: &str,
    account_id: Option<&str>,
    headers: &HeaderMap,
    // Headers the host declares for itself (`Host::request_headers`): the
    // Grok proxy answers 426 "your CLI is outdated" without its client
    // identity, which used to be left to the Codex defaults below.
    host_headers: &[(String, String)],
    bytes: Bytes,
    upstream_id: &str,
    virtual_model: &str,
    supported_efforts: &[String],
    is_codex: bool,
) -> Result<Response> {
    let mut original: Value = serde_json::from_slice(&bytes)
        .map_err(|e| anyhow::anyhow!("invalid Anthropic JSON request: {e}"))?;
    crate::providers::fold_midconversation_effort(&mut original);
    let stream = original
        .get("stream")
        .and_then(Value::as_bool)
        // The Messages API answers in one piece unless asked to stream.
        .unwrap_or(false);
    let request = translate_request(&original, upstream_id, headers, supported_efforts, is_codex)?;
    let url = format!("{}/responses", base.trim_end_matches('/'));
    let mut builder = client
        .post(&url)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream")
        .header("accept-encoding", "identity")
        .header("OpenAI-Beta", "responses=experimental")
        .header("originator", "codex_cli_rs")
        .bearer_auth(access_token)
        .json(&request);
    if let Some(account) = account_id.filter(|a| !a.is_empty()) {
        builder = builder.header("chatgpt-account-id", account);
    }
    if let Some(session) = headers
        .get("x-claude-code-session-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= 256)
    {
        builder = builder.header("session_id", session);
    }
    // Host identity last, so a provider's own values win over the Codex
    // defaults above (a Grok call must not claim to be the Codex CLI).
    for (name, value) in host_headers {
        builder = builder.header(name.as_str(), value.as_str());
    }

    let upstream = builder
        .send()
        .await
        .context("send Codex Responses request")?;
    let status = upstream.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        let text = upstream.text().await.unwrap_or_default();
        return Ok(api_error(
            StatusCode::BAD_GATEWAY,
            format!(
                "{host_label} rejected the ChatGPT token: {}",
                truncate(&text, 400)
            ),
        ));
    }
    if !status.is_success() {
        let retry = upstream.headers().get("retry-after").cloned();
        let text = upstream.text().await.unwrap_or_default();
        let mapped = if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            StatusCode::TOO_MANY_REQUESTS
        } else if status == reqwest::StatusCode::BAD_REQUEST {
            StatusCode::BAD_REQUEST
        } else {
            StatusCode::BAD_GATEWAY
        };
        let mut response = api_error(mapped, format!("{host_label}: {}", truncate(&text, 800)));
        if let Some(retry) = retry {
            response.headers_mut().insert("retry-after", retry);
        }
        return Ok(response);
    }

    let estimated = (bytes.len() as u64 / 4).max(1);
    if !stream {
        return collect_non_streaming(upstream, virtual_model, estimated).await;
    }

    let sse = translate_stream(upstream, virtual_model.to_string(), estimated);
    let mut out = Response::new(Body::from_stream(sse));
    *out.status_mut() = StatusCode::OK;
    out.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("text/event-stream"),
    );
    Ok(out)
}

fn api_error(status: StatusCode, message: impl Into<String>) -> Response {
    let body = axum::Json(json!({
        "type": "error",
        "error": {
            "type": if status == StatusCode::NOT_FOUND { "not_found_error" } else { "api_error" },
            "message": message.into()
        }
    }));
    (status, body).into_response()
}

fn truncate(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

fn translate_request(
    original: &Value,
    upstream_id: &str,
    headers: &HeaderMap,
    supported_efforts: &[String],
    is_codex: bool,
) -> Result<Value> {
    let instructions = openai::collect_system(original.get("system"));
    let mut items = Vec::new();
    if let Some(messages) = original.get("messages").and_then(Value::as_array) {
        for message in messages {
            translate_message(message, &mut items)?;
        }
    }
    repair_function_pairs(&mut items);

    let mut request = Map::new();
    request.insert("model".into(), json!(upstream_id));
    if is_codex {
        // The ChatGPT Codex backend requires a non-empty `instructions` string.
        let text = if instructions.trim().is_empty() {
            "You are a helpful coding assistant."
        } else {
            instructions.as_str()
        };
        request.insert("instructions".into(), json!(text));
    } else if !instructions.is_empty() {
        request.insert("instructions".into(), json!(instructions));
    }
    request.insert("input".into(), json!(items));
    request.insert("stream".into(), json!(true));
    request.insert("store".into(), json!(false));
    request.insert("parallel_tool_calls".into(), json!(true));

    // The ChatGPT Codex backend rejects `max_output_tokens`, while Grok's
    // Responses proxy accepts it.
    if !is_codex {
        if let Some(max) = original.get("max_tokens").and_then(Value::as_u64) {
            request.insert("max_output_tokens".into(), json!(max));
        }
    }
    if let Some(effort) = original
        .get("output_config")
        .and_then(|v| v.get("effort"))
        .and_then(Value::as_str)
    {
        let effort = if !supported_efforts.is_empty() {
            openai::negotiate_effort(effort, supported_efforts)
        } else {
            match effort {
                "low" => "low",
                "medium" => "medium",
                "high" | "xhigh" | "max" => "high",
                _ => "medium",
            }
        };
        request.insert("reasoning".into(), json!({"effort": effort}));
    }

    if let Some(tools) = original.get("tools").and_then(Value::as_array) {
        let translated: Vec<Value> = tools.iter().filter_map(translate_tool).collect();
        if !translated.is_empty() {
            request.insert("tools".into(), json!(translated));
            if let Some(choice) = original.get("tool_choice").and_then(responses_tool_choice) {
                request.insert("tool_choice".into(), choice);
            }
        }
    }

    if let Some(session) = headers
        .get("x-claude-code-session-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= 256)
    {
        request.insert("prompt_cache_key".into(), json!(session));
    }

    Ok(Value::Object(request))
}

fn translate_message(message: &Value, items: &mut Vec<Value>) -> Result<()> {
    let role = message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("user");
    match role {
        "assistant" => translate_assistant(message.get("content"), items),
        "system" => {
            let text = openai::collect_system(message.get("content"));
            if !text.is_empty() {
                items.push(json!({
                    "type": "message",
                    "role": "user",
                    "content": [{"type": "input_text", "text": format!("[system]\n{text}")}]
                }));
            }
            Ok(())
        }
        _ => translate_user(message.get("content"), items),
    }
}

fn translate_user(content: Option<&Value>, items: &mut Vec<Value>) -> Result<()> {
    match content {
        Some(Value::String(text)) => {
            if !text.is_empty() {
                items.push(json!({
                    "type": "message",
                    "role": "user",
                    "content": [{"type": "input_text", "text": text}]
                }));
            }
            Ok(())
        }
        Some(Value::Array(blocks)) => {
            let mut parts = Vec::new();
            let mut pending_outputs = Vec::new();
            for block in blocks {
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = block.get("text").and_then(Value::as_str) {
                            parts.push(json!({"type": "input_text", "text": text}));
                        }
                    }
                    Some("image") => {
                        if let Some(image) = openai::image_part(block) {
                            let url = image
                                .get("image_url")
                                .and_then(|v| v.get("url"))
                                .and_then(Value::as_str)
                                .unwrap_or_default();
                            parts.push(json!({"type": "input_image", "image_url": url}));
                        }
                    }
                    Some("tool_result") => {
                        let id = block
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown");
                        let mut output = openai::tool_result_text(block.get("content"));
                        if block.get("is_error").and_then(Value::as_bool) == Some(true) {
                            output = format!("Error: {output}");
                        }
                        pending_outputs.push(json!({
                            "type": "function_call_output",
                            "call_id": id,
                            "output": output
                        }));
                    }
                    Some("document") => {
                        if let Some(text) = block
                            .get("source")
                            .and_then(|s| s.get("data"))
                            .and_then(Value::as_str)
                        {
                            parts.push(json!({"type": "input_text", "text": text}));
                        }
                    }
                    _ => {}
                }
            }
            items.extend(pending_outputs);
            if !parts.is_empty() {
                items.push(json!({"type": "message", "role": "user", "content": parts}));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn translate_assistant(content: Option<&Value>, items: &mut Vec<Value>) -> Result<()> {
    let Some(blocks) = content.and_then(Value::as_array) else {
        if let Some(text) = content.and_then(Value::as_str) {
            if !text.is_empty() {
                items.push(json!({
                    "type": "message",
                    "role": "assistant",
                    "content": [{"type": "output_text", "text": text}]
                }));
            }
        }
        return Ok(());
    };
    let mut text = String::new();
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = block.get("text").and_then(Value::as_str) {
                    text.push_str(t);
                }
            }
            Some("tool_use") => {
                if !text.is_empty() {
                    items.push(json!({
                        "type": "message",
                        "role": "assistant",
                        "content": [{"type": "output_text", "text": text}]
                    }));
                    text.clear();
                }
                let id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4().simple()));
                let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
                let arguments = serde_json::to_string(block.get("input").unwrap_or(&json!({})))?;
                items.push(json!({
                    "type": "function_call",
                    "name": name,
                    "arguments": arguments,
                    "call_id": id
                }));
            }
            _ => {}
        }
    }
    if !text.is_empty() {
        items.push(json!({
            "type": "message",
            "role": "assistant",
            "content": [{"type": "output_text", "text": text}]
        }));
    }
    Ok(())
}

fn translate_tool(tool: &Value) -> Option<Value> {
    let name = tool.get("name").and_then(Value::as_str)?;
    if tool
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|t| t != "custom")
    {
        return None;
    }
    let description = tool
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let schema = tool
        .get("input_schema")
        .cloned()
        .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
    Some(json!({
        "type": "function",
        "name": name,
        "description": description,
        "parameters": openai::sanitize_schema(&schema, 0),
        "strict": false
    }))
}

fn responses_tool_choice(choice: &Value) -> Option<Value> {
    match choice.get("type").and_then(Value::as_str) {
        Some("auto") => Some(json!("auto")),
        Some("any") => Some(json!("required")),
        Some("none") => Some(json!("none")),
        Some("tool") => {
            let name = choice.get("name").and_then(Value::as_str)?;
            Some(json!({"type": "function", "name": name}))
        }
        _ => None,
    }
}

fn repair_function_pairs(items: &mut Vec<Value>) {
    let mut out = Vec::with_capacity(items.len());
    let mut pending: Vec<String> = Vec::new();
    for item in items.drain(..) {
        let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "function_call_output" {
            let id = item.get("call_id").and_then(Value::as_str).unwrap_or("");
            if pending.iter().any(|p| p.as_str() == id) {
                pending.retain(|p| p.as_str() != id);
                out.push(item);
            } else {
                out.push(json!({
                    "type": "message",
                    "role": "user",
                    "content": [{"type": "input_text", "text": format!("[tool result] {}", item.get("output").and_then(Value::as_str).unwrap_or(""))}]
                }));
            }
            continue;
        }
        if !pending.is_empty() {
            for id in pending.drain(..) {
                out.push(
                    json!({"type": "function_call_output", "call_id": id, "output": "(no result)"}),
                );
            }
        }
        if kind == "function_call" {
            if let Some(id) = item.get("call_id").and_then(Value::as_str) {
                pending.push(id.to_string());
            }
        }
        out.push(item);
    }
    for id in pending {
        out.push(json!({"type": "function_call_output", "call_id": id, "output": "(no result)"}));
    }
    *items = out;
}

fn map_stop(reason: Option<&str>, has_tool: bool) -> &'static str {
    match reason {
        Some("max_output_tokens") => "max_tokens",
        Some("content_filter") => "refusal",
        _ if has_tool => "tool_use",
        _ => "end_turn",
    }
}

fn response_usage(usage: &Value, estimated: u64) -> (u64, u64, u64) {
    let input = usage
        .get("input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(estimated);
    let output = usage
        .get("output_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cached = usage
        .get("input_tokens_details")
        .and_then(|v| v.get("cached_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    (input.saturating_sub(cached), output, cached)
}

/// Collect the upstream Responses SSE stream into a single Anthropic Message JSON
/// response when the caller asked for `stream: false`.
async fn collect_non_streaming(
    upstream: reqwest::Response,
    virtual_model: &str,
    estimated: u64,
) -> Result<Response> {
    let mut stream = upstream.bytes_stream();
    let mut buf = BytesMut::new();
    let mut text_parts: Vec<String> = Vec::new();
    let mut current_text = String::new();
    let mut tools: Vec<(String, String, String)> = Vec::new();
    let mut tool_lookup: BTreeMap<String, usize> = BTreeMap::new();
    let mut usage = Value::Null;
    let mut finish: Option<String> = None;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.context("read Responses upstream stream")?;
        buf.extend_from_slice(&bytes);
        while let Some(event) = openai::take_event(&mut buf) {
            let Ok(raw) = std::str::from_utf8(&event) else {
                continue;
            };
            for line in raw.lines() {
                let Some(data) = line.trim_start().strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                let Ok(value) = serde_json::from_str::<Value>(data) else {
                    continue;
                };
                let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "response.output_item.added" => {
                        let item = value.get("item").cloned().unwrap_or_else(|| json!({}));
                        if item.get("type").and_then(Value::as_str) == Some("function_call") {
                            if !current_text.is_empty() {
                                text_parts.push(std::mem::take(&mut current_text));
                            }
                            let id = item
                                .get("call_id")
                                .or_else(|| item.get("id"))
                                .and_then(Value::as_str)
                                .unwrap_or("toolu_unknown")
                                .to_string();
                            let name = item
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("tool")
                                .to_string();
                            let idx = tools.len();
                            tools.push((id.clone(), name, String::new()));
                            if let Some(item_id) = item.get("id").and_then(Value::as_str) {
                                tool_lookup.insert(item_id.to_string(), idx);
                            }
                            tool_lookup.insert(id, idx);
                        }
                    }
                    "response.output_text.delta" => {
                        if let Some(delta) = value.get("delta").and_then(Value::as_str) {
                            current_text.push_str(delta);
                        }
                    }
                    "response.function_call_arguments.delta" => {
                        if let Some(idx) = value
                            .get("item_id")
                            .and_then(Value::as_str)
                            .and_then(|k| tool_lookup.get(k).copied())
                        {
                            if let Some(delta) = value.get("delta").and_then(Value::as_str) {
                                tools[idx].2.push_str(delta);
                            }
                        }
                    }
                    "response.output_item.done" => {
                        let item = value.get("item").cloned().unwrap_or_else(|| json!({}));
                        if item.get("type").and_then(Value::as_str) == Some("function_call") {
                            let key = item
                                .get("id")
                                .or_else(|| item.get("call_id"))
                                .and_then(Value::as_str);
                            if let Some(idx) = key.and_then(|k| tool_lookup.get(k).copied()) {
                                if tools[idx].2.is_empty() {
                                    if let Some(args) =
                                        item.get("arguments").and_then(Value::as_str)
                                    {
                                        tools[idx].2.push_str(args);
                                    }
                                }
                            }
                        }
                    }
                    "response.completed" | "response.incomplete" => {
                        if let Some(u) = value.get("response").and_then(|r| r.get("usage")) {
                            usage = u.clone();
                        }
                        if let Some(reason) = value
                            .get("response")
                            .and_then(|r| r.get("incomplete_details"))
                            .and_then(|d| d.get("reason"))
                            .and_then(Value::as_str)
                        {
                            finish = Some(reason.to_string());
                        }
                    }
                    "response.failed" => {
                        let message = value
                            .get("response")
                            .and_then(|r| r.get("error"))
                            .and_then(|e| e.get("message"))
                            .and_then(Value::as_str)
                            .unwrap_or("ChatGPT response failed");
                        return Ok(api_error(StatusCode::BAD_GATEWAY, message));
                    }
                    "error" => {
                        let message = value
                            .get("error")
                            .and_then(|e| e.get("message"))
                            .and_then(Value::as_str)
                            .unwrap_or("ChatGPT stream error");
                        return Ok(api_error(StatusCode::BAD_GATEWAY, message));
                    }
                    _ => {}
                }
            }
        }
    }
    if !current_text.is_empty() {
        text_parts.push(current_text);
    }

    let mut content = Vec::new();
    for text in text_parts {
        if !text.is_empty() {
            content.push(json!({"type": "text", "text": text}));
        }
    }
    let saw_tool = !tools.is_empty();
    for (id, name, args) in tools {
        let input: Value = if args.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&args).unwrap_or_else(|_| json!({}))
        };
        content.push(json!({"type": "tool_use", "id": id, "name": name, "input": input}));
    }
    let (input, output, cached) = response_usage(&usage, estimated);
    let body = json!({
        "id": format!("msg_{}", uuid::Uuid::new_v4().simple()),
        "type": "message",
        "role": "assistant",
        "model": virtual_model,
        "content": content,
        "stop_reason": map_stop(finish.as_deref(), saw_tool),
        "stop_sequence": Value::Null,
        "usage": {
            "input_tokens": input,
            "output_tokens": output,
            "cache_read_input_tokens": cached,
            "cache_creation_input_tokens": 0
        }
    });
    let mut out = axum::Json(body).into_response();
    *out.status_mut() = StatusCode::OK;
    Ok(out)
}

fn translate_stream(
    upstream: reqwest::Response,
    virtual_model: String,
    estimated: u64,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> {
    async_stream::stream! {
        let mut stream = upstream.bytes_stream();
        let mut buf = BytesMut::new();
        let mut text_open = false;
        let mut text_index = 0u32;
        let mut next_index = 0u32;
        let mut tools: BTreeMap<String, (u32, bool, bool)> = BTreeMap::new();
        let mut usage = Value::Null;
        let mut finish: Option<String> = None;
        let mut saw_tool = false;

        yield Ok(openai::sse("message_start", json!({
            "type": "message_start",
            "message": {
                "id": format!("msg_{}", uuid::Uuid::new_v4().simple()),
                "type": "message",
                "role": "assistant",
                "model": virtual_model,
                "content": [],
                "stop_reason": Value::Null,
                "stop_sequence": Value::Null,
                "usage": {
                    "input_tokens": estimated,
                    "output_tokens": 0,
                    "cache_read_input_tokens": 0,
                    "cache_creation_input_tokens": 0
                }
            }
        })));

        while let Some(chunk) = stream.next().await {
            let bytes = match chunk {
                Ok(b) => b,
                Err(e) => {
                    yield Ok(openai::sse("error", json!({
                        "type": "error",
                        "error": {"type": "api_error", "message": format!("passerelle Codex upstream: {e}")}
                    })));
                    return;
                }
            };
            buf.extend_from_slice(&bytes);
            while let Some(event) = openai::take_event(&mut buf) {
                let Ok(text) = std::str::from_utf8(&event) else { continue };
                for line in text.lines() {
                    let Some(data) = line.trim_start().strip_prefix("data:") else { continue };
                    let data = data.trim();
                    if data.is_empty() || data == "[DONE]" { continue; }
                    let Ok(value) = serde_json::from_str::<Value>(data) else { continue };
                    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
                    match kind {
                        "response.output_item.added" => {
                            let item = value.get("item").cloned().unwrap_or_else(|| json!({}));
                            if item.get("type").and_then(Value::as_str) == Some("function_call") {
                                if text_open {
                                    yield Ok(openai::sse("content_block_stop", json!({
                                        "type": "content_block_stop",
                                        "index": text_index
                                    })));
                                    text_open = false;
                                }
                                let id = item
                                    .get("call_id")
                                    .or_else(|| item.get("id"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("toolu_unknown")
                                    .to_string();
                                let name = item
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("tool");
                                let index = next_index;
                                next_index += 1;
                                yield Ok(openai::sse("content_block_start", json!({
                                    "type": "content_block_start",
                                    "index": index,
                                    "content_block": {"type": "tool_use", "id": id, "name": name, "input": {}}
                                })));
                                if let Some(item_id) = item.get("id").and_then(Value::as_str) {
                                    tools.insert(item_id.to_string(), (index, true, false));
                                }
                                if let Some(call_id) = item.get("call_id").and_then(Value::as_str) {
                                    tools.insert(call_id.to_string(), (index, true, false));
                                }
                                saw_tool = true;
                            }
                        }
                        "response.output_text.delta" => {
                            if let Some(delta) = value.get("delta").and_then(Value::as_str) {
                                if !delta.is_empty() {
                                    if !text_open {
                                        text_index = next_index;
                                        next_index += 1;
                                        yield Ok(openai::sse("content_block_start", json!({
                                            "type": "content_block_start",
                                            "index": text_index,
                                            "content_block": {"type": "text", "text": ""}
                                        })));
                                        text_open = true;
                                    }
                                    yield Ok(openai::sse("content_block_delta", json!({
                                        "type": "content_block_delta",
                                        "index": text_index,
                                        "delta": {"type": "text_delta", "text": delta}
                                    })));
                                }
                            }
                        }
                        "response.function_call_arguments.delta" => {
                            let Some(item_id) = value.get("item_id").and_then(Value::as_str) else { continue };
                            let Some((index, open, saw_args)) = tools.get_mut(item_id) else { continue };
                            let index = *index;
                            let is_open = *open;
                            if is_open {
                                if let Some(delta) = value.get("delta").and_then(Value::as_str) {
                                    if !delta.is_empty() {
                                        *saw_args = true;
                                        yield Ok(openai::sse("content_block_delta", json!({
                                            "type": "content_block_delta",
                                            "index": index,
                                            "delta": {"type": "input_json_delta", "partial_json": delta}
                                        })));
                                    }
                                }
                            }
                        }
                        "response.output_item.done" => {
                            let item = value.get("item").cloned().unwrap_or_else(|| json!({}));
                            if item.get("type").and_then(Value::as_str) == Some("function_call") {
                                let id_key = item.get("id").and_then(Value::as_str).map(str::to_string);
                                let call_key = item.get("call_id").and_then(Value::as_str).map(str::to_string);
                                let found = id_key
                                    .as_deref()
                                    .and_then(|k| tools.get(k).copied())
                                    .or_else(|| call_key.as_deref().and_then(|k| tools.get(k).copied()));
                                if let Some((index, open, saw_args)) = found {
                                    if open {
                                        if !saw_args {
                                            if let Some(args) = item.get("arguments").and_then(Value::as_str) {
                                                if !args.is_empty() {
                                                    yield Ok(openai::sse("content_block_delta", json!({
                                                        "type": "content_block_delta",
                                                        "index": index,
                                                        "delta": {"type": "input_json_delta", "partial_json": args}
                                                    })));
                                                }
                                            }
                                        }
                                        yield Ok(openai::sse("content_block_stop", json!({
                                            "type": "content_block_stop",
                                            "index": index
                                        })));
                                        for k in [id_key, call_key].into_iter().flatten() {
                                            if let Some(entry) = tools.get_mut(&k) {
                                                entry.1 = false;
                                                entry.2 = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        "response.completed" | "response.incomplete" => {
                            if let Some(u) = value.get("response").and_then(|r| r.get("usage")) {
                                usage = u.clone();
                            }
                            if let Some(reason) = value
                                .get("response")
                                .and_then(|r| r.get("incomplete_details"))
                                .and_then(|d| d.get("reason"))
                                .and_then(Value::as_str)
                            {
                                finish = Some(reason.to_string());
                            }
                        }
                        "response.failed" => {
                            let message = value
                                .get("response")
                                .and_then(|r| r.get("error"))
                                .and_then(|e| e.get("message"))
                                .and_then(Value::as_str)
                                .unwrap_or("ChatGPT response failed");
                            yield Ok(openai::sse("error", json!({
                                "type": "error",
                                "error": {"type": "api_error", "message": message}
                            })));
                            return;
                        }
                        "error" => {
                            let message = value
                                .get("error")
                                .and_then(|e| e.get("message"))
                                .and_then(Value::as_str)
                                .unwrap_or("ChatGPT stream error");
                            yield Ok(openai::sse("error", json!({
                                "type": "error",
                                "error": {"type": "api_error", "message": message}
                            })));
                            return;
                        }
                        _ => {}
                    }
                }
            }
        }

        if text_open {
            yield Ok(openai::sse("content_block_stop", json!({
                "type": "content_block_stop",
                "index": text_index
            })));
        }
        let mut closed_indices = std::collections::BTreeSet::new();
        for (index, open, _) in tools.values() {
            if *open && closed_indices.insert(*index) {
                yield Ok(openai::sse("content_block_stop", json!({
                    "type": "content_block_stop",
                    "index": *index
                })));
            }
        }
        let (input, output, cached) = response_usage(&usage, estimated);
        yield Ok(openai::sse("message_delta", json!({
            "type": "message_delta",
            "delta": {"stop_reason": map_stop(finish.as_deref(), saw_tool), "stop_sequence": Value::Null},
            "usage": {
                "input_tokens": input,
                "output_tokens": output,
                "cache_read_input_tokens": cached,
                "cache_creation_input_tokens": 0
            }
        })));
        yield Ok(openai::sse("message_stop", json!({"type": "message_stop"})));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn translates_a_responses_stream_to_anthropic_sse() {
        use axum::routing::post;
        use axum::Router;
        use std::sync::{Arc, Mutex};

        let seen = Arc::new(Mutex::new(Value::Null));
        let captured = seen.clone();
        let mock = Router::new().route(
            "/responses",
            post(move |body: Bytes| async move {
                *captured.lock().unwrap() = serde_json::from_slice(&body).unwrap();
                let sse = concat!(
                    "event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_1\",\"model\":\"gpt-5.2\"}}\n\n",
                    "event: response.output_item.added\ndata: {\"type\":\"response.output_item.added\",\"item\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[]}}\n\n",
                    "event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"item_id\":\"msg_1\",\"delta\":\"Bonjour\"}\n\n",
                    "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_1\",\"usage\":{\"input_tokens\":100,\"output_tokens\":5,\"input_tokens_details\":{\"cached_tokens\":40}}}}\n\n"
                );
                (
                    StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                    sse,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

        let mut headers = HeaderMap::new();
        headers.insert("x-claude-code-session-id", "sess-1".parse().unwrap());
        let body = json!({
            "model": "claude-haiku-4-5",
            "system": "sys",
            "messages": [{"role": "user", "content": "hi"}],
            "max_tokens": 100,
            "stream": true
        });
        let response = forward(
            &reqwest::Client::new(),
            &format!("http://{addr}"),
            "Mock ChatGPT",
            "access-token",
            Some("acct_1"),
            &headers,
            &[("x-grok-client-version".to_string(), "1.0.97".to_string())],
            Bytes::from(body.to_string()),
            "gpt-5.2",
            "passerelle/claude-x",
            &[],
            false,
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let text = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        let text = String::from_utf8(text.to_vec()).unwrap();
        assert!(text.contains("Bonjour"), "{text}");
        assert!(text.contains("passerelle/claude-x"), "{text}");
        assert!(
            text.contains("\"input_tokens\":60"),
            "cached tokens should be removed: {text}"
        );
        assert!(text.contains("\"cache_read_input_tokens\":40"), "{text}");
        assert!(text.contains("message_stop"), "{text}");

        let request = seen.lock().unwrap().clone();
        assert_eq!(request["model"], "gpt-5.2");
        assert_eq!(request["instructions"], "sys");
        assert_eq!(request["prompt_cache_key"], "sess-1");
        assert_eq!(request["max_output_tokens"], 100);
    }

    #[tokio::test]
    async fn codex_non_streaming_collects_sse_and_omits_max_output_tokens() {
        use axum::routing::post;
        use axum::Router;
        use std::sync::{Arc, Mutex};

        let seen = Arc::new(Mutex::new(Value::Null));
        let captured = seen.clone();
        let mock = Router::new().route(
            "/responses",
            post(move |body: Bytes| async move {
                *captured.lock().unwrap() = serde_json::from_slice(&body).unwrap();
                let sse = concat!(
                    "event: response.output_item.added\ndata: {\"type\":\"response.output_item.added\",\"item\":{\"id\":\"fc_1\",\"call_id\":\"call_1\",\"type\":\"function_call\",\"name\":\"probe_ping\"}}\n\n",
                    "event: response.function_call_arguments.delta\ndata: {\"type\":\"response.function_call_arguments.delta\",\"item_id\":\"fc_1\",\"delta\":\"{\\\"ok\\\":true}\"}\n\n",
                    "event: response.output_item.done\ndata: {\"type\":\"response.output_item.done\",\"item\":{\"id\":\"fc_1\",\"call_id\":\"call_1\",\"type\":\"function_call\"}}\n\n",
                    "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_2\",\"usage\":{\"input_tokens\":10,\"output_tokens\":4}}}\n\n"
                );
                (
                    StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                    sse,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

        let headers = HeaderMap::new();
        let body = json!({
            "model": "claude-haiku-4-5",
            "messages": [{"role": "user", "content": "hi"}],
            "max_tokens": 64,
            "output_config": {"effort": "max"},
            "stream": false
        });
        let efforts = vec![
            "low".to_string(),
            "medium".to_string(),
            "high".to_string(),
            "xhigh".to_string(),
        ];
        let response = forward(
            &reqwest::Client::new(),
            &format!("http://{addr}"),
            "Mock ChatGPT",
            "access-token",
            Some("acct_1"),
            &headers,
            &[],
            Bytes::from(body.to_string()),
            "gpt-6-luna",
            "passerelle/openai/gpt-6-luna",
            &efforts,
            true,
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        let msg: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(msg["type"], "message");
        assert_eq!(msg["model"], "passerelle/openai/gpt-6-luna");
        assert_eq!(msg["stop_reason"], "tool_use");
        assert_eq!(msg["content"][0]["type"], "tool_use");
        assert_eq!(msg["content"][0]["name"], "probe_ping");
        assert_eq!(msg["content"][0]["input"]["ok"], true);

        let request = seen.lock().unwrap().clone();
        assert!(request
            .get("instructions")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty()));
        assert!(request.get("max_output_tokens").is_none());
        assert_eq!(request["reasoning"]["effort"], "xhigh");
    }

    #[test]
    fn translates_function_calls_to_responses_items() {
        let original = json!({
            "model": "claude-haiku-4-5",
            "system": "sys",
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": [
                    {"type": "tool_use", "id": "toolu_1", "name": "Read", "input": {"file_path": "/x"}}
                ]},
                {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "toolu_1", "content": "ok"}
                ]}
            ],
            "tools": [{"name": "Read", "description": "read", "input_schema": {"type": "object", "properties": {"file_path": {"type": "string"}}}}]
        });
        let headers = HeaderMap::new();
        let out = translate_request(&original, "gpt-5.2", &headers, &[], true).unwrap();
        assert_eq!(out["model"], "gpt-5.2");
        assert_eq!(out["instructions"], "sys");
        assert!(out["input"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["type"] == "function_call"));
        assert!(out["input"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["type"] == "function_call_output"));
        assert_eq!(out["tools"][0]["type"], "function");
    }
}
