//! Anthropic Messages → OpenAI Chat Completions translation.
//!
//! This is the compatibility layer for OpenAI API keys, Mistral, Ollama and
//! custom OpenAI-compatible endpoints. It deliberately keeps the request
//! deterministic: the same Anthropic conversation produces the same OpenAI
//! message array, so provider-side prefix caching can work.

use crate::hosts::{Host, HostKind};
use anyhow::{Context, Result};
use axum::body::Body;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use serde_json::{json, Map, Value};
use url::Url;

const MAX_TOOL_SCHEMA_DEPTH: usize = 32;

#[allow(clippy::too_many_arguments)]
pub async fn forward(
    client: &reqwest::Client,
    host: &Host,
    key: Option<&str>,
    headers: &HeaderMap,
    bytes: Bytes,
    upstream_id: &str,
    virtual_model: &str,
    supported_efforts: &[String],
) -> Result<Response> {
    // OpenCode Zen serves its free models to anonymous callers (a per-IP
    // quota), so a Zen host without a key still forwards.
    if host.requires_key() && key.is_none() && host.kind != HostKind::OpenCode {
        return Ok(api_error(
            StatusCode::BAD_GATEWAY,
            format!("Claude Passerelle: host {} has no API key", host.label),
        ));
    }

    let mut original: Value = serde_json::from_slice(&bytes)
        .map_err(|e| anyhow::anyhow!("invalid Anthropic JSON request: {e}"))?;
    crate::providers::fold_midconversation_effort(&mut original);
    let stream = original
        .get("stream")
        .and_then(Value::as_bool)
        // The Messages API answers in one piece unless asked to stream.
        .unwrap_or(false);
    let mut openai =
        translate_request(&original, upstream_id, stream, host.kind, supported_efforts)?;
    if host.vibe {
        inject_vibe_metadata(&mut openai);
    }
    if let Some(object) = openai.as_object_mut() {
        if host.kind == HostKind::OpenAI {
            if let Some(max) = object.remove("max_tokens") {
                object.insert("max_completion_tokens".into(), max);
            }
        }
        if host.kind == HostKind::Ollama {
            object.remove("stream_options");
            object.remove("reasoning_effort");
        }
    }
    let session = headers
        .get("x-claude-code-session-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= 256);
    let mut upstream_headers = host.request_headers();
    upstream_headers.extend(host.session_headers(session));
    if host.kind != HostKind::Ollama {
        if let Some(session) = session {
            openai
                .as_object_mut()
                .expect("request object")
                .entry("prompt_cache_key")
                .or_insert_with(|| json!(session));
        }
    }

    let url = host.messages_url()?;
    let mut builder = client
        .post(&url)
        .header("content-type", "application/json")
        .header("accept-encoding", "identity")
        .json(&openai);
    if let Some(key) = key {
        builder = host.apply_credential(builder, key);
    }
    for (name, value) in &upstream_headers {
        builder = builder.header(name, value);
    }

    let upstream = builder
        .send()
        .await
        .context("send OpenAI-compatible request")?;
    let status = upstream.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        let text = upstream.text().await.unwrap_or_default();
        return Ok(api_error(
            StatusCode::BAD_GATEWAY,
            format!(
                "{} rejected the credential: {}",
                host.label,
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
        // A refused reasoning level is recoverable: retry once with a level
        // the provider names in its own error, instead of failing the turn.
        if let Some(levels) = refused_effort_levels(&text) {
            if let Some(effort) = original
                .get("output_config")
                .and_then(|v| v.get("effort"))
                .and_then(Value::as_str)
            {
                let accepted = negotiate_effort(effort, &levels);
                let mut retry_body =
                    translate_request(&original, upstream_id, stream, host.kind, &levels)?;
                retry_body["reasoning_effort"] = json!(accepted);
                let mut retry_req = client
                    .post(&url)
                    .header("content-type", "application/json")
                    .header("accept-encoding", "identity")
                    .json(&retry_body);
                if let Some(key) = key {
                    retry_req = host.apply_credential(retry_req, key);
                }
                if let Ok(retry_response) = retry_req.send().await {
                    if retry_response.status().is_success() {
                        return finish_success(retry_response, &original, stream, virtual_model)
                            .await;
                    }
                }
            }
        }
        // Some models refuse the field outright ("reasoning_effort is not
        // enabled for this model"): retry once without it.
        if refuses_any_effort(&text) && openai.get("reasoning_effort").is_some() {
            let mut retry_body = openai.clone();
            if let Some(object) = retry_body.as_object_mut() {
                object.remove("reasoning_effort");
            }
            let mut retry_req = client
                .post(&url)
                .header("content-type", "application/json")
                .header("accept-encoding", "identity")
                .json(&retry_body);
            if let Some(key) = key {
                retry_req = host.apply_credential(retry_req, key);
            }
            for (name, value) in &upstream_headers {
                retry_req = retry_req.header(name, value);
            }
            if let Ok(retry_response) = retry_req.send().await {
                if retry_response.status().is_success() {
                    return finish_success(retry_response, &original, stream, virtual_model).await;
                }
            }
        }
        let mut response = api_error(mapped, format!("{}: {}", host.label, truncate(&text, 800)));
        if let Some(retry) = retry {
            response.headers_mut().insert("retry-after", retry);
        }
        return Ok(response);
    }

    finish_success(upstream, &original, stream, virtual_model).await
}

/// Turn a successful upstream response into an Anthropic one, streaming or not.
async fn finish_success(
    upstream: reqwest::Response,
    original: &Value,
    stream: bool,
    virtual_model: &str,
) -> Result<Response> {
    let estimated_input = estimate_input_tokens(original);
    if stream {
        let sse = translate_stream(upstream, virtual_model.to_string(), estimated_input);
        let mut out = Response::new(Body::from_stream(sse));
        *out.status_mut() = StatusCode::OK;
        out.headers_mut().insert(
            axum::http::header::CONTENT_TYPE,
            axum::http::HeaderValue::from_static("text/event-stream"),
        );
        Ok(out)
    } else {
        let value: Value = upstream
            .json()
            .await
            .context("parse OpenAI-compatible response")?;
        let anthropic = translate_response(&value, virtual_model, estimated_input)?;
        let mut out = axum::Json(anthropic).into_response();
        *out.status_mut() = StatusCode::OK;
        Ok(out)
    }
}

/// Vibe-provisioned credentials bill the Vibe subscription only when the
/// request says it comes from Vibe. Without this the same key answers `402
/// billing_api_budget_exhausted`; with it, the plan's budget applies. Any
/// metadata the conversation already carries is kept.
pub(crate) fn inject_vibe_metadata(body: &mut Value) {
    let Some(object) = body.as_object_mut() else {
        return;
    };
    let metadata = object.entry("metadata").or_insert_with(|| json!({}));
    let Some(map) = metadata.as_object_mut() else {
        *metadata = json!({"call_source": "vibe_code"});
        return;
    };
    map.entry("call_source")
        .or_insert_with(|| json!("vibe_code"));
}

/// Whether a refusal says the model takes no reasoning effort at all.
fn refuses_any_effort(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    (lower.contains("reasoning_effort") || lower.contains("reasoning effort"))
        && (lower.contains("not enabled")
            || (lower.contains("not supported for this model")
                && refused_effort_levels(text).is_none()))
}

/// Recover the accepted effort levels from a provider's refusal.
///
/// Providers spell the list differently; Mistral emits
/// `supported values: [<ReasoningEffort.high: 'high'>, …]` while OpenAI-style
/// endpoints use a plain array. Pull the quoted level words out of either,
/// so the retry uses what the provider itself just told us.
fn refused_effort_levels(text: &str) -> Option<Vec<String>> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains("reasoning_effort") && !lower.contains("reasoning effort") {
        return None;
    }
    // Providers phrase the list differently: Mistral says "Must be one of
    // (<ReasoningEffort.high: 'high'>, …)" where OpenAI-style endpoints say
    // "supported values: […]". Accept both, or the retry never fires.
    let start = lower
        .find("supported values")
        .or_else(|| lower.find("must be one of"))?;
    let tail = &text[start..];
    let end = tail
        .find(']')
        .map(|i| i + 1)
        .unwrap_or_else(|| tail.len().min(400));
    let window = tail[..end].to_ascii_lowercase();
    let levels: Vec<String> = EFFORT_LADDER
        .iter()
        .filter(|level| {
            window.contains(&format!("'{level}'")) || window.contains(&format!("\"{level}\""))
        })
        .map(|level| (*level).to_string())
        .collect();
    (!levels.is_empty()).then_some(levels)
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

// ---------------------------------------------------------------------------
// Request translation
// ---------------------------------------------------------------------------

fn translate_request(
    original: &Value,
    upstream_id: &str,
    stream: bool,
    kind: HostKind,
    supported_efforts: &[String],
) -> Result<Value> {
    let system = collect_system(original.get("system"));
    let mut messages = Vec::new();
    if !system.is_empty() {
        messages.push(json!({"role": "system", "content": system}));
    }
    if let Some(items) = original.get("messages").and_then(Value::as_array) {
        for message in items {
            translate_message(message, &mut messages)?;
        }
    }
    messages = repair_tool_pairs(messages);

    let mut request = Map::new();
    request.insert("model".into(), json!(upstream_id));
    request.insert("messages".into(), json!(messages));
    request.insert("stream".into(), json!(stream));
    if stream {
        request.insert("stream_options".into(), json!({"include_usage": true}));
    }

    copy_number(original, &mut request, "max_tokens", "max_tokens");
    copy_number(original, &mut request, "temperature", "temperature");
    copy_number(original, &mut request, "top_p", "top_p");
    if let Some(stop) = original.get("stop_sequences").and_then(Value::as_array) {
        request.insert("stop".into(), json!(stop));
    }
    if let Some(effort) = original
        .get("output_config")
        .and_then(|v| v.get("effort"))
        .and_then(Value::as_str)
    {
        if let Some(mapped) = map_effort(kind, effort, supported_efforts) {
            request.insert("reasoning_effort".into(), json!(mapped));
        }
    }

    if let Some(tools) = original.get("tools").and_then(Value::as_array) {
        let translated: Vec<Value> = tools.iter().filter_map(translate_tool).collect();
        if !translated.is_empty() {
            request.insert("tools".into(), json!(translated));
            if let Some(choice) = original.get("tool_choice") {
                if let Some(mapped) = translate_tool_choice(choice) {
                    request.insert("tool_choice".into(), mapped);
                }
            }
            if original
                .get("tool_choice")
                .and_then(|v| v.get("disable_parallel_tool_use"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                request.insert("parallel_tool_calls".into(), json!(false));
            }
        }
    }

    Ok(Value::Object(request))
}

/// Translate Claude Code's effort into the provider's vocabulary.
///
/// Providers disagree, and a wrong value is a hard 400: Mistral accepts
/// `none|low|high|xhigh|max` and **rejects `medium`**, OpenAI's own API takes
/// `minimal|low|medium|high`, while OpenAI's newer models served by
/// OpenRouter declare `supported_efforts` including `xhigh` and `max`.
///
/// When the catalog carried a `supported_efforts` list for this model, that
/// list is authoritative: the requested level is kept if it is listed, else
/// the nearest listed level is chosen (never above the request, so a
/// deliberate `low` never silently becomes `max`). Without metadata the
/// per-provider default applies.
fn map_effort<'a>(
    kind: HostKind,
    effort: &'a str,
    supported_efforts: &'a [String],
) -> Option<&'a str> {
    if kind == HostKind::Ollama {
        return None;
    }
    if !supported_efforts.is_empty() {
        return Some(negotiate_effort(effort, supported_efforts));
    }
    Some(match kind {
        // Mistral publishes no per-model effort list, and the accepted set
        // varies by model (mistral-small-2603 takes only none/high, while
        // deepseek-v4-1-flash rejects medium). Clamp to `high`, the level
        // every reasoning model accepts, and let the refusal retry step down
        // further when a model is stricter.
        HostKind::Mistral => match effort {
            "none" => "none",
            "low" => "low",
            _ => "high",
        },
        HostKind::OpenAI => match effort {
            "none" | "minimal" => "minimal",
            "low" => "low",
            "medium" => "medium",
            "high" | "xhigh" | "max" => "high",
            _ => "medium",
        },
        // Custom endpoints and aggregators speak the OpenAI dialect.
        _ => match effort {
            "low" => "low",
            "medium" => "medium",
            "high" | "xhigh" | "max" => "high",
            _ => "medium",
        },
    })
}

/// Effort levels from cheapest to most expensive, so an unsupported request
/// can step down to the nearest accepted level. Defined once, in `tiers`.
pub(crate) use crate::tiers::EFFORT_LADDER;

fn effort_rank(level: &str) -> Option<usize> {
    EFFORT_LADDER.iter().position(|known| *known == level)
}

/// Pick a level the provider actually accepts: exact match, else the closest
/// lower level, else the closest higher one. Anthropic's `xhigh` has no
/// OpenAI equivalent on models that stop at `high`, and some models reject
/// `medium` — both land on a neighbour instead of a 400.
pub(crate) fn negotiate_effort<'a>(requested: &'a str, supported: &'a [String]) -> &'a str {
    let accepts = |level: &str| supported.iter().any(|s| s.eq_ignore_ascii_case(level));
    if accepts(requested) {
        return requested;
    }
    let Some(rank) = effort_rank(requested) else {
        return supported.first().map(String::as_str).unwrap_or("high");
    };
    // Closest lower level first.
    for candidate in EFFORT_LADDER[..rank].iter().rev() {
        if accepts(candidate) {
            return candidate;
        }
    }
    for candidate in &EFFORT_LADDER[rank + 1..] {
        if accepts(candidate) {
            return candidate;
        }
    }
    supported.first().map(String::as_str).unwrap_or("high")
}

/// Copy a numeric field as it was written: an integer stays an integer, since
/// strict endpoints (GitHub Copilot) refuse `"max_tokens": 50.0`.
fn copy_number(original: &Value, out: &mut Map<String, Value>, from: &str, to: &str) {
    if let Some(value) = original.get(from).filter(|v| v.is_number()) {
        out.insert(to.into(), value.clone());
    }
}

pub(crate) fn collect_system(system: Option<&Value>) -> String {
    match system {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n\n"),
        _ => String::new(),
    }
}

fn translate_message(message: &Value, out: &mut Vec<Value>) -> Result<()> {
    let role = message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("user");
    let content = message.get("content");
    match role {
        "assistant" => translate_assistant(content, out),
        "system" => {
            let text = collect_system(content);
            if !text.is_empty() {
                out.push(json!({"role": "user", "content": format!("[system]\n{text}")}));
            }
            Ok(())
        }
        _ => translate_user(content, out),
    }
}

fn translate_user(content: Option<&Value>, out: &mut Vec<Value>) -> Result<()> {
    match content {
        Some(Value::String(s)) => {
            out.push(json!({"role": "user", "content": s}));
            Ok(())
        }
        Some(Value::Array(blocks)) => {
            let mut texts = Vec::new();
            let mut images = Vec::new();
            let mut tool_results = Vec::new();
            for block in blocks {
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = block.get("text").and_then(Value::as_str) {
                            texts.push(text.to_string());
                        }
                    }
                    Some("image") => {
                        if let Some(part) = image_part(block) {
                            images.push(part);
                        }
                    }
                    Some("tool_result") => {
                        let id = block
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown");
                        let is_error = block
                            .get("is_error")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let mut text = tool_result_text(block.get("content"));
                        if is_error {
                            text = format!("Error: {text}");
                        }
                        tool_results.push(json!({
                            "role": "tool",
                            "tool_call_id": id,
                            "content": text,
                        }));
                        // Images returned by a tool are surfaced in a user turn.
                        collect_tool_images(block.get("content"), &mut images);
                    }
                    Some("document") => {
                        if let Some(text) = document_text(block) {
                            texts.push(text);
                        }
                    }
                    _ => {}
                }
            }
            out.extend(tool_results);
            if !texts.is_empty() || !images.is_empty() {
                if images.is_empty() {
                    out.push(json!({"role": "user", "content": texts.join("\n\n")}));
                } else {
                    let mut parts = Vec::new();
                    if !texts.is_empty() {
                        parts.push(json!({"type": "text", "text": texts.join("\n\n")}));
                    }
                    parts.extend(images);
                    out.push(json!({"role": "user", "content": parts}));
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn translate_assistant(content: Option<&Value>, out: &mut Vec<Value>) -> Result<()> {
    let Some(blocks) = content.and_then(Value::as_array) else {
        if let Some(text) = content.and_then(Value::as_str) {
            if !text.is_empty() {
                out.push(json!({"role": "assistant", "content": text}));
            }
        }
        return Ok(());
    };
    let mut texts = Vec::new();
    let mut tool_calls = Vec::new();
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(text) = block.get("text").and_then(Value::as_str) {
                    texts.push(text.to_string());
                }
            }
            Some("tool_use") => {
                let id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4().simple()));
                let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
                let input = block.get("input").cloned().unwrap_or_else(|| json!({}));
                tool_calls.push(json!({
                    "id": id,
                    "type": "function",
                    "function": {
                        "name": name,
                        "arguments": serde_json::to_string(&input)?,
                    }
                }));
            }
            // Thinking blocks are provider-specific and are not replayed.
            _ => {}
        }
    }
    if texts.is_empty() && tool_calls.is_empty() {
        return Ok(());
    }
    let mut message = Map::new();
    message.insert("role".into(), json!("assistant"));
    message.insert(
        "content".into(),
        if texts.is_empty() {
            Value::Null
        } else {
            json!(texts.join("\n"))
        },
    );
    if !tool_calls.is_empty() {
        message.insert("tool_calls".into(), json!(tool_calls));
    }
    out.push(Value::Object(message));
    Ok(())
}

pub(crate) fn tool_result_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(|b| match b.get("type").and_then(Value::as_str) {
                Some("text") => b.get("text").and_then(Value::as_str).map(str::to_string),
                Some("image") => Some("[image]".to_string()),
                // Tool search hands a model a `tool_reference` instead of the
                // tool's schema; that is how the tool gets loaded, so dropping
                // it loses the call.
                Some("tool_reference") => b
                    .get("tool_name")
                    .and_then(Value::as_str)
                    .map(|name| format!("[tool loaded: {name}]")),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn collect_tool_images(content: Option<&Value>, images: &mut Vec<Value>) {
    if let Some(blocks) = content.and_then(Value::as_array) {
        for block in blocks {
            if block.get("type").and_then(Value::as_str) == Some("image") {
                if let Some(part) = image_part(block) {
                    images.push(part);
                }
            }
        }
    }
}

fn document_text(block: &Value) -> Option<String> {
    let source = block.get("source")?;
    if source.get("type").and_then(Value::as_str) == Some("text") {
        return source
            .get("data")
            .and_then(Value::as_str)
            .map(str::to_string);
    }
    if let Some(data) = source.get("data").and_then(Value::as_str) {
        return Some(format!(
            "[document {} omitted: {} bytes]",
            source
                .get("media_type")
                .and_then(Value::as_str)
                .unwrap_or("file"),
            data.len()
        ));
    }
    None
}

pub(crate) fn image_part(block: &Value) -> Option<Value> {
    let source = block.get("source")?;
    let url = match source.get("type").and_then(Value::as_str) {
        Some("base64") => {
            let media = source
                .get("media_type")
                .and_then(Value::as_str)
                .unwrap_or("image/png");
            let data = source.get("data").and_then(Value::as_str)?;
            format!("data:{media};base64,{data}")
        }
        Some("url") => source.get("url").and_then(Value::as_str)?.to_string(),
        _ => return None,
    };
    Some(json!({"type": "image_url", "image_url": {"url": url}}))
}

fn translate_tool(tool: &Value) -> Option<Value> {
    let name = tool.get("name").and_then(Value::as_str)?;
    // Tool-search metadata and built-in server tools cannot be expressed as
    // OpenAI functions; the harness retries with all tools when needed.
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
    let parameters = sanitize_schema(&schema, 0);
    Some(json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": parameters,
        }
    }))
}

pub(crate) fn translate_tool_choice(choice: &Value) -> Option<Value> {
    match choice.get("type").and_then(Value::as_str) {
        Some("auto") => Some(json!("auto")),
        Some("any") => Some(json!("required")),
        Some("none") => Some(json!("none")),
        Some("tool") => {
            let name = choice.get("name").and_then(Value::as_str)?;
            Some(json!({"type": "function", "function": {"name": name}}))
        }
        _ => None,
    }
}

pub(crate) fn sanitize_schema(schema: &Value, depth: usize) -> Value {
    if depth > MAX_TOOL_SCHEMA_DEPTH {
        return json!({"type": "object", "properties": {}});
    }
    let Some(object) = schema.as_object() else {
        return json!({"type": "object", "properties": {}});
    };
    let mut out = Map::new();
    for (key, value) in object {
        match key.as_str() {
            "$schema"
            | "$id"
            | "title"
            | "default"
            | "examples"
            | "example"
            | "const"
            | "patternProperties"
            | "unevaluatedProperties"
            | "deprecated"
            | "readOnly"
            | "writeOnly" => {}
            "properties" => {
                if let Some(props) = value.as_object() {
                    let mut clean = Map::new();
                    for (name, prop) in props {
                        clean.insert(name.clone(), sanitize_schema(prop, depth + 1));
                    }
                    out.insert("properties".into(), Value::Object(clean));
                }
            }
            "required" => {
                if let Some(required) = value.as_array() {
                    let props = object.get("properties").and_then(Value::as_object);
                    let filtered: Vec<Value> = required
                        .iter()
                        .filter(|r| {
                            r.as_str().is_some_and(|name| {
                                props.map(|p| p.contains_key(name)).unwrap_or(false)
                            })
                        })
                        .cloned()
                        .collect();
                    if !filtered.is_empty() {
                        out.insert("required".into(), json!(filtered));
                    }
                }
            }
            "items" => {
                out.insert("items".into(), sanitize_schema(value, depth + 1));
            }
            "anyOf" | "oneOf" | "allOf" => {
                if let Some(items) = value.as_array() {
                    let cleaned: Vec<Value> = items
                        .iter()
                        .map(|v| sanitize_schema(v, depth + 1))
                        .collect();
                    out.insert(key.clone(), json!(cleaned));
                }
            }
            "additionalProperties" => {
                if value.is_boolean() {
                    out.insert(key.clone(), value.clone());
                }
            }
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    let is_object = out
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|t| t == "object")
        || out.contains_key("properties");
    if is_object {
        out.insert("type".into(), json!("object"));
        if !out.contains_key("properties") {
            out.insert("properties".into(), json!({}));
        }
    }
    Value::Object(out)
}

fn repair_tool_pairs(messages: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::new();
    let mut pending: Vec<String> = Vec::new();
    for message in messages {
        let role = message.get("role").and_then(Value::as_str).unwrap_or("");
        if role == "tool" {
            let id = message
                .get("tool_call_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            if pending.iter().any(|p| p.as_str() == id) {
                pending.retain(|p| p.as_str() != id);
                out.push(message);
            } else {
                let content = message.get("content").and_then(Value::as_str).unwrap_or("");
                out.push(json!({"role": "user", "content": format!("[tool result] {content}")}));
            }
            continue;
        }
        if !pending.is_empty() {
            for id in pending.drain(..) {
                out.push(json!({"role": "tool", "tool_call_id": id, "content": "(no result)"}));
            }
        }
        if role == "assistant" {
            if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
                for call in calls {
                    if let Some(id) = call.get("id").and_then(Value::as_str) {
                        pending.push(id.to_string());
                    }
                }
            }
        }
        out.push(message);
    }
    for id in pending {
        out.push(json!({"role": "tool", "tool_call_id": id, "content": "(no result)"}));
    }
    out
}

// ---------------------------------------------------------------------------
// Response translation
// ---------------------------------------------------------------------------

fn map_finish(reason: Option<&str>) -> &'static str {
    match reason {
        Some("stop") => "end_turn",
        Some("length") => "max_tokens",
        Some("tool_calls") => "tool_use",
        Some("content_filter") => "refusal",
        _ => "end_turn",
    }
}

fn usage_numbers(usage: &Value, estimated_input: u64) -> (u64, u64, u64, u64) {
    let prompt = usage
        .get("prompt_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(estimated_input);
    let completion = usage
        .get("completion_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cached = usage
        .get("prompt_tokens_details")
        .and_then(|v| v.get("cached_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    // OpenAI reports only `cached_tokens`; `cache_write_tokens` is not a field
    // it emits, so a miss is simply the uncached part of the prompt.
    let written = usage
        .get("prompt_tokens_details")
        .and_then(|v| v.get("cache_write_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    (prompt.saturating_sub(cached), completion, cached, written)
}

fn translate_response(value: &Value, virtual_model: &str, estimated_input: u64) -> Result<Value> {
    let choice = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|v| v.first())
        .context("OpenAI response has no choices")?;
    let message = choice.get("message").cloned().unwrap_or_else(|| json!({}));
    let mut content = Vec::new();
    if let Some(text) = message.get("content").and_then(Value::as_str) {
        if !text.is_empty() {
            content.push(json!({"type": "text", "text": text}));
        }
    }
    if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
        for call in calls {
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("toolu_unknown");
            let name = call
                .get("function")
                .and_then(|f| f.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("tool");
            let args = call
                .get("function")
                .and_then(|f| f.get("arguments"))
                .and_then(Value::as_str)
                .unwrap_or("{}");
            let input: Value = serde_json::from_str(args).unwrap_or_else(|_| json!({}));
            content.push(json!({"type": "tool_use", "id": id, "name": name, "input": input}));
        }
    }
    let finish = choice.get("finish_reason").and_then(Value::as_str);
    let null = Value::Null;
    let (input, output, cached, written) =
        usage_numbers(value.get("usage").unwrap_or(&null), estimated_input);
    Ok(json!({
        "id": format!("msg_{}", uuid::Uuid::new_v4().simple()),
        "type": "message",
        "role": "assistant",
        "model": virtual_model,
        "content": content,
        "stop_reason": map_finish(finish),
        "stop_sequence": Value::Null,
        "usage": {
            "input_tokens": input,
            "output_tokens": output,
            "cache_read_input_tokens": cached,
            "cache_creation_input_tokens": written,
        }
    }))
}

fn estimate_input_tokens(original: &Value) -> u64 {
    let text = original.to_string();
    (text.len() as u64 / 4).max(1)
}

pub(crate) fn sse(event: &str, data: Value) -> Bytes {
    Bytes::from(format!("event: {event}\ndata: {data}\n\n"))
}

pub(crate) fn take_event(buf: &mut BytesMut) -> Option<Bytes> {
    let lf = buf.windows(2).position(|w| w == b"\n\n");
    let crlf = buf.windows(4).position(|w| w == b"\r\n\r\n");
    match (lf, crlf) {
        (Some(pos), None) => Some(buf.split_to(pos + 2).freeze()),
        (None, Some(pos)) => Some(buf.split_to(pos + 4).freeze()),
        (Some(lf), Some(crlf)) if lf <= crlf => Some(buf.split_to(lf + 2).freeze()),
        (_, Some(crlf)) => Some(buf.split_to(crlf + 4).freeze()),
        (None, None) => None,
    }
}

// The block is announced (yields) between the check and the insert.
#[allow(clippy::map_entry)]
fn patch_stream(
    upstream: reqwest::Response,
    virtual_model: String,
    estimated_input: u64,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> {
    async_stream::stream! {
        let mut stream = upstream.bytes_stream();
        let mut buf = BytesMut::new();
        let mut block_index: u32 = 0;
        let mut text_open = false;
        let mut tool_blocks: std::collections::BTreeMap<u64, (u32, bool)> = Default::default();
        let mut usage = Value::Null;
        let mut finish: Option<String> = None;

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
                "usage": {
                    "input_tokens": estimated_input,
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
                    if let Some(u) = value.get("usage").filter(|u| !u.is_null()) {
                        usage = u.clone();
                    }
                    let Some(choice) = value.get("choices").and_then(Value::as_array).and_then(|c| c.first()) else { continue };
                    if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                        finish = Some(reason.to_string());
                    }
                    let Some(delta) = choice.get("delta") else { continue };

                    if let Some(text) = delta.get("content").and_then(Value::as_str) {
                        if !text.is_empty() {
                            if !text_open {
                                yield Ok(sse("content_block_start", json!({
                                    "type": "content_block_start",
                                    "index": block_index,
                                    "content_block": {"type": "text", "text": ""}
                                })));
                                text_open = true;
                            }
                            yield Ok(sse("content_block_delta", json!({
                                "type": "content_block_delta",
                                "index": block_index,
                                "delta": {"type": "text_delta", "text": text}
                            })));
                        }
                    }

                    if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
                        for call in calls {
                            let tool_index = call.get("index").and_then(Value::as_u64).unwrap_or(0);
                            if !tool_blocks.contains_key(&tool_index) {
                                if text_open {
                                    yield Ok(sse("content_block_stop", json!({
                                        "type": "content_block_stop",
                                        "index": block_index
                                    })));
                                    text_open = false;
                                    block_index += 1;
                                }
                                let id = call
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .map(str::to_string)
                                    .unwrap_or_else(|| format!("toolu_{}", uuid::Uuid::new_v4().simple()));
                                let name = call
                                    .get("function")
                                    .and_then(|f| f.get("name"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("tool");
                                yield Ok(sse("content_block_start", json!({
                                    "type": "content_block_start",
                                    "index": block_index,
                                    "content_block": {"type": "tool_use", "id": id, "name": name, "input": {}}
                                })));
                                tool_blocks.insert(tool_index, (block_index, true));
                                block_index += 1;
                            }
                            if let Some(partial) = call
                                .get("function")
                                .and_then(|f| f.get("arguments"))
                                .and_then(Value::as_str)
                            {
                                let index = tool_blocks[&tool_index].0;
                                yield Ok(sse("content_block_delta", json!({
                                    "type": "content_block_delta",
                                    "index": index,
                                    "delta": {"type": "input_json_delta", "partial_json": partial}
                                })));
                            }
                        }
                    }
                }
            }
        }

        if text_open {
            yield Ok(sse("content_block_stop", json!({
                "type": "content_block_stop",
                "index": block_index
            })));
        }
        for (index, _) in tool_blocks.values() {
            yield Ok(sse("content_block_stop", json!({
                "type": "content_block_stop",
                "index": index
            })));
        }
        let (input, output, cached, written) = usage_numbers(&usage, estimated_input);
        yield Ok(sse("message_delta", json!({
            "type": "message_delta",
            "delta": {"stop_reason": map_finish(finish.as_deref()), "stop_sequence": Value::Null},
            "usage": {
                "input_tokens": input,
                "output_tokens": output,
                "cache_read_input_tokens": cached,
                "cache_creation_input_tokens": written
            }
        })));
        yield Ok(sse("message_stop", json!({"type": "message_stop"})));
    }
}

fn translate_stream(
    upstream: reqwest::Response,
    virtual_model: String,
    estimated_input: u64,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> {
    patch_stream(upstream, virtual_model, estimated_input)
}

/// Kept for adapters that need to rebase a URL onto a path.
pub fn join(base: &str, path: &str) -> Result<String> {
    let base = Url::parse(base)?;
    Ok(base.join(path)?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_tools_and_repairs_missing_results() {
        let original = json!({
            "model": "claude-haiku-4-5",
            "system": [{"type": "text", "text": "You are Claude Code."}],
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": [
                    {"type": "text", "text": "checking"},
                    {"type": "tool_use", "id": "toolu_1", "name": "Read", "input": {"file_path": "/tmp/x"}}
                ]},
                {"role": "user", "content": "next"}
            ],
            "tools": [{
                "name": "Read",
                "description": "read",
                "input_schema": {"type": "object", "properties": {"file_path": {"type": "string"}}, "required": ["file_path"]}
            }],
            "max_tokens": 100,
            "stream": true
        });
        let out = translate_request(&original, "gpt-test", true, HostKind::OpenAI, &[]).unwrap();
        assert_eq!(out["model"], "gpt-test");
        assert_eq!(out["messages"][0]["role"], "system");
        assert!(out["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["role"] == "tool"));
        assert_eq!(out["tools"][0]["function"]["name"], "Read");
        assert_eq!(out["stream"], true);
    }

    fn offered(levels: &[&str]) -> Vec<String> {
        levels.iter().map(|l| (*l).to_string()).collect()
    }

    #[test]
    fn vibe_requests_carry_the_call_source() {
        // Without this the same key is 402 billing_api_budget_exhausted.
        let mut body = json!({"model": "mistral-large-latest", "messages": []});
        inject_vibe_metadata(&mut body);
        assert_eq!(body["metadata"]["call_source"], "vibe_code");
        // Metadata the conversation already carries is kept.
        let mut body = json!({"metadata": {"user_id": "u1", "call_source": "other"}});
        inject_vibe_metadata(&mut body);
        assert_eq!(body["metadata"]["user_id"], "u1");
        assert_eq!(body["metadata"]["call_source"], "other");
    }

    #[test]
    fn sends_the_provider_its_own_effort_vocabulary() {
        // Without metadata, the per-provider default applies: Mistral clamps
        // to `high`, the level every reasoning model accepts.
        assert_eq!(map_effort(HostKind::Mistral, "max", &[]), Some("high"));
        assert_eq!(map_effort(HostKind::Mistral, "xhigh", &[]), Some("high"));
        assert_eq!(map_effort(HostKind::Mistral, "medium", &[]), Some("high"));
        assert_eq!(map_effort(HostKind::Mistral, "none", &[]), Some("none"));
        // OpenAI's own API takes the Anthropic scale down to `high`.
        assert_eq!(map_effort(HostKind::OpenAI, "max", &[]), Some("high"));
        assert_eq!(map_effort(HostKind::OpenAI, "medium", &[]), Some("medium"));
        // Ollama has no effort parameter at all.
        assert_eq!(map_effort(HostKind::Ollama, "high", &[]), None);
    }

    #[test]
    fn mistral_clamps_to_a_level_every_model_accepts() {
        // No declared list: never send a level the model may reject.
        assert_eq!(map_effort(HostKind::Mistral, "xhigh", &[]), Some("high"));
        assert_eq!(map_effort(HostKind::Mistral, "max", &[]), Some("high"));
        assert_eq!(map_effort(HostKind::Mistral, "medium", &[]), Some("high"));
        assert_eq!(map_effort(HostKind::Mistral, "high", &[]), Some("high"));
        assert_eq!(map_effort(HostKind::Mistral, "low", &[]), Some("low"));
        assert_eq!(map_effort(HostKind::Mistral, "none", &[]), Some("none"));
        // A declared list still wins, and steps down rather than up.
        let strict = offered(&["none", "high"]);
        assert_eq!(map_effort(HostKind::Mistral, "max", &strict), Some("high"));
    }

    #[test]
    fn provider_metadata_wins_over_the_default_vocabulary() {
        // The user is right about OpenAI: newer models served by OpenRouter
        // declare `max` and `xhigh`, and those must reach the upstream.
        let gpt = offered(&["max", "xhigh", "high", "medium", "low"]);
        assert_eq!(map_effort(HostKind::CustomOpenAI, "max", &gpt), Some("max"));
        assert_eq!(
            map_effort(HostKind::CustomOpenAI, "xhigh", &gpt),
            Some("xhigh")
        );
        // A model that stops at `high` steps down, never up.
        let capped = offered(&["high", "medium", "low"]);
        assert_eq!(
            map_effort(HostKind::CustomOpenAI, "max", &capped),
            Some("high")
        );
        assert_eq!(
            map_effort(HostKind::CustomOpenAI, "xhigh", &capped),
            Some("high")
        );
        // Mistral's real list, including the `medium` hole.
        let mistral = offered(&["none", "low", "high", "xhigh", "max"]);
        assert_eq!(
            map_effort(HostKind::Mistral, "medium", &mistral),
            Some("low")
        );
        assert_eq!(map_effort(HostKind::Mistral, "max", &mistral), Some("max"));
    }

    #[test]
    fn negotiation_never_fails_on_effort_alone() {
        // Exact match, then the closest lower level, then the closest higher.
        assert_eq!(negotiate_effort("high", &offered(&["low", "high"])), "high");
        assert_eq!(negotiate_effort("max", &offered(&["none", "low"])), "low");
        assert_eq!(negotiate_effort("none", &offered(&["high"])), "high");
        // An unknown level falls back to the first declared one.
        assert_eq!(
            negotiate_effort("turbo", &offered(&["high", "low"])),
            "high"
        );
        // An empty list never yields a value the upstream cannot parse.
        assert_eq!(negotiate_effort("max", &[]), "high");
    }

    #[test]
    fn effort_survives_translation_for_each_provider() {
        let original = json!({
            "model": "claude-opus-5-5",
            "messages": [{"role": "user", "content": "hi"}],
            "output_config": {"effort": "max"},
            "max_tokens": 10
        });
        // Mistral publishes no list, so `max` clamps to `high`.
        let out = translate_request(
            &original,
            "deepseek-v4-1-flash-1017",
            true,
            HostKind::Mistral,
            &[],
        )
        .unwrap();
        assert_eq!(out["reasoning_effort"], "high");
        let out = translate_request(&original, "gpt-5", true, HostKind::OpenAI, &[]).unwrap();
        assert_eq!(out["reasoning_effort"], "high");
        let declared = offered(&["max", "xhigh", "high", "medium", "low"]);
        let out = translate_request(
            &original,
            "gpt-6.2",
            true,
            HostKind::CustomOpenAI,
            &declared,
        )
        .unwrap();
        assert_eq!(out["reasoning_effort"], "max");
    }

    #[test]
    fn integers_stay_integers() {
        let original = json!({"model":"m","max_tokens":50,"temperature":0.5,"messages":[{"role":"user","content":"hi"}]});
        let out = translate_request(&original, "kimi-k3", true, HostKind::Copilot, &[]).unwrap();
        assert_eq!(out["max_tokens"].to_string(), "50");
        assert_eq!(out["temperature"].to_string(), "0.5");
    }

    #[test]
    fn spots_a_model_that_takes_no_effort() {
        let ministral = r#"{"object":"error","message":"reasoning_effort is not enabled for this model","type":"invalid_request_invalid_args"}"#;
        assert!(refuses_any_effort(ministral));
        let levels = r#"{"message":"reasoning_effort xhigh is not supported for this model, supported values: [<ReasoningEffort.high: 'high'>]"}"#;
        assert!(!refuses_any_effort(levels));
        assert!(!refuses_any_effort(r#"{"message":"context too long"}"#));
    }

    #[test]
    fn recovers_the_levels_from_a_provider_refusal() {
        // Mistral's exact shape: Python enum reprs inside a list.
        // Mistral also spells it "Must be one of (<ReasoningEffort.none: …>)".
        let must = r#"{"error":{"message":"reasoning_effort='xhigh' is not supported for this model. Must be one of (<ReasoningEffort.none: 'none'>, <ReasoningEffort.high: 'high'>)"}}"#;
        assert_eq!(
            refused_effort_levels(must).expect("levels"),
            vec!["none", "high"]
        );
        let mistral = r#"{"object":"error","message":"reasoning_effort xhigh is not supported for this model, supported values: [<ReasoningEffort.high: 'high'>, <ReasoningEffort.low: 'low'>, <ReasoningEffort.medium: 'medium'>]"}"#;
        let levels = refused_effort_levels(mistral).expect("levels");
        assert_eq!(levels, vec!["low", "medium", "high"]);
        assert_eq!(negotiate_effort("xhigh", &levels), "high");
        assert_eq!(negotiate_effort("low", &levels), "low");
        // A plain JSON array works too.
        let plain =
            r#"{"error":{"message":"bad reasoning_effort","supported values": ["low","high"]}}"#;
        assert_eq!(
            refused_effort_levels(plain).expect("levels"),
            vec!["low", "high"]
        );
        // An unrelated 400 yields no retry.
        assert!(refused_effort_levels(r#"{"error":{"message":"bad tools"}}"#).is_none());
    }

    #[test]
    fn maps_openai_usage_to_anthropic_usage() {
        let value = json!({
            "choices": [{"message": {"content": "ok"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 100, "completion_tokens": 7, "prompt_tokens_details": {"cached_tokens": 40}}
        });
        let out = translate_response(&value, "passerelle/claude-x", 90).unwrap();
        assert_eq!(out["usage"]["input_tokens"], 60);
        assert_eq!(out["usage"]["cache_read_input_tokens"], 40);
        assert_eq!(out["usage"]["output_tokens"], 7);
        assert_eq!(out["model"], "passerelle/claude-x");
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    /// The translation must be deterministic, or the provider prefix cache
    /// never warms: same conversation in, same bytes out.
    #[test]
    fn translation_is_deterministic() {
        let original = json!({
            "model": "claude-opus-5-5",
            "system": [{"type": "text", "text": "You are Claude Code."}],
            "messages": [{"role": "user", "content": "hi"}],
            "tools": [{"name": "Read", "description": "read", "input_schema": {"type": "object"}}],
            "max_tokens": 32
        });
        let first = translate_request(&original, "m", true, HostKind::CustomOpenAI, &[]).unwrap();
        let second = translate_request(&original, "m", true, HostKind::CustomOpenAI, &[]).unwrap();
        assert_eq!(
            first, second,
            "identical prompts must translate identically"
        );
        // The system prompt is a single stable block, never reordered.
        assert_eq!(first["messages"][0]["role"], "system");
    }

    /// Changing effort touches only `reasoning_effort`, so the prefix stays.
    #[test]
    fn effort_change_keeps_the_prefix() {
        let base = json!({
            "model": "claude-opus-5-5",
            "system": "You are Claude Code.",
            "messages": [{"role": "user", "content": "hi"}],
            "max_tokens": 32
        });
        let mut low = base.clone();
        low["output_config"] = json!({"effort": "low"});
        let mut high = base.clone();
        high["output_config"] = json!({"effort": "high"});
        let a = translate_request(&low, "m", true, HostKind::CustomOpenAI, &[]).unwrap();
        let b = translate_request(&high, "m", true, HostKind::CustomOpenAI, &[]).unwrap();
        assert_eq!(
            a["messages"], b["messages"],
            "effort must not rewrite the prompt"
        );
        assert_ne!(a["reasoning_effort"], b["reasoning_effort"]);
    }
}
