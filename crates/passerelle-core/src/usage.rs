//! Per-request usage journal. Metadata only by default: no prompt, no tool
//! content, no secret. Native traffic is not tapped in this slice; foreign
//! routes are.

use crate::catalog::Pricing;
use crate::config::RequestClass;
use axum::body::Body;
use axum::http::HeaderMap;
use axum::response::Response;
use bytes::Bytes;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UsageRecord {
    pub at: String,
    pub session: Option<String>,
    pub agent: Option<String>,
    pub class: Option<RequestClass>,
    pub requested_model: String,
    pub routed_model: Option<String>,
    pub host_id: Option<String>,
    pub tier: Option<String>,
    /// The tier row the request went through, or null.
    #[serde(default)]
    pub row: Option<String>,
    /// The effort the router read from the request, or null.
    #[serde(default)]
    pub effort: Option<String>,
    /// The candidate that refused just before the one that answered, or null.
    #[serde(default)]
    pub fallback_from: Option<String>,
    /// The Claude Code quota status seen on a native answer, or null.
    #[serde(default)]
    pub quota_status: Option<String>,
    pub status: u16,
    pub error: Option<String>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub ttft_ms: Option<u64>,
    pub duration_ms: u64,
    pub cost_usd: Option<f64>,
}

#[derive(Clone)]
pub struct Meta {
    pub session: Option<String>,
    pub agent: Option<String>,
    pub class: Option<RequestClass>,
    pub requested_model: String,
    pub routed_model: String,
    pub host_id: String,
    pub tier: Option<String>,
    /// Set when the request went through a tier row.
    pub row: Option<String>,
    pub effort: Option<String>,
    pub fallback_from: Option<String>,
    pub quota_status: Option<String>,
    pub pricing: Option<Pricing>,
    pub started: Instant,
}

pub fn from_headers(
    headers: &HeaderMap,
    requested_model: String,
    routed_model: String,
    host_id: String,
    tier: Option<String>,
    pricing: Option<Pricing>,
) -> Meta {
    let get = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    Meta {
        session: get("x-claude-code-session-id"),
        agent: get("x-claude-code-agent-id"),
        class: get("x-claude-code-request-class").and_then(|v| RequestClass::parse(&v)),
        requested_model,
        routed_model,
        host_id,
        tier,
        row: None,
        effort: None,
        fallback_from: None,
        quota_status: None,
        pricing,
        started: Instant::now(),
    }
}

fn pricing_cost(meta: &Meta, input: u64, output: u64, read: u64, write: u64) -> Option<f64> {
    let p = meta.pricing.as_ref()?;
    let per_mtok = |tokens: u64, price: Option<f64>| price.map(|p| tokens as f64 / 1_000_000.0 * p);
    let mut cost = 0.0;
    let mut any = false;
    for part in [
        per_mtok(input, p.input),
        per_mtok(output, p.output),
        per_mtok(read, p.cache_read),
        per_mtok(write, p.cache_write),
    ]
    .into_iter()
    .flatten()
    {
        cost += part;
        any = true;
    }
    any.then_some(cost)
}

pub fn append(path: &Path, record: &UsageRecord) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    crate::store::private_file(path)?;
    writeln!(file, "{}", serde_json::to_string(record)?)?;
    Ok(())
}

pub fn read(path: &Path, limit: usize) -> anyhow::Result<Vec<UsageRecord>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut records: Vec<UsageRecord> = BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect();
    if records.len() > limit {
        records = records.split_off(records.len() - limit);
    }
    Ok(records)
}

pub fn clear(path: &Path) -> anyhow::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub fn summary(records: &[UsageRecord]) -> Value {
    let mut input = 0;
    let mut output = 0;
    let mut read = 0;
    let mut write = 0;
    let mut cost = 0.0;
    let mut cost_known = false;
    let mut errors = 0;
    let mut by_host: std::collections::BTreeMap<String, u64> = Default::default();
    let mut by_model: std::collections::BTreeMap<String, u64> = Default::default();
    // The model that really answered: a tier row's pick, else the model asked.
    let mut by_served: std::collections::BTreeMap<String, u64> = Default::default();
    for r in records {
        if r.status < 400 {
            let served = r
                .routed_model
                .as_deref()
                .filter(|m| !matches!(*m, "anthropic" | "native"))
                .unwrap_or(&r.requested_model);
            *by_served.entry(served.to_string()).or_default() += 1;
        }
        input += r.input_tokens;
        output += r.output_tokens;
        read += r.cache_read_tokens;
        write += r.cache_write_tokens;
        if let Some(c) = r.cost_usd {
            cost += c;
            cost_known = true;
        }
        if r.status >= 400 {
            errors += 1;
        }
        if let Some(host) = &r.host_id {
            *by_host.entry(host.clone()).or_default() += 1;
        }
        *by_model.entry(r.requested_model.clone()).or_default() += 1;
    }
    let cache_denominator = input + read + write;
    let cache_hit = if cache_denominator == 0 {
        0.0
    } else {
        read as f64 / cache_denominator as f64
    };
    serde_json::json!({
        "requests": records.len(),
        "errors": errors,
        "input_tokens": input,
        "output_tokens": output,
        "cache_read_tokens": read,
        "cache_write_tokens": write,
        "cache_hit_rate": cache_hit,
        "cost_usd": if cost_known { Some(cost) } else { None },
        "by_host": by_host,
        "by_model": by_model,
        "by_served": by_served,
        "recent": records.iter().rev().take(30).cloned().collect::<Vec<_>>(),
    })
}

/// Wrap a foreign response so its Anthropic SSE usage is recorded without
/// changing a single byte sent to Claude Code.
pub fn tap_response(response: Response, meta: Meta, path: &Path) -> Response {
    let status = response.status().as_u16();
    let is_sse = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/event-stream"));

    let is_json = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json"));

    if !(is_sse || is_json) || !response.status().is_success() {
        let record = UsageRecord {
            at: crate::store::now_rfc3339(),
            session: meta.session,
            agent: meta.agent,
            class: meta.class,
            requested_model: meta.requested_model,
            routed_model: Some(meta.routed_model),
            host_id: Some(meta.host_id),
            tier: meta.tier,
            row: meta.row,
            effort: meta.effort,
            fallback_from: meta.fallback_from,
            quota_status: meta.quota_status,
            status,
            error: (!response.status().is_success()).then(|| format!("HTTP {status}")),
            duration_ms: meta.started.elapsed().as_millis() as u64,
            ..Default::default()
        };
        let _ = append(path, &record);
        return response;
    }

    let (parts, body) = response.into_parts();
    let path = path.to_path_buf();
    let stream = async_stream::stream! {
        let mut inner = body.into_data_stream();
        let mut buf = bytes::BytesMut::new();
        let mut input = 0u64;
        let mut output = 0u64;
        let mut read = 0u64;
        let mut write = 0u64;
        let mut first_byte = None;
        let mut error = None;
        while let Some(chunk) = inner.next().await {
            match chunk {
                Ok(bytes) => {
                    if first_byte.is_none() {
                        first_byte = Some(meta.started.elapsed());
                    }
                    buf.extend_from_slice(&bytes);
                    // A one-piece answer is read whole once it has arrived.
                    if is_sse {
                        while let Some(event) = crate::providers::openai::take_event(&mut buf) {
                            parse_usage_event(&event, &mut input, &mut output, &mut read, &mut write);
                        }
                    }
                    yield Ok::<Bytes, axum::Error>(bytes);
                }
                Err(e) => {
                    error = Some(format!("{e}"));
                    yield Err(e);
                    break;
                }
            }
        }
        if !is_sse {
            if let Some(usage) = serde_json::from_slice::<Value>(&buf).ok().and_then(|v| v.get("usage").cloned()) {
                add_usage(&usage, &mut input, &mut output, &mut read, &mut write);
            }
        }
        let duration = meta.started.elapsed();
        let cost = pricing_cost(&meta, input, output, read, write);
        let record = UsageRecord {
            at: crate::store::now_rfc3339(),
            session: meta.session,
            agent: meta.agent,
            class: meta.class,
            requested_model: meta.requested_model,
            routed_model: Some(meta.routed_model),
            host_id: Some(meta.host_id),
            tier: meta.tier,
            row: meta.row,
            effort: meta.effort,
            fallback_from: meta.fallback_from,
            quota_status: meta.quota_status,
            status: if error.is_some() { 502 } else { 200 },
            error,
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: read,
            cache_write_tokens: write,
            ttft_ms: first_byte.map(|d: Duration| d.as_millis() as u64),
            duration_ms: duration.as_millis() as u64,
            cost_usd: cost,
        };
        let _ = append(&path, &record);
    };
    Response::from_parts(parts, Body::from_stream(stream))
}

fn parse_usage_event(
    event: &[u8],
    input: &mut u64,
    output: &mut u64,
    read: &mut u64,
    write: &mut u64,
) {
    let Ok(text) = std::str::from_utf8(event) else {
        return;
    };
    for line in text.lines() {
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
        let usage = match value.get("type").and_then(Value::as_str) {
            Some("message_start") => value.get("message").and_then(|m| m.get("usage")),
            Some("message_delta") => value.get("usage"),
            _ => None,
        };
        let Some(usage) = usage else { continue };
        add_usage(usage, input, output, read, write);
    }
}

fn add_usage(usage: &Value, input: &mut u64, output: &mut u64, read: &mut u64, write: &mut u64) {
    if let Some(v) = usage.get("input_tokens").and_then(Value::as_u64) {
        *input = (*input).max(v);
    }
    if let Some(v) = usage.get("output_tokens").and_then(Value::as_u64) {
        *output = (*output).max(v);
    }
    if let Some(v) = usage.get("cache_read_input_tokens").and_then(Value::as_u64) {
        *read = (*read).max(v);
    }
    if let Some(v) = usage
        .get("cache_creation_input_tokens")
        .and_then(Value::as_u64)
    {
        *write = (*write).max(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(model: &str, input: u64, output: u64) -> UsageRecord {
        UsageRecord {
            at: crate::store::now_rfc3339(),
            requested_model: model.into(),
            status: 200,
            input_tokens: input,
            output_tokens: output,
            ..Default::default()
        }
    }

    #[test]
    fn summary_aggregates() {
        let records = vec![record("a", 100, 10), record("a", 50, 5), record("b", 0, 1)];
        let s = summary(&records);
        assert_eq!(s["requests"], 3);
        assert_eq!(s["input_tokens"], 150);
        assert_eq!(s["output_tokens"], 16);
        assert_eq!(s["by_model"]["a"], 2);
    }

    #[test]
    fn jsonl_roundtrip() {
        let path =
            std::env::temp_dir().join(format!("passerelle-usage-{}.jsonl", uuid::Uuid::new_v4()));
        append(&path, &record("x", 3, 4)).unwrap();
        let out = read(&path, 10).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].output_tokens, 4);
        clear(&path).unwrap();
    }
}

#[cfg(test)]
mod tap_tests {
    use super::*;
    use axum::http::HeaderValue;

    #[tokio::test]
    async fn tap_records_sse_usage_without_changing_bytes() {
        let path = std::env::temp_dir().join(format!(
            "passerelle-usage-tap-{}.jsonl",
            uuid::Uuid::new_v4()
        ));
        let sse = concat!(
            "event: message_start\n",
            "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":100,\"output_tokens\":0,\"cache_read_input_tokens\":40,\"cache_creation_input_tokens\":5}}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\n",
            "event: message_delta\n",
            "data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":7}}\n\n"
        );
        let mut response = Response::new(Body::from(sse));
        response.headers_mut().insert(
            axum::http::header::CONTENT_TYPE,
            HeaderValue::from_static("text/event-stream"),
        );
        let meta = Meta {
            session: Some("s".into()),
            agent: None,
            class: Some(crate::config::RequestClass::Auxiliary),
            requested_model: "claude-haiku-4-5".into(),
            routed_model: "free/model".into(),
            host_id: "or-1".into(),
            tier: Some("haiku".into()),
            row: None,
            effort: None,
            fallback_from: None,
            quota_status: None,
            pricing: None,
            started: Instant::now(),
        };
        let tapped = tap_response(response, meta, &path);
        let body = axum::body::to_bytes(tapped.into_body(), 1 << 20)
            .await
            .unwrap();
        assert_eq!(&body[..], sse.as_bytes());
        let records = read(&path, 10).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].input_tokens, 100);
        assert_eq!(records[0].output_tokens, 7);
        assert_eq!(records[0].cache_read_tokens, 40);
        assert_eq!(records[0].cache_write_tokens, 5);
        clear(&path).unwrap();
    }

    #[tokio::test]
    async fn tap_records_json_usage_without_changing_bytes() {
        let path = std::env::temp_dir().join(format!(
            "passerelle-usage-tap-{}.jsonl",
            uuid::Uuid::new_v4()
        ));
        let json = r#"{"type":"message","content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":12,"output_tokens":3,"cache_read_input_tokens":4}}"#;
        let mut response = Response::new(Body::from(json));
        response.headers_mut().insert(
            axum::http::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        let meta = Meta {
            session: None,
            agent: None,
            class: None,
            requested_model: "passerelle/claude-x".into(),
            routed_model: "gemini".into(),
            host_id: "ag-1".into(),
            tier: None,
            row: None,
            effort: None,
            fallback_from: None,
            quota_status: None,
            pricing: None,
            started: Instant::now(),
        };
        let tapped = tap_response(response, meta, &path);
        let body = axum::body::to_bytes(tapped.into_body(), 1 << 20)
            .await
            .unwrap();
        assert_eq!(&body[..], json.as_bytes());
        let records = read(&path, 10).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].input_tokens, 12);
        assert_eq!(records[0].output_tokens, 3);
        assert_eq!(records[0].cache_read_tokens, 4);
        clear(&path).unwrap();
    }
}
