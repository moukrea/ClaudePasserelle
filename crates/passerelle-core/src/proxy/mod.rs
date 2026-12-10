//! The local HTTP proxy.
//!
//! Native Anthropic traffic is forwarded byte-for-byte. Projected aliases
//! (`passerelle/claude-*`) are routed to their host; the first foreign adapter
//! is OpenRouter's Anthropic Messages endpoint, which lets us keep the body,
//! tools and cache markers intact.

use crate::hosts::{Host, HostKind};
use crate::state::{ProxyStatus, SharedState};
use anyhow::{Context, Result};
use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use url::Url;

const MAX_BODY: usize = 64 * 1024 * 1024;

const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

fn is_hop_by_hop(name: &HeaderName) -> bool {
    // The mod's own headers (`x-passerelle-*`) are for Claude Passerelle only.
    name.as_str().starts_with("x-passerelle-")
        || HOP_BY_HOP
            .iter()
            .any(|h| name.as_str().eq_ignore_ascii_case(h))
}

#[derive(Clone)]
struct Proxy {
    client: reqwest::Client,
    upstream: Url,
    listen: String,
    started: Instant,
    state: SharedState,
}

pub struct ProxyHandle {
    pub addr: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
}

impl ProxyHandle {
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub async fn stop(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for ProxyHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

pub async fn start(state: SharedState) -> Result<ProxyHandle> {
    let (listen, upstream, connect_timeout) = {
        let st = state.read().expect("state lock");
        (
            st.config.proxy.listen.clone(),
            st.config.proxy.native_upstream.clone(),
            st.config.routing.connect_timeout_secs,
        )
    };

    let upstream =
        Url::parse(&upstream).with_context(|| format!("invalid upstream {upstream:?}"))?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(connect_timeout.max(1)))
        // The cloudcode endpoint gates on the client fingerprint and answers
        // 403 to HTTP/2; the official CLI speaks HTTP/1.1.
        .http1_only()
        .build()
        .context("build HTTP client")?;

    let proxy = Arc::new(Proxy {
        client,
        upstream,
        listen: listen.clone(),
        started: Instant::now(),
        state: state.clone(),
    });

    let app = Router::new()
        .route("/passerelle/health", get(health))
        .fallback(any(handle))
        .with_state(proxy.clone());

    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .with_context(|| format!("bind {listen}"))?;
    let addr = listener.local_addr()?;
    let base_url = format!("http://{addr}");

    {
        let mut st = state.write().expect("state lock");
        st.proxy = ProxyStatus {
            running: true,
            listen: listen.clone(),
            base_url: base_url.clone(),
            upstream: proxy.upstream.to_string(),
            started_at: Some(crate::store::now_rfc3339()),
        };
    }

    let (tx, rx) = oneshot::channel::<()>();
    let state_for_end = state.clone();
    tokio::spawn(async move {
        let result = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = rx.await;
            })
            .await;
        if let Err(e) = result {
            tracing::error!("proxy server stopped: {e}");
        }
        if let Ok(mut st) = state_for_end.write() {
            st.proxy.running = false;
        }
    });

    Ok(ProxyHandle {
        addr,
        shutdown: Some(tx),
    })
}

async fn health(State(proxy): State<Arc<Proxy>>) -> impl IntoResponse {
    Json(json!({
        "ok": true,
        "version": crate::VERSION,
        "listen": proxy.listen,
        "upstream": proxy.upstream.to_string(),
        "uptime_secs": proxy.started.elapsed().as_secs(),
    }))
}

async fn handle(State(proxy): State<Arc<Proxy>>, req: Request) -> Response {
    let started = Instant::now();
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    // Read before the await: a borrow of the request is not Send.
    let (session, agent) = {
        let header = |name: &str| {
            req.headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .chars()
                .take(36)
                .collect::<String>()
        };
        (
            header("x-claude-code-session-id"),
            header("x-claude-code-agent-id"),
        )
    };
    let response = match route(proxy, req).await {
        Ok(response) => response,
        Err(e) => {
            tracing::warn!(%method, %path, %session, "proxy request failed: {e:#}");
            api_error(
                StatusCode::BAD_GATEWAY,
                format!("passerelle: upstream unreachable: {e}"),
            )
        }
    };
    log_answer(&method, &path, &session, &agent, started, response).await
}

/// One journal line per answer; an error answer carries its body, which says
/// what the provider (or Claude Passerelle) refused and why.
async fn log_answer(
    method: &axum::http::Method,
    path: &str,
    session: &str,
    agent: &str,
    started: Instant,
    response: Response,
) -> Response {
    let ms = started.elapsed().as_millis() as u64;
    let status = response.status().as_u16();
    let fallback = response
        .headers()
        .get("x-passerelle-fallback-from")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if status < 400 {
        if path != "/passerelle/health" {
            tracing::info!(target: "passerelle::proxy", %method, path, status, ms, session, agent, fallback, "answer");
        }
        return response;
    }
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, 256 * 1024).await.unwrap_or_default();
    tracing::warn!(
        target: "passerelle::proxy",
        %method,
        path,
        status,
        ms,
        session,
        agent,
        fallback,
        body = %crate::logs::clip(&String::from_utf8_lossy(&bytes)),
        "error answer"
    );
    Response::from_parts(parts, Body::from(bytes))
}

#[derive(Debug, Clone)]
struct Route {
    host_id: String,
    upstream_id: String,
    /// The model name Claude Code sees in the response.
    virtual_model: String,
    /// What refused just before, when the router fell back to this route.
    fallback_from: Option<String>,
}

enum RouteDecision {
    None,
    Route(Route),
    TooLong { estimated: u32, max: u32 },
}

async fn route(proxy: Arc<Proxy>, req: Request) -> Result<Response> {
    let (parts, body) = req.into_parts();
    let bytes = to_bytes(body, MAX_BODY)
        .await
        .map_err(|e| anyhow::anyhow!("read request body: {e}"))?;

    // Debug capture: with `routing.log_bodies`, every auxiliary request is
    // written to `<state>/bodies/` so a classifier can be recognised by its
    // actual payload instead of guessed from headers.
    if let Ok(st) = proxy.state.read() {
        if st.config.routing.log_bodies {
            let class = request_class(&parts.headers).as_str().to_string();
            if class == "auxiliary" {
                let dir = st.paths.state.join("bodies");
                let _ = std::fs::create_dir_all(&dir);
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let aux = parts
                    .headers
                    .get("x-claude-code-auxiliary-type")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("none");
                let path = dir.join(format!("{stamp}-{aux}.json"));
                let _ = std::fs::write(&path, &bytes);
            }
        }
    }

    // Only /v1/messages (and its count_tokens variant) can carry a Passerelle
    // alias or a tier mapping. Everything else is native and stays untouched.
    if parts.uri.path() == "/v1/messages" || parts.uri.path() == "/v1/messages/count_tokens" {
        if let Some(model) = request_model(&bytes) {
            let class = request_class(&parts.headers);
            let session = session_id(&parts.headers);

            // The main request is the model the user explicitly selected. It
            // is never tier-mapped; remember it so internal requests can use
            // its profile.
            if class == crate::config::RequestClass::Main {
                if let Ok(mut st) = proxy.state.write() {
                    st.note_main_model(session.as_deref(), &model);
                }
            }

            // A tier row resolves its own list and walks it, failures included.
            // It never goes through the single-alias path below: the row is
            // not one model.
            {
                let rows = proxy
                    .state
                    .read()
                    .expect("state lock")
                    .config
                    .tier_rows
                    .clone();
                if let Some((tier, mode)) = rows.row_for(&model) {
                    if parts.uri.path().ends_with("/count_tokens") {
                        return Ok(estimate_tokens(&model, &bytes));
                    }
                    return forward_tier_row(&proxy, parts, bytes, tier, mode).await;
                }
                // The session runs on a tier row: Claude Code's own Fable,
                // Opus, Sonnet and Haiku calls (subagents, compaction, titles)
                // go to Passerelle's row of that tier.
                if let Some((tier, mode)) =
                    internal_tier_row(&proxy, &rows, class, session.as_deref(), &model)
                {
                    if parts.uri.path().ends_with("/count_tokens") {
                        return Ok(estimate_tokens(&model, &bytes));
                    }
                    return forward_tier_row(&proxy, parts, bytes, tier, mode).await;
                }
            }

            let decision = if model.starts_with(crate::settings::claude::ALIAS_PREFIX) {
                match alias_route(&proxy.state, &model) {
                    Some(route) => RouteDecision::Route(route),
                    None => {
                        return Ok(api_error(
                            StatusCode::NOT_FOUND,
                            format!(
                            "Claude Passerelle model {model:?} is not available; refresh /model"
                        ),
                        ))
                    }
                }
            } else if class == crate::config::RequestClass::Main {
                // Explicit native selection: untouched.
                RouteDecision::None
            } else {
                tier_route(&proxy.state, &model, &parts.headers, &bytes)
            };

            match decision {
                RouteDecision::Route(route) => {
                    if parts.uri.path().ends_with("/count_tokens") {
                        return Ok(estimate_tokens(&route.virtual_model, &bytes));
                    }
                    return forward_route(&proxy, parts, bytes, route).await;
                }
                RouteDecision::TooLong { estimated, max } => {
                    return Ok(api_error(
                        StatusCode::BAD_REQUEST,
                        format!(
                            "prompt is too long: {estimated} tokens > {max} maximum. Reduce the conversation or choose a model with a larger context window."
                        ),
                    ));
                }
                RouteDecision::None => {}
            }
        }
    }

    forward_native(&proxy, parts, bytes, None).await
}

/// Serve a tier row: Claude first while its quota holds, then the session's
/// pin, then the ranked list. A candidate that refuses before the first byte
/// is paused and the next one tried, so Claude Code only sees an error when
/// the whole list has said no.
async fn forward_tier_row(
    proxy: &Proxy,
    parts: axum::http::request::Parts,
    bytes: Bytes,
    tier: crate::config::Tier,
    mode: crate::config::TierRowMode,
) -> Result<Response> {
    let row = crate::config::TierRowsSettings::alias(tier, mode);
    let session = session_id(&parts.headers).unwrap_or_default();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let effort = {
        let st = proxy.state.read().expect("state lock");
        crate::tiers::requested_effort(&body, &st.config.tier_rows.default_effort)
    };

    // Fallbacks the person wants to OK first, asked by the mod, which says
    // it is there and which kinds the person already allowed this session.
    let mut gate = ConfirmGate::from_headers(&parts.headers);
    // Only an agent loop's step waits (the mod asks from there): a title or a
    // compaction has no one to answer for it, and carries no tools.
    let agent_step = matches!(
        request_class(&parts.headers),
        crate::config::RequestClass::Main
            | crate::config::RequestClass::Subagent
            | crate::config::RequestClass::Workflow
    ) && body
        .get("tools")
        .and_then(Value::as_array)
        .is_some_and(|t| !t.is_empty());
    gate.present &= agent_step;
    // The list, minus what is paused or pinned-broken.
    let (native_model, candidates, ttl_ms, confirm, language) = {
        let st = proxy.state.read().expect("state lock");
        let rows = &st.config.tier_rows;
        let (owned, implied) = crate::control::owned_and_implied(&st);
        let handpicked = if mode == crate::config::TierRowMode::Handpicked {
            rows.handpicked.get(tier).cloned().unwrap_or_default()
        } else {
            Vec::new()
        };
        let policy = rows.order(tier);
        let ctx = crate::ranking::RowContext {
            hosts: &st.hosts,
            catalog: &st.catalog,
            owned: &owned,
            implied: &implied,
            allow_partial_plans: rows.allow_partial_plans,
            disabled: rows.disabled.get(tier).map(Vec::as_slice).unwrap_or(&[]),
        };
        let (_, candidates, _) =
            crate::ranking::candidates(&st.ranking, tier, &effort, policy, &handpicked, &ctx);
        // How long a pin on this tier stays meaningful: the shortest cache
        // lifetime among the models it can serve.
        let ttl_ms = candidates
            .iter()
            .filter_map(|c| {
                st.ranking
                    .cache_for(&c.provider_key, upstream_of(&c.key))
                    .and_then(|row| row.ttl_s)
            })
            .min()
            .unwrap_or(300)
            * 1000;
        let native = if rows.claude_first {
            st.ranking.snapshot.claude.get(tier.as_str()).cloned()
        } else {
            None
        };
        (
            native,
            candidates,
            ttl_ms,
            rows.confirm,
            st.config.app.language.clone(),
        )
    };

    // Which candidate refused just before the one that answers.
    let mut previous: Option<String> = None;

    // Claude first, while its quota holds.
    if let Some(native) = native_model {
        let now = crate::ranking::now_ms();
        let blocked = {
            let st = proxy.state.read().expect("state lock");
            // Two sources: a rejection the quota headers announced, and a
            // pause put by a refusal that carried no header at all (a bare
            // 429 is exactly that, and it must not be retried every turn).
            st.tiers
                .quota
                .blocked_until()
                .or_else(|| st.tiers.paused_until("anthropic", now).map(|p| p.until))
        };
        if blocked.is_none_or(|until| until <= now) {
            let attempt = forward_native_as(
                proxy,
                parts.clone(),
                bytes.clone(),
                native.clone(),
                Some(row.clone()),
            )
            .await;
            if let Err(error) = &attempt {
                tracing::warn!(row = %row, error = %format!("{error:#}"), "the native Claude attempt could not be sent; falling back to the list");
                record_attempt(
                    proxy,
                    &row,
                    "anthropic",
                    &effort,
                    502,
                    &format!("{error:#}"),
                );
                previous = Some("anthropic".to_string());
            }
            if let Ok(mut response) = attempt {
                if !needs_fallback(&mut response).await {
                    let mut st = proxy.state.write().expect("state lock");
                    if !session.is_empty() {
                        st.tiers.pin(&session, &row, "anthropic", &effort);
                        st.tiers.pin_level(&session, &row, Some(tier));
                        st.tiers.touch_pin(&session, &row);
                        st.save_pins();
                    }
                    return Ok(response);
                }
                // Claude refused. Log it and record it, so a row that never
                // serves Claude leaves a trace instead of failing in silence.
                let status = response.status().as_u16();
                let detail = response_detail(&mut response).await;
                tracing::warn!(
                    row = %row,
                    status,
                    detail = %detail,
                    "the native Claude attempt failed; falling back to the list"
                );
                record_attempt(proxy, &row, "anthropic", &effort, status, &detail);
                // The request itself is wrong (400, 404, 413, 422): no other
                // model would take it either, and Claude is not to blame.
                // Claude Code gets the error as it came; nothing is paused.
                if matches!(
                    crate::tiers::Refusal::classify(status, None, &detail),
                    crate::tiers::Refusal::Request
                ) {
                    return Ok(response);
                }
                // A quota rejection pauses Claude until the quota says it is
                // back. A refusal with no quota header pauses it for a short
                // while, so the next turn does not pay the same round trip.
                pause_from_response(proxy, "anthropic", &mut response);
                if pause_absent(proxy, "anthropic") {
                    record_pause(
                        proxy,
                        "anthropic",
                        "",
                        crate::tiers::PauseReason::RateLimited,
                        60_000,
                        status,
                        &detail,
                    );
                }
                previous = Some("anthropic".to_string());
            }
        }
    }

    // The session's pin, when it still applies and still answers.
    let pinned = {
        let st = proxy.state.read().expect("state lock");
        if session.is_empty() {
            None
        } else {
            st.tiers
                .pinned(&session, &row, &effort, ttl_ms)
                .map(str::to_string)
        }
    };
    // The native attempt came first, above; these are catalog models only.
    let mut order: Vec<crate::ranking::Candidate> = Vec::new();
    if let Some(pinned) = pinned {
        if let Some(position) = candidates.iter().position(|c| c.key == pinned) {
            let mut pinned_candidate = candidates[position].clone();
            pinned_candidate.key = pinned;
            order.push(pinned_candidate);
        }
    }
    for candidate in candidates {
        if order.iter().any(|choice| choice.key == candidate.key) {
            continue;
        }
        // Paused candidates are skipped without being tried.
        let paused = {
            let st = proxy.state.read().expect("state lock");
            st.tiers
                .paused_until(&candidate.key, crate::ranking::now_ms())
                .is_some()
        };
        if paused {
            continue;
        }
        order.push(candidate);
    }

    let mut last_error: Option<Response> = None;
    for candidate in order {
        let key = candidate.key.clone();
        let Some((host_id, upstream_id)) = candidate.key.split_once('/') else {
            continue;
        };
        let level = {
            let st = proxy.state.read().expect("state lock");
            candidate.score.and_then(|s| st.ranking.level(s, &effort))
        };
        let fit = crate::config::Fit::of(tier, level);
        if gate.present && confirm.asks(fit) && !gate.allows(fit) {
            let blocked = {
                let st = proxy.state.read().expect("state lock");
                st.tiers.quota.blocked_until()
            };
            let ask = ConfirmAsk {
                tier,
                row: &row,
                fit,
                level,
                label: &candidate.label,
                host: &candidate.host_label,
                key: &key,
                resets_at: blocked,
                after: previous.as_deref(),
                language: &language,
            };
            tracing::info!(row = %row, candidate = %key, fit = fit.as_str(), declined = gate.declined, "tier fallback waits for the person's OK");
            return Ok(confirm_response(&body, &ask, gate.declined));
        }
        let route = Route {
            host_id: host_id.to_string(),
            upstream_id: upstream_id.to_string(),
            virtual_model: row.clone(),
            fallback_from: previous.clone(),
        };
        let response = forward_route(proxy, parts.clone(), bytes.clone(), route).await;
        let Ok(mut response) = response else {
            continue;
        };
        if !needs_fallback(&mut response).await {
            let mut st = proxy.state.write().expect("state lock");
            st.tiers.answered(&key);
            if !session.is_empty() {
                st.tiers.pin(&session, &row, &key, &effort);
                st.tiers.pin_level(&session, &row, level);
                st.save_pins();
            }
            drop(st);
            // A fallback is worth seeing: which candidate refused before this
            // one answered.
            if let Some(previous) = previous.as_deref() {
                if let Ok(value) = axum::http::HeaderValue::from_str(previous) {
                    response
                        .headers_mut()
                        .insert("x-passerelle-fallback-from", value);
                }
                tracing::info!(row = %row, served = %key, after = %previous, "tier row fell back");
            }
            return Ok(response);
        }
        // It refused: pause it for as long as it asked, and try the next.
        pause_from_response(proxy, &key, &mut response);
        previous = Some(key);
        last_error = Some(response);
    }

    Ok(last_error.unwrap_or_else(|| {
        api_error(
            StatusCode::BAD_GATEWAY,
            format!("Claude Passerelle: no model left for {row}; every candidate refused"),
        )
    }))
}

/// What the mod says on a model request: that it is there to ask the person,
/// which kinds of fallback the person allowed this session, and whether the
/// person just said no.
struct ConfirmGate {
    present: bool,
    allowed: Vec<String>,
    declined: bool,
}

impl ConfirmGate {
    fn from_headers(headers: &HeaderMap) -> ConfirmGate {
        let text = |name: &str| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .unwrap_or("")
                .to_string()
        };
        ConfirmGate {
            present: !text("x-passerelle-mod").is_empty(),
            allowed: text("x-passerelle-allow")
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            declined: !text("x-passerelle-decline").is_empty(),
        }
    }

    fn allows(&self, fit: crate::config::Fit) -> bool {
        self.allowed.iter().any(|a| a == fit.as_str() || a == "all")
    }
}

/// The fallback a tier row waits on, for the mod's question.
struct ConfirmAsk<'a> {
    tier: crate::config::Tier,
    row: &'a str,
    fit: crate::config::Fit,
    level: Option<crate::config::Tier>,
    label: &'a str,
    host: &'a str,
    key: &'a str,
    resets_at: Option<u64>,
    after: Option<&'a str>,
    language: &'a str,
}

/// The marker the mod looks for at the start of an answer.
const CONFIRM_MARK: &str = "\u{27e6}passerelle:confirm\u{27e7}";
const CONFIRM_END: &str = "\u{27e6}/passerelle\u{27e7}";

/// An answer that holds the fallback back: the mod reads the marker, asks the
/// person and sends the request again; without it, the sentence explains.
/// After a no, the sentence alone: the turn ends there.
fn confirm_response(body: &Value, ask: &ConfirmAsk<'_>, declined: bool) -> Response {
    let french = ask.language.starts_with("fr");
    let level = ask.level.map(|t| t.label()).unwrap_or("");
    let what = match (ask.fit, french) {
        (crate::config::Fit::Equivalent, false) => format!(
            "{} ({}), a third-party model of the same level",
            ask.label, ask.host
        ),
        (crate::config::Fit::Equivalent, true) => format!(
            "{} ({}), un modèle tiers du même niveau",
            ask.label, ask.host
        ),
        (crate::config::Fit::Below, false) => format!(
            "{} ({}), at {} level, below the tier",
            ask.label, ask.host, level
        ),
        (crate::config::Fit::Below, true) => format!(
            "{} ({}), niveau {}, en dessous du tier",
            ask.label, ask.host, level
        ),
        (crate::config::Fit::Out, false) => {
            format!("{} ({}), below every tier", ask.label, ask.host)
        }
        (crate::config::Fit::Out, true) => {
            format!("{} ({}), en dessous de tous les tiers", ask.label, ask.host)
        }
    };
    let sentence = match (declined, french) {
        (false, false) => format!("Claude Passerelle: the {} tier would go on with {}. It waits for your OK (Claude Passerelle mod).", ask.tier.label(), what),
        (false, true) => format!("Claude Passerelle : le tier {} continuerait avec {}. Il attend ton accord (mod Claude Passerelle).", ask.tier.label(), what),
        (true, false) => format!("Claude Passerelle: stopped, as you asked, instead of going on with {}. Pick another model in /model, or try again later.", what),
        (true, true) => format!("Claude Passerelle : arrêté comme demandé, au lieu de continuer avec {}. Choisis un autre modèle dans /model, ou réessaie plus tard.", what),
    };
    let text = if declined {
        sentence
    } else {
        let data = serde_json::json!({
            "tier": ask.tier.as_str(),
            "row": ask.row,
            "fit": ask.fit.as_str(),
            "level": ask.level.map(|t| t.as_str()).unwrap_or("none"),
            "label": ask.label,
            "host": ask.host,
            "key": ask.key,
            "resets_at": ask.resets_at,
            "after": ask.after,
            "language": if french { "fr" } else { "en" },
        });
        format!("{CONFIRM_MARK}{data}{CONFIRM_END}\n\n{sentence}")
    };
    synthetic_message(body, ask.row, &text)
}

/// A complete assistant answer made here, streamed when the request streams.
fn synthetic_message(body: &Value, model: &str, text: &str) -> Response {
    let stream = body.get("stream").and_then(Value::as_bool).unwrap_or(false);
    let id = format!("msg_passerelle_{}", crate::ranking::now_ms());
    if !stream {
        let message = serde_json::json!({
            "id": id, "type": "message", "role": "assistant", "model": model,
            "content": [{"type": "text", "text": text}],
            "stop_reason": "end_turn", "stop_sequence": null,
            "usage": {"input_tokens": 0, "output_tokens": 1},
        });
        return (StatusCode::OK, axum::Json(message)).into_response();
    }
    let events = [
        (
            "message_start",
            serde_json::json!({"type": "message_start", "message": {
            "id": id, "type": "message", "role": "assistant", "model": model, "content": [],
            "stop_reason": null, "stop_sequence": null, "usage": {"input_tokens": 0, "output_tokens": 0}}}),
        ),
        (
            "content_block_start",
            serde_json::json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
        ),
        (
            "content_block_delta",
            serde_json::json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}}),
        ),
        (
            "content_block_stop",
            serde_json::json!({"type": "content_block_stop", "index": 0}),
        ),
        (
            "message_delta",
            serde_json::json!({"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": null}, "usage": {"output_tokens": 1}}),
        ),
        ("message_stop", serde_json::json!({"type": "message_stop"})),
    ];
    let sse: String = events
        .iter()
        .map(|(name, data)| format!("event: {name}\ndata: {data}\n\n"))
        .collect();
    let mut response = (StatusCode::OK, sse).into_response();
    response.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    response
}

/// The effort a forwarded request carries, for the usage record. Cheap to
/// compute and only for the log: the router already read it.
fn header_effort(bytes: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    Some(crate::tiers::requested_effort(&value, "high"))
}

/// The upstream id inside a catalog key.
fn upstream_of(key: &str) -> &str {
    key.split_once('/')
        .map(|(_, upstream)| upstream)
        .unwrap_or(key)
}

/// Does this response have to be replaced by the next candidate? A non-success
/// status always does; a success that carries an `error` event before any real
/// one does too, which is how an upstream reports a refusal inside a 200.
async fn needs_fallback(response: &mut Response) -> bool {
    if !response.status().is_success() {
        return true;
    }
    let is_sse = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/event-stream"));
    if !is_sse {
        return false;
    }
    // Read the opening of the stream and put it back. An upstream can answer
    // 200 and then begin with an `error` event, which is a refusal all the
    // same: that is the "malformed response (HTTP 200)" Claude Code reports.
    let body = std::mem::replace(response.body_mut(), Body::empty());
    let mut stream = body.into_data_stream();
    let mut head = bytes::BytesMut::new();
    let header = response.headers().clone();
    while head.len() < 4096 {
        match stream.next().await {
            Some(Ok(chunk)) => head.extend_from_slice(&chunk),
            Some(Err(_)) => {
                *response.body_mut() = Body::from_stream(stream);
                return true;
            }
            None => break,
        }
        // Enough to see the first event's name and its `type`.
        if head.windows(2).any(|w| w == b"\n\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&head);
    let failed = text.contains("\"type\":\"error\"") || text.starts_with("event: error");
    // Rebuild the body with what was read in front of the rest of the stream.
    let replay = futures_util::stream::once(async move { Ok(head.freeze()) }).chain(stream);
    *response.body_mut() = Body::from_stream(replay);
    *response.headers_mut() = header;
    failed
}

/// Does this candidate have no pause right now?
fn pause_absent(proxy: &Proxy, key: &str) -> bool {
    let st = proxy.state.read().expect("state lock");
    st.tiers
        .paused_until(key, crate::ranking::now_ms())
        .is_none()
}

/// Put a pause on a candidate, and persist it.
fn record_pause(
    proxy: &Proxy,
    key: &str,
    host_id: &str,
    reason: crate::tiers::PauseReason,
    duration_ms: u64,
    status: u16,
    detail: &str,
) {
    let now = crate::ranking::now_ms();
    let mut st = proxy.state.write().expect("state lock");
    st.tiers.pause(crate::tiers::Pause {
        key: key.to_string(),
        host_id: host_id.to_string(),
        until: now + duration_ms,
        reason,
        since: now,
        last_error: Some(format!("HTTP {status}: {detail}")),
        reset_known: false,
    });
    st.save_pauses();
}

/// The first bytes of a failed response, for the log and the usage record. The
/// body is put back so the caller can still pass it on untouched.
async fn response_detail(response: &mut Response) -> String {
    let body = std::mem::replace(response.body_mut(), Body::empty());
    let bytes = axum::body::to_bytes(body, 8192).await.unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes).trim().to_string();
    *response.body_mut() = Body::from(bytes);
    if text.chars().count() > 300 {
        text.chars().take(300).collect::<String>() + "…"
    } else {
        text
    }
}

/// Write one usage record for a refused attempt. The winning candidate writes
/// its own through the usual tap; this one exists so a failed native attempt
/// leaves a trace like any other.
fn record_attempt(proxy: &Proxy, row: &str, key: &str, effort: &str, status: u16, detail: &str) {
    let path = proxy.state.read().expect("state lock").paths.usage_file();
    let record = crate::usage::UsageRecord {
        at: crate::store::now_rfc3339(),
        row: Some(row.to_string()),
        effort: Some(effort.to_string()),
        requested_model: row.to_string(),
        routed_model: Some(key.to_string()),
        host_id: Some(
            key.split_once('/')
                .map(|(h, _)| h.to_string())
                .unwrap_or_else(|| "anthropic".into()),
        ),
        status,
        error: Some(format!("HTTP {status}: {detail}")),
        ..Default::default()
    };
    let _ = crate::usage::append(&path, &record);
}

/// Read the refusal of a failed candidate and pause it accordingly.
fn pause_from_response(proxy: &Proxy, key: &str, response: &mut Response) {
    let status = response.status().as_u16();
    let retry = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok());
    let refusal = crate::tiers::Refusal::classify(status, retry, "");
    let Some(reason) = refusal.reason() else {
        return;
    };
    let Some(duration) = refusal.pause_ms(retry) else {
        return;
    };
    let now = crate::ranking::now_ms();
    let mut st = proxy.state.write().expect("state lock");
    st.tiers.pause(crate::tiers::Pause {
        key: key.to_string(),
        host_id: key
            .split_once('/')
            .map(|(h, _)| h.to_string())
            .unwrap_or_default(),
        until: now + duration,
        reason,
        since: now,
        last_error: Some(format!("HTTP {status}")),
        reset_known: retry.is_some(),
    });
    st.save_pauses();
}

/// Send a request to the native Claude API under a given model id.
async fn forward_native_as(
    proxy: &Proxy,
    parts: axum::http::request::Parts,
    bytes: Bytes,
    model: String,
    row: Option<String>,
) -> Result<Response> {
    let mut body: Value = serde_json::from_slice(&bytes)
        .map_err(|e| anyhow::anyhow!("invalid Anthropic JSON request: {e}"))?;
    drop_unfit_advisor(&mut body, &model);
    if let Some(object) = body.as_object_mut() {
        object.insert("model".into(), Value::String(model));
    }
    let bytes = Bytes::from(serde_json::to_vec(&body)?);
    forward_native(proxy, parts, bytes, row).await
}

/// Claude's strength order, for the advisor rule.
fn claude_rank(model: &str) -> Option<u8> {
    let m = model.to_ascii_lowercase();
    [
        ("haiku", 1),
        ("sonnet", 2),
        ("opus", 3),
        ("fable", 4),
        ("mythos", 5),
    ]
    .iter()
    .find(|(name, _)| m.contains(name))
    .map(|(_, rank)| *rank)
}

/// Claude Code does not know which Claude model a tier row will be, so it
/// may attach its advisor tool with a model the API refuses as an advisor
/// for the one the row picked (Opus advising Fable: HTTP 400). Claude Code
/// itself sends no advisor then: drop it the same way.
fn drop_unfit_advisor(body: &mut Value, model: &str) {
    let Some(executor) = claude_rank(model) else {
        return;
    };
    let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) else {
        return;
    };
    tools.retain(|tool| {
        let is_advisor = tool
            .get("type")
            .and_then(Value::as_str)
            .is_some_and(|t| t.starts_with("advisor"))
            || tool.get("name").and_then(Value::as_str) == Some("advisor");
        let advisor = tool
            .get("model")
            .and_then(Value::as_str)
            .and_then(claude_rank);
        !(is_advisor && advisor.is_some_and(|a| a <= executor))
    });
}

fn request_model(bytes: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    value
        .get("model")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn alias_route(state: &SharedState, alias: &str) -> Option<Route> {
    let st = state.read().expect("state lock");
    let target = st.resolve_alias(alias)?;
    Some(Route {
        host_id: target.host_id.clone(),
        upstream_id: target.upstream_id.clone(),
        virtual_model: alias.to_string(),
        fallback_from: None,
    })
}

fn tier_route(
    state: &SharedState,
    model: &str,
    headers: &HeaderMap,
    bytes: &[u8],
) -> RouteDecision {
    use crate::config::{RequestClass, TierMode};

    let Some(tier) = classify_tier(model) else {
        return RouteDecision::None;
    };
    let class = request_class(headers);
    // Only internal requests are tier-mapped. A main request is an explicit
    // model choice and stays untouched.
    if class == RequestClass::Main {
        return RouteDecision::None;
    }

    let st = state.read().expect("state lock");
    let session = session_id(headers);
    let main = st.main_model_for(session.as_deref());
    let follow_main_default = main
        .as_deref()
        .map(|main| st.main_is_foreign_non_anthropic(main))
        .unwrap_or(false);
    let Some(rule) = st
        .config
        .tier_for_with_default(main.as_deref(), tier, follow_main_default)
    else {
        // No profile yet: native fallback. The GUI sees the pending profile
        // in `state.pending_profiles` and can ask the user.
        return RouteDecision::None;
    };
    if !rule.enabled || rule.mode == TierMode::Native || !rule.classes.contains(&class) {
        return RouteDecision::None;
    }

    if rule.mode == TierMode::FollowMain {
        let Some(main) = main.as_deref() else {
            return RouteDecision::None;
        };
        let Some(target) = st.resolve_alias(main) else {
            return RouteDecision::None;
        };
        return RouteDecision::Route(Route {
            host_id: target.host_id.clone(),
            upstream_id: target.upstream_id.clone(),
            virtual_model: model.to_string(),
            fallback_from: None,
        });
    }

    let Some(target) = rule.target.as_deref() else {
        return RouteDecision::None;
    };
    let Some((host_id, upstream_id)) = target.split_once('/') else {
        return RouteDecision::None;
    };
    if st.hosts.get(host_id).is_none() {
        return RouteDecision::None;
    }

    if rule.context_guard {
        if let Some(catalog_model) = st.catalog.find(target) {
            let estimated = ((bytes.len() as u64) / 4).max(1) as u32;
            let max = rule.max_input_tokens.unwrap_or_else(|| {
                catalog_model
                    .context
                    .saturating_sub(8192 + catalog_model.context / 20)
            });
            if estimated > max {
                return RouteDecision::TooLong { estimated, max };
            }
        }
    }

    RouteDecision::Route(Route {
        host_id: host_id.to_string(),
        upstream_id: upstream_id.to_string(),
        virtual_model: model.to_string(),
        fallback_from: None,
    })
}

fn session_id(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-claude-code-session-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= 256)
        .map(str::to_string)
}

/// The tier row an internal request of Claude Code goes to when the session's
/// main model is itself a tier row: the same mode on the request's tier, or
/// that tier's `(auto)` row. The auto-mode classifier, pinned to native Haiku,
/// stays native: Claude Code sends it as `auxiliary`, like session titles, so
/// both stay on Claude.
fn internal_tier_row(
    proxy: &Proxy,
    rows: &crate::config::TierRowsSettings,
    class: crate::config::RequestClass,
    session: Option<&str>,
    model: &str,
) -> Option<(crate::config::Tier, crate::config::TierRowMode)> {
    use crate::config::{RequestClass, TierRowMode};
    if class == RequestClass::Main || !rows.enabled {
        return None;
    }
    let tier = classify_tier(model)?;
    let st = proxy.state.read().expect("state lock");
    if class == RequestClass::Auxiliary
        && st.config.safety.auto_mode_native
        && model.starts_with(crate::settings::claude::AUTO_MODE_NATIVE_MODEL)
    {
        return None;
    }
    let main = st.main_model_for(session)?;
    let (_, main_mode) = rows.row_for(&main)?;
    let available: Vec<_> = rows.rows();
    [main_mode, TierRowMode::Auto]
        .into_iter()
        .find(|mode| available.contains(&(tier, *mode)))
        .map(|mode| (tier, mode))
}

fn request_class(headers: &HeaderMap) -> crate::config::RequestClass {
    use crate::config::RequestClass;
    if let Some(value) = headers
        .get("x-claude-code-request-class")
        .and_then(|v| v.to_str().ok())
    {
        if let Some(class) = RequestClass::parse(value) {
            return class;
        }
    }
    if headers.contains_key("x-claude-code-compaction") {
        return RequestClass::Compaction;
    }
    if headers.contains_key("x-claude-code-agent-id") {
        return RequestClass::Subagent;
    }
    RequestClass::Main
}

fn classify_tier(model: &str) -> Option<crate::config::Tier> {
    use crate::config::Tier;
    let mut lower = model.trim().to_ascii_lowercase();
    if let Some(stripped) = lower.strip_suffix("[1m]") {
        lower = stripped.to_string();
    }
    let exact = lower
        .rsplit('/')
        .next()
        .unwrap_or(&lower)
        .split('@')
        .next()
        .unwrap_or(&lower)
        .to_string();
    match exact.as_str() {
        "haiku" => return Some(Tier::Haiku),
        "sonnet" => return Some(Tier::Sonnet),
        "opus" | "opusplan" | "best" => return Some(Tier::Opus),
        "fable" => return Some(Tier::Fable),
        "mythos" => return Some(Tier::Mythos),
        _ => {}
    }
    let checks = [
        ("haiku", Tier::Haiku),
        ("sonnet", Tier::Sonnet),
        ("opus", Tier::Opus),
        ("fable", Tier::Fable),
        ("mythos", Tier::Mythos),
    ];
    // Modern IDs are `claude-haiku-…`; older/internal IDs can be
    // `claude-3-5-haiku-…`, so require the `claude` token and the family word.
    if lower.contains("claude") {
        for (needle, tier) in checks {
            if lower.contains(needle) {
                return Some(tier);
            }
        }
    }
    None
}

fn estimate_tokens(model: &str, bytes: &[u8]) -> Response {
    // Claude Code only needs a useful estimate for context tracking. The
    // foreign providers have their own tokenizers; chars/4 is the documented
    // fallback Claude Code uses when the endpoint is absent.
    let chars = bytes.len() as u64;
    Json(json!({
        "input_tokens": (chars / 4).max(1),
        "model": model,
    }))
    .into_response()
}

/// `row`: the tier row this native request serves, for the usage record.
async fn forward_native(
    proxy: &Proxy,
    parts: axum::http::request::Parts,
    bytes: Bytes,
    row: Option<String>,
) -> Result<Response> {
    let native_model = if parts.uri.path() == "/v1/messages" {
        request_model(&bytes)
    } else {
        None
    };
    let (tap, usage_path) = {
        let st = proxy.state.read().expect("state lock");
        (st.config.proxy.usage_tap_native, st.paths.usage_file())
    };
    let mut url = proxy.upstream.clone();
    url.set_path(parts.uri.path());
    url.set_query(parts.uri.query());

    let mut builder = proxy.client.request(parts.method.clone(), url).body(bytes);

    for (name, value) in parts.headers.iter() {
        if name == "host" || is_hop_by_hop(name) {
            continue;
        }
        // The body may have been rewritten (a tier row renames the model):
        // the client sets the length of what it actually sends.
        if name == axum::http::header::CONTENT_LENGTH {
            continue;
        }
        // The usage tap parses SSE; ask for identity so it sees plain events.
        if tap && parts.uri.path() == "/v1/messages" && name == "accept-encoding" {
            continue;
        }
        builder = builder.header(name, value);
    }

    let sent_at = crate::ranking::now_ms();
    let upstream = builder.send().await.context("send upstream request")?;
    let status = upstream.status();
    let headers = upstream.headers().clone();
    // The quota headers describe the whole account, whatever model answered,
    // and must be read before the response is handed on.
    if parts.uri.path() == "/v1/messages" {
        let mut refused = false;
        if let Ok(mut st) = proxy.state.write() {
            if st.tiers.quota.observe(&headers) {
                refused = crate::bascule::is_refusal(status.as_u16(), &st.tiers.quota);
                let snapshot = st.tiers.quota.clone();
                let path = st.paths.quota_file();
                drop(st);
                let _ = crate::store::write_json(&path, &snapshot);
            }
        }
        // Claude Bascule moves Claude Code to another account; the refusal
        // itself still goes back to Claude Code as it came.
        if refused {
            crate::bascule::report(proxy.state.clone(), sent_at);
        }
    }
    let stream = upstream.bytes_stream();

    let mut out = Response::new(Body::from_stream(stream));
    *out.status_mut() = status;
    let out_headers = out.headers_mut();
    for (name, value) in headers.iter() {
        if is_hop_by_hop(name) {
            continue;
        }
        out_headers.insert(name.clone(), value.clone());
    }
    if tap {
        if let Some(model) = native_model {
            let tier = classify_tier(&model).map(|t| t.as_str().to_string());
            let mut meta = crate::usage::from_headers(
                &parts.headers,
                row.clone().unwrap_or_else(|| model.clone()),
                model,
                "anthropic".into(),
                tier,
                None,
            );
            meta.row = row;
            meta.quota_status = headers
                .get("anthropic-ratelimit-unified-status")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            return Ok(crate::usage::tap_response(out, meta, &usage_path));
        }
    }
    Ok(out)
}

async fn forward_route(
    proxy: &Proxy,
    parts: axum::http::request::Parts,
    bytes: Bytes,
    route: Route,
) -> Result<Response> {
    let (mut host, key) = {
        let st = proxy.state.read().expect("state lock");
        let Some(host) = st.hosts.get(&route.host_id).cloned() else {
            return Ok(api_error(
                StatusCode::BAD_GATEWAY,
                format!(
                    "Claude Passerelle host {:?} is not configured",
                    route.host_id
                ),
            ));
        };
        let key = st.vault.get(&host.secret_key()).map(str::to_string);
        (host, key)
    };

    // Copilot's free models are served to the short-lived Copilot token, not
    // to a plain GitHub token. Refresh it on demand; the GitHub token is
    // long-lived, so this needs no user interaction.
    let key = if host.kind == HostKind::Copilot && host.auth == "oauth" {
        let stored = {
            let st = proxy.state.read().expect("state lock");
            st.vault
                .get(&format!("host:{}:oauth", route.host_id))
                .map(str::to_string)
        };
        let Some(raw) = stored else {
            return Ok(api_error(
                StatusCode::BAD_GATEWAY,
                "Claude Passerelle: Copilot host is not signed in; run `passerelle auth copilot`",
            ));
        };
        let tokens: crate::oauth::copilot::CopilotTokens = match serde_json::from_str(&raw) {
            Ok(tokens) => tokens,
            Err(e) => {
                return Ok(api_error(
                    StatusCode::BAD_GATEWAY,
                    format!("Claude Passerelle: stored Copilot tokens are invalid: {e:#}"),
                ))
            }
        };
        match crate::oauth::copilot::ensure_fresh(&proxy.client, &tokens).await {
            Ok(fresh) => {
                if let Some(api_base) = fresh.api_base.as_deref() {
                    if host
                        .base_url
                        .as_deref()
                        .is_none_or(|u| u == "https://api.githubcopilot.com")
                    {
                        host.base_url = Some(api_base.to_string());
                    }
                }
                if fresh.copilot_token != tokens.copilot_token || fresh.api_base != tokens.api_base
                {
                    if let Ok(mut st) = proxy.state.write() {
                        st.vault.set(
                            format!("host:{}:oauth", route.host_id),
                            serde_json::to_string(&fresh).unwrap_or_default(),
                        );
                        let _ = st.vault.save(&st.paths.vault_file());
                        if let Some(api_base) = fresh.api_base.as_deref() {
                            if let Some(h) = st.hosts.get_mut(&route.host_id) {
                                if h.base_url
                                    .as_deref()
                                    .is_none_or(|u| u == "https://api.githubcopilot.com")
                                {
                                    h.base_url = Some(api_base.to_string());
                                    let _ = st.hosts.save(&st.paths.hosts_file());
                                }
                            }
                        }
                    }
                }
                Some(fresh.copilot_token)
            }
            Err(e) => {
                return Ok(api_error(
                    StatusCode::BAD_GATEWAY,
                    format!("Claude Passerelle: Copilot token refresh failed: {e:#}"),
                ))
            }
        }
    } else if host.kind == HostKind::Mistral && host.auth == "oauth" {
        let stored = {
            let st = proxy.state.read().expect("state lock");
            st.vault
                .get(&format!("host:{}:oauth", route.host_id))
                .map(str::to_string)
        };
        let Some(raw) = stored else {
            return Ok(api_error(
                StatusCode::BAD_GATEWAY,
                "Claude Passerelle: Mistral Vibe host is not signed in; add it again from its CLI",
            ));
        };
        let tokens: crate::oauth::mistral::VibeTokens = match serde_json::from_str(&raw) {
            Ok(tokens) => tokens,
            Err(e) => {
                return Ok(api_error(
                    StatusCode::BAD_GATEWAY,
                    format!("Claude Passerelle: stored Mistral Vibe tokens are invalid: {e:#}"),
                ))
            }
        };
        match crate::oauth::mistral::ensure_fresh(&proxy.client, &tokens).await {
            Ok(fresh) => {
                if fresh.access_token != tokens.access_token
                    || fresh.refresh_token != tokens.refresh_token
                    || fresh.expires_at != tokens.expires_at
                {
                    if let Ok(mut st) = proxy.state.write() {
                        st.vault.set(
                            format!("host:{}:oauth", route.host_id),
                            serde_json::to_string(&fresh)?,
                        );
                        let _ = st.vault.save(&st.paths.vault_file());
                    }
                }
                Some(fresh.access_token)
            }
            Err(e) => {
                return Ok(api_error(
                    StatusCode::BAD_GATEWAY,
                    format!("Claude Passerelle: Mistral Vibe token refresh failed: {e:#}"),
                ))
            }
        }
    } else if host.kind == HostKind::OpenCode && host.auth == "oauth" {
        let stored = {
            let st = proxy.state.read().expect("state lock");
            st.vault
                .get(&format!("host:{}:oauth", route.host_id))
                .map(str::to_string)
        };
        let Some(raw) = stored else {
            return Ok(api_error(
                StatusCode::BAD_GATEWAY,
                "Claude Passerelle: this OpenCode host has no account session; adopt it from the OpenCode CLI",
            ));
        };
        let tokens: crate::oauth::opencode::OpencodeTokens = match serde_json::from_str(&raw) {
            Ok(tokens) => tokens,
            Err(e) => {
                return Ok(api_error(
                    StatusCode::BAD_GATEWAY,
                    format!("Claude Passerelle: stored OpenCode tokens are invalid: {e:#}"),
                ))
            }
        };
        match crate::oauth::opencode::ensure_fresh(&proxy.client, &tokens).await {
            Ok(fresh) => {
                if fresh.access != tokens.access
                    || fresh.refresh != tokens.refresh
                    || fresh.expires != tokens.expires
                {
                    if let Ok(mut st) = proxy.state.write() {
                        st.vault.set(
                            format!("host:{}:oauth", route.host_id),
                            serde_json::to_string(&fresh)?,
                        );
                        let _ = st.vault.save(&st.paths.vault_file());
                    }
                }
                Some(fresh.access)
            }
            Err(e) => {
                return Ok(api_error(
                    StatusCode::BAD_GATEWAY,
                    format!("Claude Passerelle: OpenCode token refresh failed: {e:#}"),
                ))
            }
        }
    } else {
        key
    };

    let (pricing, supported_efforts, usage_path, vision, model_label) = {
        let st = proxy.state.read().expect("state lock");
        let key = format!("{}/{}", route.host_id, route.upstream_id);
        let model = st.catalog.find(&key);
        (
            model.map(|m| m.pricing.clone()),
            model.map(|m| m.efforts.clone()).unwrap_or_default(),
            st.paths.usage_file(),
            model.map(|m| m.vision),
            model
                .map(|m| m.label.clone())
                .unwrap_or_else(|| route.upstream_id.clone()),
        )
    };

    // Claude Code replays the whole branch on every request, so a screenshot
    // sent once keeps hitting all later turns. Text-only models cannot accept
    // images: OpenRouter answers 404 "No endpoints found that support image
    // input", which Claude Code reports as "the selected model may not exist".
    // Replace the blocks with a visible note and let the turn continue.
    let mut bytes = bytes;
    if vision == Some(false) {
        if let Ok(mut body) = serde_json::from_slice::<Value>(&bytes) {
            let removed = crate::providers::strip_images(&mut body, &model_label);
            if removed > 0 {
                tracing::warn!(
                    model = %route.upstream_id,
                    removed,
                    "replaced images the routed model cannot read"
                );
                bytes = Bytes::from(serde_json::to_vec(&body)?);
            }
        }
    }
    let tier = classify_tier(&route.virtual_model).map(|t| t.as_str().to_string());
    let mut meta = crate::usage::from_headers(
        &parts.headers,
        route.virtual_model.clone(),
        route.upstream_id.clone(),
        route.host_id.clone(),
        tier,
        pricing,
    );
    // A tier row is a routing decision worth recording: which row, at which
    // effort, and what refused just before.
    meta.row = Some(route.virtual_model.clone())
        .filter(|m| m.starts_with(crate::settings::claude::ALIAS_PREFIX));
    meta.effort = header_effort(&bytes);
    meta.fallback_from = route.fallback_from.clone();

    // Only ChatGPT OAuth uses the Codex token bundle. Every other OAuth host
    // (Grok, Copilot, Antigravity) has its own branch below; without this
    // guard a Gemini model on Antigravity was parsed as a ChatGPT token and
    // failed with "parse stored ChatGPT tokens".
    if host.auth == "oauth" && host.kind == HostKind::OpenAI {
        let token_json = {
            let st = proxy.state.read().expect("state lock");
            st.vault
                .get(&format!("host:{}:oauth", route.host_id))
                .map(str::to_string)
        };
        let Some(token_json) = token_json else {
            return Ok(api_error(
                StatusCode::BAD_GATEWAY,
                "Claude Passerelle: ChatGPT OAuth token missing; reconnect the host",
            ));
        };
        let tokens: crate::oauth::openai::OpenAITokens =
            serde_json::from_str(&token_json).context("parse stored ChatGPT tokens")?;
        let tokens = match crate::oauth::openai::ensure_fresh(&proxy.client, &tokens).await {
            Ok(fresh) => {
                if fresh.access_token != tokens.access_token {
                    if let Ok(mut st) = proxy.state.write() {
                        st.vault.set(
                            format!("host:{}:oauth", route.host_id),
                            serde_json::to_string(&fresh)?,
                        );
                        let _ = st.vault.save(&st.paths.vault_file());
                    }
                }
                fresh
            }
            Err(e) => {
                return Ok(api_error(
                    StatusCode::BAD_GATEWAY,
                    format!("Claude Passerelle: ChatGPT token refresh failed: {e:#}"),
                ))
            }
        };
        let response = crate::providers::openai_responses::forward(
            &proxy.client,
            &crate::providers::openai_responses::base_url(),
            &host.label,
            &tokens.access_token,
            tokens.account_id.as_deref(),
            &parts.headers,
            &[],
            bytes,
            &route.upstream_id,
            &route.virtual_model,
            &supported_efforts,
            true,
        )
        .await?;
        return Ok(crate::usage::tap_response(response, meta, &usage_path));
    }

    let response = match host.kind {
        HostKind::OpenRouter | HostKind::CustomAnthropic => {
            forward_anthropic_compatible(proxy, parts, bytes, &route, &host, key.as_deref()).await?
        }
        HostKind::OpenAI
        | HostKind::Mistral
        | HostKind::Ollama
        | HostKind::CustomOpenAI
        | HostKind::OpenCode
        | HostKind::Copilot
        | HostKind::CodeBuddy => {
            crate::providers::openai::forward(
                &proxy.client,
                &host,
                key.as_deref(),
                &parts.headers,
                bytes,
                &route.upstream_id,
                &route.virtual_model,
                &supported_efforts,
            )
            .await?
        }
        // Antigravity and the Gemini CLI speak Google's generateContent shape.
        HostKind::Antigravity | HostKind::GeminiCli => {
            let stored = {
                let st = proxy.state.read().expect("state lock");
                st.vault
                    .get(&format!("host:{}:oauth", route.host_id))
                    .map(str::to_string)
            };
            let credential = match crate::providers::antigravity::credential(
                &proxy.client,
                crate::providers::antigravity::client_for(host.kind),
                stored.as_deref(),
            )
            .await
            {
                Ok(credential) => credential,
                Err(e) => {
                    return Ok(api_error(
                        StatusCode::BAD_GATEWAY,
                        format!("Claude Passerelle: Google credential failed: {e:#}"),
                    ))
                }
            };
            // Persist the normalized bundle: a refreshed token (and, for the
            // Gemini CLI, the project discovered at import) must survive the
            // next request instead of being refreshed again. The bundle only
            // changes when a refresh happened, so leave the vault alone then.
            if stored.as_deref() != Some(credential.bundle.as_str()) {
                if let Ok(mut st) = proxy.state.write() {
                    st.vault.set(
                        format!("host:{}:oauth", route.host_id),
                        credential.bundle.clone(),
                    );
                    let _ = st.vault.save(&st.paths.vault_file());
                }
            }
            let response = crate::providers::antigravity::forward(
                &proxy.client,
                bytes,
                &route.upstream_id,
                &route.virtual_model,
                &supported_efforts,
                &host.base_url()?,
                &credential.access_token,
                &credential.project,
                &host.request_headers(),
            )
            .await?;
            return Ok(crate::usage::tap_response(response, meta, &usage_path));
        }
        // Grok Build speaks the Responses API behind its subscription proxy.
        HostKind::Grok => {
            let tokens = {
                let st = proxy.state.read().expect("state lock");
                st.vault
                    .get(&format!("host:{}:oauth", route.host_id))
                    .map(str::to_string)
            };
            let Some(raw) = tokens else {
                return Ok(api_error(
                    StatusCode::BAD_GATEWAY,
                    "Claude Passerelle: Grok host is not signed in; run `passerelle auth grok`",
                ));
            };
            let tokens: crate::oauth::grok::GrokTokens = match serde_json::from_str(&raw) {
                Ok(tokens) => tokens,
                Err(e) => {
                    return Ok(api_error(
                        StatusCode::BAD_GATEWAY,
                        format!("Claude Passerelle: stored Grok tokens are invalid: {e:#}"),
                    ))
                }
            };
            let fresh = match crate::oauth::grok::ensure_fresh(&proxy.client, &tokens).await {
                Ok(fresh) => fresh,
                Err(e) => {
                    return Ok(api_error(
                        StatusCode::BAD_GATEWAY,
                        format!("Claude Passerelle: Grok token refresh failed: {e:#}"),
                    ))
                }
            };
            // Persist whatever changed, including a first expiry: an unsaved
            // refresh would 401 on the next call and refresh again forever.
            if fresh.access_token != tokens.access_token
                || fresh.expires_at != tokens.expires_at
                || fresh.refresh_token != tokens.refresh_token
            {
                if let Ok(mut st) = proxy.state.write() {
                    st.vault.set(
                        format!("host:{}:oauth", route.host_id),
                        serde_json::to_string(&fresh).unwrap_or_default(),
                    );
                    let _ = st.vault.save(&st.paths.vault_file());
                }
            }
            // The proxy routes on this header, not on the body's model.
            let mut forward_headers = parts.headers.clone();
            if let Ok(value) = axum::http::HeaderValue::from_str(&route.upstream_id) {
                forward_headers.insert("x-grok-model-override", value);
            }
            let response = crate::providers::openai_responses::forward(
                &proxy.client,
                &host.base_url()?,
                &host.label,
                &fresh.access_token,
                None,
                &forward_headers,
                &host.request_headers(),
                bytes,
                &route.upstream_id,
                &route.virtual_model,
                &supported_efforts,
                false,
            )
            .await?;
            return Ok(crate::usage::tap_response(response, meta, &usage_path));
        }
        HostKind::AnthropicNative => api_error(
            StatusCode::BAD_GATEWAY,
            "Claude Passerelle: native Anthropic host cannot be a foreign target",
        ),
    };
    Ok(crate::usage::tap_response(response, meta, &usage_path))
}

async fn forward_anthropic_compatible(
    proxy: &Proxy,
    parts: axum::http::request::Parts,
    bytes: Bytes,
    target: &Route,
    host: &Host,
    key: Option<&str>,
) -> Result<Response> {
    if host.requires_key() && key.is_none() {
        return Ok(api_error(
            StatusCode::BAD_GATEWAY,
            format!("Claude Passerelle: host {} has no API key", host.label),
        ));
    }

    let mut body: Value = serde_json::from_slice(&bytes)
        .map_err(|e| anyhow::anyhow!("invalid JSON request body: {e}"))?;
    crate::providers::fold_midconversation_effort(&mut body);
    let object = body
        .as_object_mut()
        .context("Anthropic request body is not an object")?;
    object.insert("model".into(), json!(target.upstream_id));

    // OpenRouter uses session_id for sticky routing/cache affinity. Claude
    // Code already gives us a stable session id.
    if let Some(session) = parts
        .headers
        .get("x-claude-code-session-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= 256)
    {
        object.entry("session_id").or_insert_with(|| json!(session));
    }

    // Never leak Claude's account/device identity to a third party.
    let metadata_became_empty =
        if let Some(metadata) = object.get_mut("metadata").and_then(Value::as_object_mut) {
            metadata.remove("user_id");
            metadata.is_empty()
        } else {
            false
        };
    if metadata_became_empty {
        object.remove("metadata");
    }

    let mut upstream = send_foreign_anthropic(proxy, &parts.headers, &body, host, key).await?;
    let mut status = upstream.status();

    // An upstream 404 almost never means "this model does not exist": Passerelle
    // only routes models found in the catalog. OpenRouter uses 404 for "no
    // endpoint supports this input" and Claude Code turns every 404 into "the
    // selected model may not exist". Retry once without images when that is the
    // cause, then surface the real reason as a gateway error instead of blaming
    // the model picker.
    if status == reqwest::StatusCode::NOT_FOUND {
        let text = upstream.text().await.unwrap_or_default();
        let image_mismatch = crate::providers::has_images(&body) && mentions_image_input(&text);
        let removed = if image_mismatch {
            crate::providers::strip_images(&mut body, &target.upstream_id)
        } else {
            0
        };
        if removed == 0 {
            return Ok(api_error(
                StatusCode::BAD_GATEWAY,
                format!(
                    "{} could not serve {}: {}",
                    host.label,
                    target.upstream_id,
                    truncate(&text, 400)
                ),
            ));
        }
        tracing::warn!(
            model = %target.upstream_id,
            removed,
            "upstream rejected images; retrying without them"
        );
        upstream = send_foreign_anthropic(proxy, &parts.headers, &body, host, key).await?;
        status = upstream.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            let text = upstream.text().await.unwrap_or_default();
            return Ok(api_error(
                StatusCode::BAD_GATEWAY,
                format!(
                    "{} could not serve {}: {}",
                    host.label,
                    target.upstream_id,
                    truncate(&text, 400)
                ),
            ));
        }
    }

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

    let headers = upstream.headers().clone();
    let is_sse = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/event-stream"));

    if is_sse {
        let stream = patch_sse_model(upstream, target.virtual_model.clone());
        let mut out = Response::new(Body::from_stream(stream));
        *out.status_mut() = status;
        copy_response_headers(out.headers_mut(), &headers);
        // The model string is rewritten, so the upstream length no longer
        // matches. Let hyper chunk the SSE stream.
        out.headers_mut().remove("content-length");
        Ok(out)
    } else {
        let bytes = upstream.bytes().await.unwrap_or_default();
        let mut out = Response::new(Body::from(bytes.clone()));
        *out.status_mut() = status;
        copy_response_headers(out.headers_mut(), &headers);
        if status.is_success() {
            if let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) {
                if value.get("model").is_some() {
                    value["model"] = json!(target.virtual_model);
                    *out.body_mut() = Body::from(serde_json::to_vec(&value)?);
                    out.headers_mut().remove("content-length");
                }
            }
        }
        Ok(out)
    }
}

async fn send_foreign_anthropic(
    proxy: &Proxy,
    headers: &HeaderMap,
    body: &Value,
    host: &Host,
    key: Option<&str>,
) -> Result<reqwest::Response> {
    let url = host.messages_url()?;
    let strip_betas = proxy
        .state
        .read()
        .expect("state lock")
        .config
        .proxy
        .strip_betas_foreign;
    let mut builder = proxy
        .client
        .post(&url)
        .header("content-type", "application/json")
        .header("accept-encoding", "identity")
        .json(body);
    for header in ["anthropic-version", "anthropic-beta"] {
        if header == "anthropic-beta" && strip_betas {
            continue;
        }
        if let Some(value) = headers.get(header) {
            builder = builder.header(header, value);
        }
    }
    if let Some(key) = key {
        builder = host.apply_credential(builder, key);
    }
    for (name, value) in host.request_headers() {
        builder = builder.header(name, value);
    }
    let session = headers
        .get("x-claude-code-session-id")
        .and_then(|v| v.to_str().ok());
    for (name, value) in host.session_headers(session) {
        builder = builder.header(name, value);
    }
    builder.send().await.context("send foreign request")
}

/// Does an upstream error say the model/endpoint cannot read images?
fn mentions_image_input(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("image input")
        || lower.contains("support image")
        || lower.contains("image support")
        || lower.contains("image_url")
        || lower.contains("vision")
}

fn copy_response_headers(out: &mut HeaderMap, upstream: &HeaderMap) {
    for (name, value) in upstream.iter() {
        if is_hop_by_hop(name) {
            continue;
        }
        out.insert(name.clone(), value.clone());
    }
}

fn truncate(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

fn api_error(status: StatusCode, message: impl Into<String>) -> Response {
    let body = Json(json!({
        "type": "error",
        "error": {
            "type": if status == StatusCode::NOT_FOUND { "not_found_error" } else { "api_error" },
            "message": message.into()
        }
    }));
    (status, body).into_response()
}

/// Rewrite only `message_start.message.model` in an Anthropic SSE stream. All
/// other bytes are forwarded as they arrived, including pings and comments.
fn patch_sse_model(
    upstream: reqwest::Response,
    virtual_model: String,
) -> impl futures_util::Stream<Item = Result<Bytes, reqwest::Error>> {
    async_stream::stream! {
        let mut stream = upstream.bytes_stream();
        let mut buf = BytesMut::new();
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    buf.extend_from_slice(&bytes);
                    while let Some(event) = take_sse_event(&mut buf) {
                        yield Ok(patch_sse_event(event, &virtual_model));
                    }
                }
                Err(e) => {
                    yield Err(e);
                    return;
                }
            }
        }
        if !buf.is_empty() {
            yield Ok(patch_sse_event(buf.freeze(), &virtual_model));
        }
    }
}

fn take_sse_event(buf: &mut BytesMut) -> Option<Bytes> {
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

fn patch_sse_event(event: Bytes, virtual_model: &str) -> Bytes {
    let Ok(text) = std::str::from_utf8(&event) else {
        return event;
    };
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if let Some(data) = trimmed.strip_prefix("data:") {
            let data = data.trim();
            if data.is_empty() || data == "[DONE]" {
                out.push_str(line);
                continue;
            }
            if let Ok(mut value) = serde_json::from_str::<Value>(data) {
                if value.get("type").and_then(Value::as_str) == Some("message_start") {
                    if let Some(message) = value.get_mut("message").and_then(Value::as_object_mut) {
                        if message.get("model").is_some() {
                            message.insert("model".into(), json!(virtual_model));
                        }
                    }
                }
                out.push_str("data: ");
                out.push_str(&value.to_string());
                if line.ends_with('\n') {
                    out.push('\n');
                }
                continue;
            }
        }
        out.push_str(line);
    }
    Bytes::from(out)
}

/// Poll the local health endpoint until it answers or the deadline expires.
pub async fn wait_healthy(base_url: &str, timeout: Duration) -> Result<()> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_millis(500))
        .build()?;
    let deadline = Instant::now() + timeout;
    let url = format!("{}/passerelle/health", base_url.trim_end_matches('/'));
    loop {
        if Instant::now() >= deadline {
            anyhow::bail!("passerelle did not become healthy at {base_url}");
        }
        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => return Ok(()),
            _ => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

/// Convert a header map into a filtered copy (used by the foreign adapters).
pub fn forwardable_headers(headers: &HeaderMap) -> HeaderMap {
    let mut out = HeaderMap::new();
    for (name, value) in headers {
        if is_hop_by_hop(name) {
            continue;
        }
        out.insert(name.clone(), value.clone());
    }
    out
}

pub fn bearer(value: &str) -> HeaderValue {
    HeaderValue::from_str(&format!("Bearer {value}"))
        .unwrap_or_else(|_| HeaderValue::from_static("Bearer invalid"))
}

/// Parse `127.0.0.1:8790` into a bindable addr.
pub fn parse_listen(listen: &str) -> Result<SocketAddr> {
    listen
        .parse::<SocketAddr>()
        .with_context(|| format!("invalid listen address {listen:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_advisor_weaker_than_the_tier_model_is_dropped() {
        let mut body = serde_json::json!({"tools": [
            {"name": "Bash"},
            {"type": "advisor_20260301", "name": "advisor", "model": "claude-opus-5-5"}
        ]});
        drop_unfit_advisor(&mut body, "claude-fable-5-2");
        assert_eq!(body["tools"].as_array().unwrap().len(), 1);
        let mut body = serde_json::json!({"tools": [
            {"type": "advisor_20260301", "name": "advisor", "model": "claude-opus-5-5"}
        ]});
        drop_unfit_advisor(&mut body, "claude-sonnet-5-5");
        assert_eq!(
            body["tools"].as_array().unwrap().len(),
            1,
            "Opus may advise Sonnet"
        );
    }
    use crate::state::AppState;
    use axum::body::to_bytes;
    use axum::http::HeaderValue;

    async fn echo(req: Request) -> Response {
        let (parts, body) = req.into_parts();
        let bytes = to_bytes(body, MAX_BODY).await.unwrap();
        let mut out = Response::new(Body::from(bytes));
        *out.status_mut() = parts.uri.path().parse().unwrap_or(StatusCode::OK);
        out.headers_mut().insert(
            "x-echo-method",
            HeaderValue::from_str(parts.method.as_str()).unwrap(),
        );
        out
    }

    #[tokio::test]
    async fn native_forwards_method_path_body_and_headers() {
        let upstream = Router::new().fallback(any(echo));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });

        let mut config = crate::config::Settings::default();
        config.proxy.listen = "127.0.0.1:0".into();
        config.proxy.native_upstream = format!("http://{up_addr}");
        let paths = crate::paths::Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-proxy-test-{}", uuid::Uuid::new_v4())),
        );
        let state = Arc::new(std::sync::RwLock::new(AppState::new(paths, config)));
        let handle = start(state).await.unwrap();
        let base = handle.base_url();

        let resp = reqwest::Client::new()
            .post(format!("{base}/v1/messages?beta=true"))
            .header("x-test", "yes")
            .body("hello")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.headers()["x-echo-method"], "POST");
        assert_eq!(resp.text().await.unwrap(), "hello");

        handle.stop().await;
    }

    #[tokio::test]
    async fn openrouter_alias_swaps_auth_model_and_patches_the_response() {
        use crate::catalog::{CacheSupport, CatalogCache, HostCatalog, ModelRef, Pricing};
        use crate::hosts::{Host, HostKind, Hosts};
        use crate::projection::alias_for;
        use crate::vault::Vault;
        use axum::routing::post;
        use std::sync::Mutex;

        #[derive(Default)]
        struct Seen {
            auth: Option<String>,
            model: Option<String>,
            session: Option<String>,
        }

        let seen = Arc::new(Mutex::new(Seen::default()));
        let seen_handler = seen.clone();
        let mock = Router::new().route(
            "/messages",
            post(move |headers: HeaderMap, body: Bytes| async move {
                let value: Value = serde_json::from_slice(&body).unwrap();
                let mut s = seen_handler.lock().unwrap();
                s.auth = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                s.model = value.get("model").and_then(Value::as_str).map(str::to_string);
                s.session = value
                    .get("session_id")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                drop(s);
                let sse = concat!(
                    "event: message_start\n",
                    "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"upstream/model\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":10,\"output_tokens\":0}}}\n\n",
                    "event: content_block_start\n",
                    "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                    "event: content_block_delta\n",
                    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\n",
                    "event: content_block_stop\n",
                    "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
                    "event: message_delta\n",
                    "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":1}}\n\n",
                    "event: message_stop\n",
                    "data: {\"type\":\"message_stop\"}\n\n"
                );
                (
                    StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                    sse,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

        let host = {
            let mut h = Host::new(HostKind::OpenRouter, "Mock Router");
            h.base_url = Some(format!("http://{mock_addr}"));
            h
        };
        let model = ModelRef {
            key: format!("{}/deepseek/deepseek-v3.2:free", host.id),
            host_id: host.id.clone(),
            upstream_id: "deepseek/deepseek-v3.2:free".into(),
            label: "DeepSeek V3.2 (free)".into(),
            context: 200_000,
            max_output: 8192,
            tools: true,
            vision: false,
            pdf: false,
            reasoning: false,
            structured_outputs: false,
            cache: CacheSupport::Explicit,
            free: true,
            pricing: Pricing::default(),
            capabilities_source: "test".into(),
            last_seen: String::new(),
            family: "test".into(),
            latest: true,
            efforts: Vec::new(),
            canonical_id: String::new(),
        };
        let alias = alias_for(&model.key);
        let mut config = crate::config::Settings::default();
        config.proxy.listen = "127.0.0.1:0".into();
        let paths = crate::paths::Paths::for_root(std::env::temp_dir().join(format!(
            "passerelle-openrouter-test-{}",
            uuid::Uuid::new_v4()
        )));
        let state = Arc::new(std::sync::RwLock::new(AppState::new(paths, config)));
        {
            let mut st = state.write().unwrap();
            st.hosts = Hosts::default();
            st.hosts.upsert(host.clone());
            st.vault = Vault::default();
            st.vault.set(host.secret_key(), "test-key");
            st.catalog = CatalogCache::default();
            st.catalog.put(
                host.id.clone(),
                HostCatalog {
                    fetched_at: String::new(),
                    models: vec![model.clone()],
                },
            );
            // The default picker is Manual now: these tests want the model in
            // `/model`, so they force it through an override.
            st.config.picker.overrides.insert(model.key.clone(), true);
            st.rebuild_aliases();
            assert!(st.aliases.contains_key(&alias));
        }

        let handle = start(state).await.unwrap();
        let base = handle.base_url();
        let body = json!({
            "model": alias,
            "max_tokens": 16,
            "messages": [{"role": "user", "content": "hi"}],
            "metadata": {"user_id": "secret"}
        });
        let resp = reqwest::Client::new()
            .post(format!("{base}/v1/messages"))
            .header("x-claude-code-session-id", "sess-1")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let text = resp.text().await.unwrap();
        assert!(
            text.contains(&alias),
            "response should carry the virtual alias: {text}"
        );
        assert!(!text.contains("upstream/model"));
        {
            let seen = seen.lock().unwrap();
            assert_eq!(seen.auth.as_deref(), Some("Bearer test-key"));
            assert_eq!(seen.model.as_deref(), Some("deepseek/deepseek-v3.2:free"));
            assert_eq!(seen.session.as_deref(), Some("sess-1"));
        }

        handle.stop().await;
    }

    #[tokio::test]
    async fn openai_compatible_alias_translates_stream() {
        use crate::catalog::{CacheSupport, CatalogCache, HostCatalog, ModelRef, Pricing};
        use crate::hosts::{Host, HostKind, Hosts};
        use crate::projection::alias_for;
        use crate::vault::Vault;
        use axum::routing::post;
        use std::sync::Mutex;

        let seen_body = Arc::new(Mutex::new(Value::Null));
        let seen_auth = Arc::new(Mutex::new(None::<String>));
        let seen = seen_body.clone();
        let auth = seen_auth.clone();
        let mock = Router::new().route(
            "/chat/completions",
            post(move |headers: HeaderMap, body: Bytes| async move {
                *seen.lock().unwrap() = serde_json::from_slice(&body).unwrap_or(Value::Null);
                *auth.lock().unwrap() = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                let sse = concat!(
                    "data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\"}}]}\n\n",
                    "data: {\"id\":\"chatcmpl-1\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Bonjour\"}}]}\n\n",
                    "data: {\"id\":\"chatcmpl-1\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":5,\"prompt_tokens_details\":{\"cached_tokens\":40}}}\n\n",
                    "data: [DONE]\n\n"
                );
                (
                    StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                    sse,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

        let host = {
            let mut h = Host::new(HostKind::OpenAI, "OpenAI Mock");
            h.base_url = Some(format!("http://{mock_addr}"));
            h
        };
        let model = ModelRef {
            key: format!("{}/gpt-test", host.id),
            host_id: host.id.clone(),
            upstream_id: "gpt-test".into(),
            label: "GPT Test".into(),
            context: 400_000,
            max_output: 32_000,
            tools: true,
            vision: true,
            pdf: false,
            reasoning: true,
            structured_outputs: true,
            cache: CacheSupport::Automatic,
            free: false,
            pricing: Pricing::default(),
            capabilities_source: "test".into(),
            last_seen: String::new(),
            family: "test".into(),
            latest: true,
            efforts: Vec::new(),
            canonical_id: String::new(),
        };
        let alias = alias_for(&model.key);
        let mut config = crate::config::Settings::default();
        config.proxy.listen = "127.0.0.1:0".into();
        config.picker.include_paid = true;
        let paths = crate::paths::Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-openai-test-{}", uuid::Uuid::new_v4())),
        );
        let state = Arc::new(std::sync::RwLock::new(AppState::new(paths, config)));
        {
            let mut st = state.write().unwrap();
            st.hosts = Hosts::default();
            st.hosts.upsert(host.clone());
            st.vault = Vault::default();
            st.vault.set(host.secret_key(), "test-key");
            st.catalog = CatalogCache::default();
            st.catalog.put(
                host.id.clone(),
                HostCatalog {
                    fetched_at: String::new(),
                    models: vec![model.clone()],
                },
            );
            st.config.picker.overrides.insert(model.key.clone(), true);
            st.rebuild_aliases();
            assert!(st.aliases.contains_key(&alias));
        }

        let handle = start(state).await.unwrap();
        let base = handle.base_url();
        let body = json!({
            "model": alias,
            "max_tokens": 16,
            "system": [{"type": "text", "text": "You are Claude Code."}],
            "messages": [{"role": "user", "content": "hi"}],
            "stream": true
        });
        let resp = reqwest::Client::new()
            .post(format!("{base}/v1/messages"))
            .header("x-claude-code-session-id", "sess-openai")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let text = resp.text().await.unwrap();
        assert!(text.contains("Bonjour"), "translated text missing: {text}");
        assert!(text.contains(&alias), "virtual model missing: {text}");
        assert!(
            text.contains("message_stop"),
            "stream not terminated: {text}"
        );

        let body = seen_body.lock().unwrap().clone();
        assert_eq!(body["model"], "gpt-test");
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(
            seen_auth.lock().unwrap().as_deref(),
            Some("Bearer test-key")
        );

        handle.stop().await;
    }

    #[test]
    fn the_mods_headers_are_read_and_never_forwarded() {
        use crate::config::Fit;
        let mut headers = HeaderMap::new();
        headers.insert("x-passerelle-mod", HeaderValue::from_static("0.6.0"));
        headers.insert(
            "x-passerelle-allow",
            HeaderValue::from_static("equivalent, out"),
        );
        let gate = ConfirmGate::from_headers(&headers);
        assert!(gate.present && !gate.declined);
        assert!(gate.allows(Fit::Equivalent) && gate.allows(Fit::Out) && !gate.allows(Fit::Below));
        assert!(forwardable_headers(&headers).is_empty());
        assert!(!ConfirmGate::from_headers(&HeaderMap::new()).present);
    }

    #[tokio::test]
    async fn a_held_fallback_answers_with_the_marker_then_the_sentence() {
        use crate::config::{Fit, Tier};
        let ask = ConfirmAsk {
            tier: Tier::Fable,
            row: "passerelle/tier/fable-auto",
            fit: Fit::Below,
            level: Some(Tier::Opus),
            label: "GPT-6.2 Astra",
            host: "OpenRouter",
            key: "openrouter-1/openai/gpt-6.2-astra",
            resets_at: Some(1),
            after: Some("anthropic"),
            language: "fr",
        };
        let streamed = confirm_response(&json!({"stream": true}), &ask, false);
        assert_eq!(streamed.headers()["content-type"], "text/event-stream");
        let text = String::from_utf8(
            to_bytes(streamed.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(
            text.contains("passerelle:confirm") && text.contains("\\\"fit\\\":\\\"below\\\""),
            "{text}"
        );
        assert!(
            text.contains("niveau Opus") && text.contains("message_stop"),
            "{text}"
        );
        let declined = confirm_response(&json!({}), &ask, true);
        let value: Value =
            serde_json::from_slice(&to_bytes(declined.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let said = value["content"][0]["text"].as_str().unwrap();
        assert!(
            said.starts_with("Claude Passerelle : arrêté") && !said.contains("passerelle:confirm"),
            "{said}"
        );
    }

    #[tokio::test]
    async fn a_tier_row_is_served_by_claude_while_the_quota_holds() {
        use axum::routing::post;
        use std::sync::Mutex;

        // The native upstream: it records the model it was asked for. The
        // renamed body is shorter than the original, so a stale
        // content-length would make this request fail before it is sent.
        let seen_model = Arc::new(Mutex::new(None::<String>));
        let seen = seen_model.clone();
        let mock = Router::new().route(
            "/v1/messages",
            post(move |body: Bytes| async move {
                let value: Value = serde_json::from_slice(&body).unwrap();
                *seen.lock().unwrap() =
                    value.get("model").and_then(Value::as_str).map(str::to_string);
                (
                    StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/json")],
                    r#"{"id":"msg_native","type":"message","role":"assistant","model":"claude-haiku-5-5","content":[{"type":"text","text":"OK"}],"stop_reason":"end_turn","usage":{"input_tokens":5,"output_tokens":1}}"#,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

        let mut config = crate::config::Settings::default();
        config.proxy.listen = "127.0.0.1:0".into();
        config.proxy.native_upstream = format!("http://{mock_addr}");
        config.profile_prompt = false;
        let paths = crate::paths::Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-row-test-{}", uuid::Uuid::new_v4())),
        );
        let state = Arc::new(std::sync::RwLock::new(AppState::new(paths, config)));
        let handle = start(state).await.unwrap();
        let resp = reqwest::Client::new()
            .post(format!("{}/v1/messages", handle.base_url()))
            .header("x-claude-code-session-id", "sess-row")
            .json(&json!({
                "model": "passerelle/tier/haiku-auto",
                "max_tokens": 16,
                "messages": [{"role": "user", "content": "hi"}]
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            seen_model.lock().unwrap().as_deref(),
            Some("claude-haiku-5-5")
        );
    }

    #[tokio::test]
    async fn claude_codes_own_tier_calls_follow_the_sessions_tier_row() {
        use axum::routing::post;

        let mock = Router::new().route(
            "/v1/messages",
            post(|| async {
                (
                    StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/json")],
                    r#"{"id":"msg_native","type":"message","role":"assistant","model":"claude-sonnet-5-5","content":[{"type":"text","text":"OK"}],"stop_reason":"end_turn","usage":{"input_tokens":5,"output_tokens":1}}"#,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

        let mut config = crate::config::Settings::default();
        config.proxy.listen = "127.0.0.1:0".into();
        config.proxy.native_upstream = format!("http://{mock_addr}");
        config.profile_prompt = false;
        let paths = crate::paths::Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-row-test-{}", uuid::Uuid::new_v4())),
        );
        let state = Arc::new(std::sync::RwLock::new(AppState::new(paths, config)));
        let handle = start(state.clone()).await.unwrap();
        let client = reqwest::Client::new();
        let send = |model: &'static str, agent: bool| {
            let mut req = client
                .post(format!("{}/v1/messages", handle.base_url()))
                .header("x-claude-code-session-id", "sess-int");
            if agent {
                req = req.header("x-claude-code-agent-id", "agent-1");
            }
            req.json(&json!({
                "model": model,
                "max_tokens": 16,
                "messages": [{"role": "user", "content": "hi"}]
            }))
            .send()
        };
        // The session picks the Opus row, then a subagent asks for Sonnet.
        assert_eq!(
            send("passerelle/tier/opus-auto", false)
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert_eq!(
            send("claude-sonnet-5-5", true).await.unwrap().status(),
            StatusCode::OK
        );
        let rows: Vec<String> = state
            .read()
            .unwrap()
            .tiers
            .pins()
            .into_iter()
            .filter(|p| p.session == "sess-int")
            .map(|p| p.row)
            .collect();
        assert!(
            rows.contains(&"passerelle/tier/sonnet-auto".to_string()),
            "{rows:?}"
        );
        handle.stop().await;
    }

    #[tokio::test]
    async fn tier_mapping_routes_a_forced_native_model_and_keeps_the_virtual_name() {
        use crate::catalog::{CacheSupport, CatalogCache, HostCatalog, ModelRef, Pricing};
        use crate::config::{TierMode, TierRule};
        use crate::hosts::{Host, HostKind, Hosts};
        use crate::vault::Vault;
        use axum::routing::post;
        use std::sync::Mutex;

        let seen_model = Arc::new(Mutex::new(None::<String>));
        let seen = seen_model.clone();
        let mock = Router::new().route(
            "/messages",
            post(move |body: Bytes| async move {
                let value: Value = serde_json::from_slice(&body).unwrap();
                *seen.lock().unwrap() =
                    value.get("model").and_then(Value::as_str).map(str::to_string);
                let sse = concat!(
                    "event: message_start\n",
                    "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_tier\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"deepseek/test:free\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":5,\"output_tokens\":0}}}\n\n",
                    "event: message_stop\n",
                    "data: {\"type\":\"message_stop\"}\n\n"
                );
                (
                    StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                    sse,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

        let host = {
            let mut h = Host::new(HostKind::OpenRouter, "Tier Mock");
            h.base_url = Some(format!("http://{mock_addr}"));
            h
        };
        let model = ModelRef {
            key: format!("{}/deepseek/test:free", host.id),
            host_id: host.id.clone(),
            upstream_id: "deepseek/test:free".into(),
            label: "DeepSeek Test".into(),
            context: 200_000,
            max_output: 8192,
            tools: true,
            vision: false,
            pdf: false,
            reasoning: true,
            structured_outputs: false,
            cache: CacheSupport::Explicit,
            free: true,
            pricing: Pricing::default(),
            capabilities_source: "test".into(),
            last_seen: String::new(),
            family: "test".into(),
            latest: true,
            efforts: Vec::new(),
            canonical_id: String::new(),
        };
        let mut config = crate::config::Settings::default();
        config.proxy.listen = "127.0.0.1:0".into();
        config.profile_prompt = false;
        config.tiers.insert(
            "haiku".into(),
            TierRule {
                enabled: true,
                mode: TierMode::Model,
                target: Some(model.key.clone()),
                ..Default::default()
            },
        );
        let paths = crate::paths::Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-tier-test-{}", uuid::Uuid::new_v4())),
        );
        let state = Arc::new(std::sync::RwLock::new(AppState::new(paths, config)));
        {
            let mut st = state.write().unwrap();
            st.hosts = Hosts::default();
            st.hosts.upsert(host.clone());
            st.vault = Vault::default();
            st.vault.set(host.secret_key(), "test-key");
            st.catalog = CatalogCache::default();
            st.catalog.put(
                host.id.clone(),
                HostCatalog {
                    fetched_at: String::new(),
                    models: vec![model],
                },
            );
        }

        let handle = start(state).await.unwrap();
        let base = handle.base_url();
        let native_model = "claude-haiku-4-5-20251001";
        let body = json!({
            "model": native_model,
            "max_tokens": 16,
            "messages": [{"role": "user", "content": "hi"}]
        });
        let resp = reqwest::Client::new()
            .post(format!("{base}/v1/messages"))
            .header("x-claude-code-request-class", "auxiliary")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let text = resp.text().await.unwrap();
        assert!(
            text.contains(native_model),
            "Claude Code must keep seeing the native model: {text}"
        );
        assert_eq!(
            seen_model.lock().unwrap().as_deref(),
            Some("deepseek/test:free")
        );

        handle.stop().await;
    }

    #[test]
    fn classifies_modern_and_legacy_tier_ids() {
        use crate::config::Tier;
        assert_eq!(classify_tier("haiku"), Some(Tier::Haiku));
        assert_eq!(classify_tier("claude-haiku-5-5"), Some(Tier::Haiku));
        assert_eq!(
            classify_tier("claude-3-5-haiku-20241022"),
            Some(Tier::Haiku)
        );
        assert_eq!(
            classify_tier("anthropic/claude-sonnet-5-5"),
            Some(Tier::Sonnet)
        );
        assert_eq!(
            classify_tier("us.anthropic.claude-opus-5-5-v1:0"),
            Some(Tier::Opus)
        );
        assert_eq!(classify_tier("claude-fable-5-2"), Some(Tier::Fable));
        assert_eq!(classify_tier("claude-2.1"), None);
        assert_eq!(classify_tier("gpt-5.2"), None);
    }

    #[test]
    fn sse_patch_only_changes_message_start_model() {
        let event = b"event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"model\":\"upstream/model\"}}\n\n";
        let patched = patch_sse_event(Bytes::from_static(event), "passerelle/claude-x");
        let text = String::from_utf8(patched.to_vec()).unwrap();
        assert!(text.contains("passerelle/claude-x"));
        assert!(text.contains("msg_1"));
        assert!(!text.contains("upstream/model"));
    }

    #[test]
    fn sse_event_splitting_handles_chunks() {
        let mut buf = BytesMut::from(&b"event: ping\ndata: {}\n\nrest"[..]);
        let event = take_sse_event(&mut buf).unwrap();
        assert_eq!(&event[..], b"event: ping\ndata: {}\n\n");
        assert_eq!(&buf[..], b"rest");
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    use crate::catalog::{CacheSupport, CatalogCache, HostCatalog, ModelRef, Pricing};
    use crate::config::{Settings, TierMode, TierRule};
    use crate::hosts::{Host, HostKind, Hosts};
    use crate::state::AppState;
    use std::sync::{Arc, RwLock};

    fn fixture() -> (SharedState, String, ModelRef) {
        fixture_with(true, "deepseek/test:free")
    }

    fn fixture_with(profile: bool, upstream_id: &str) -> (SharedState, String, ModelRef) {
        let host = Host::new(HostKind::OpenRouter, "Profile Mock");
        let model = ModelRef {
            key: format!("{}/{upstream_id}", host.id),
            host_id: host.id.clone(),
            upstream_id: upstream_id.into(),
            label: "DeepSeek Test".into(),
            context: 200_000,
            max_output: 8192,
            tools: true,
            vision: false,
            pdf: false,
            reasoning: true,
            structured_outputs: false,
            cache: CacheSupport::Explicit,
            free: true,
            pricing: Pricing::default(),
            capabilities_source: "test".into(),
            last_seen: String::new(),
            family: "test".into(),
            latest: true,
            efforts: Vec::new(),
            canonical_id: String::new(),
        };
        let mut config = Settings::default();
        config.proxy.listen = "127.0.0.1:0".into();
        config.profile_prompt = true;
        if profile {
            let mut tiers = std::collections::BTreeMap::new();
            let rule = TierRule {
                enabled: true,
                mode: TierMode::Model,
                target: Some(model.key.clone()),
                ..Default::default()
            };
            tiers.insert("haiku".into(), rule);
            config
                .profiles
                .insert("passerelle/claude-main".into(), tiers);
        }
        let paths = crate::paths::Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-profile-test-{}", uuid::Uuid::new_v4())),
        );
        let mut st = AppState::new(paths, config);
        st.hosts = Hosts::default();
        st.hosts.upsert(host.clone());
        st.catalog = CatalogCache::default();
        st.catalog.put(
            host.id.clone(),
            HostCatalog {
                fetched_at: String::new(),
                models: vec![model.clone()],
            },
        );
        st.aliases.insert(
            "passerelle/claude-main".into(),
            crate::projection::AliasTarget {
                alias: "passerelle/claude-main".into(),
                key: model.key.clone(),
                host_id: model.host_id.clone(),
                upstream_id: model.upstream_id.clone(),
                virtual_model: "passerelle/claude-main".into(),
                label: model.label.clone(),
                context: model.context,
            },
        );
        st.note_main_model(Some("sess-1"), "passerelle/claude-main");
        let state = Arc::new(RwLock::new(st));
        (state, host.id, model)
    }

    fn headers(class: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("x-claude-code-session-id", "sess-1".parse().unwrap());
        headers.insert("x-claude-code-request-class", class.parse().unwrap());
        headers
    }

    #[test]
    fn internal_request_uses_the_main_profile() {
        let (state, host_id, model) = fixture();
        let decision = tier_route(
            &state,
            "claude-haiku-4-5-20251001",
            &headers("auxiliary"),
            b"{}",
        );
        match decision {
            RouteDecision::Route(route) => {
                assert_eq!(route.host_id, host_id);
                assert_eq!(route.upstream_id, model.upstream_id);
                assert_eq!(route.virtual_model, "claude-haiku-4-5-20251001");
            }
            _ => panic!("internal request should be routed through the profile"),
        }
    }

    #[test]
    fn internal_request_follows_a_foreign_main_by_default() {
        let (state, host_id, model) = fixture_with(false, "deepseek/test:free");
        let decision = tier_route(
            &state,
            "claude-haiku-4-5-20251001",
            &headers("auxiliary"),
            b"{}",
        );
        match decision {
            RouteDecision::Route(route) => {
                assert_eq!(route.host_id, host_id);
                assert_eq!(route.upstream_id, model.upstream_id);
                assert_eq!(route.virtual_model, "claude-haiku-4-5-20251001");
            }
            _ => panic!("foreign main should follow itself for internal tiers"),
        }
    }

    #[test]
    fn anthropic_main_keeps_native_by_default() {
        let (state, _host_id, _model) = fixture_with(false, "anthropic/claude-opus-5");
        let decision = tier_route(
            &state,
            "claude-haiku-4-5-20251001",
            &headers("auxiliary"),
            b"{}",
        );
        assert!(matches!(decision, RouteDecision::None));
    }

    #[test]
    fn explicit_native_profile_wins_over_the_follow_default() {
        let (state, _host_id, _model) = fixture_with(true, "deepseek/test:free");
        {
            let mut st = state.write().expect("state lock");
            let profile = st
                .config
                .profiles
                .get_mut("passerelle/claude-main")
                .expect("profile");
            profile.insert("haiku".into(), TierRule::default());
        }
        let decision = tier_route(
            &state,
            "claude-haiku-4-5-20251001",
            &headers("auxiliary"),
            b"{}",
        );
        assert!(matches!(decision, RouteDecision::None));
    }

    #[test]
    fn explicit_main_model_is_never_tier_mapped() {
        let (state, _host_id, _model) = fixture();
        let decision = tier_route(&state, "claude-haiku-4-5-20251001", &headers("main"), b"{}");
        assert!(matches!(decision, RouteDecision::None));
    }
}
