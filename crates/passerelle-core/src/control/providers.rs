//! The Providers screen: each provider's state as the router knows it, its
//! remaining credits when the provider tells, and a probe that clears its
//! pauses when it answers again.

use crate::config::Tier;
use crate::hosts::HostKind;
use crate::state::{AppState, SharedState};
use crate::tiers::PauseReason;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The pseudo-provider id of Claude Code's own models.
pub const CLAUDE_CODE: &str = "claude-code";

/// Credits answers, kept five minutes: the screen refreshes often.
static CREDITS: Mutex<Option<HashMap<String, (Instant, Value)>>> = Mutex::new(None);
const CREDITS_TTL: Duration = Duration::from_secs(300);

/// One line per provider, Claude Code first.
pub async fn status(state: &SharedState) -> Result<Value> {
    let (claude, mut hosts, wanted) = {
        let st = state.read().expect("state lock");
        let now = crate::ranking::now_ms();
        let claude = claude_code(&st, now);
        let hosts: Vec<Value> = st.hosts.hosts.iter().map(|h| host(&st, h, now)).collect();
        // The providers whose API reports a balance, with their key.
        let wanted: Vec<(String, HostKind, String, String)> = st
            .hosts
            .hosts
            .iter()
            .filter(|h| h.enabled && h.kind == HostKind::OpenRouter)
            .filter_map(|h| {
                let key = st.vault.get(&h.secret_key())?.to_string();
                Some((h.id.clone(), h.kind, h.base_url().ok()?, key))
            })
            .collect();
        (claude, hosts, wanted)
    };
    for (id, kind, base, key) in wanted {
        if let Some(credits) = credits(&id, kind, &base, &key).await {
            if let Some(entry) = hosts.iter_mut().find(|h| h["id"] == id.as_str()) {
                entry["credits"] = credits;
            }
        }
    }
    let mut out = vec![claude];
    out.extend(hosts);
    Ok(Value::Array(out))
}

fn claude_code(st: &AppState, now: u64) -> Value {
    let quota = &st.tiers.quota;
    let paused = st.tiers.paused_until("anthropic", now);
    let blocked = quota.blocked_until().filter(|until| *until > now);
    let (state, until, reset_known) = if !st.config.tier_rows.claude_first {
        ("off", None, false)
    } else if let Some(until) = blocked {
        ("limited", Some(until), true)
    } else if let Some(p) = paused {
        ("limited", Some(p.until), p.reset_known)
    } else {
        ("ok", None, false)
    };
    let models: serde_json::Map<String, Value> =
        [Tier::Fable, Tier::Opus, Tier::Sonnet, Tier::Haiku]
            .iter()
            .filter_map(|t| {
                st.ranking
                    .snapshot
                    .claude
                    .get(t.as_str())
                    .map(|m| (t.as_str().to_string(), json!(m)))
            })
            .collect();
    json!({
        "id": CLAUDE_CODE,
        "kind": "anthropic_native",
        "label": "Claude Code",
        "enabled": st.config.tier_rows.claude_first,
        "state": state,
        "until": until,
        "reset_known": reset_known,
        "quota": quota,
        "models": models,
    })
}

fn host(st: &AppState, host: &crate::hosts::Host, now: u64) -> Value {
    let (models, free) = st
        .catalog
        .get(&host.id)
        .map(|c| (c.models.len(), c.models.iter().filter(|m| m.free).count()))
        .unwrap_or((0, 0));
    let has_key = st.vault.has(&host.secret_key())
        || (host.auth == "oauth" && st.vault.has(&format!("host:{}:oauth", host.id)));
    let pauses: Vec<_> = st
        .tiers
        .pauses()
        .into_iter()
        .filter(|p| p.host_id == host.id && p.active(now))
        .collect();
    let auth = pauses.iter().find(|p| p.reason == PauseReason::AuthFailed);
    let quota: Vec<_> = pauses
        .iter()
        .filter(|p| {
            matches!(
                p.reason,
                PauseReason::QuotaAllowance | PauseReason::QuotaCredits
            )
        })
        .collect();
    let (state, reason, until, reset_known, error) = if !host.enabled {
        ("off", None, None, false, None)
    } else if host.requires_key() && !has_key && host.kind != HostKind::OpenCode {
        ("needs_key", None, None, false, None)
    } else if host.auth == "oauth" && !has_key {
        // A sign-in host with no session stored yet: the row must ask for the
        // sign-in, not look healthy because it has no key to miss.
        ("needs_key", None, None, false, None)
    } else if let Some(failure) = host
        .sync_failure
        .as_ref()
        .filter(|failure| failure.code == "plan_no_api")
    {
        (
            "plan_no_api",
            None,
            None,
            false,
            Some(failure.message.clone()),
        )
    } else if let Some(p) = auth {
        (
            "auth",
            Some(p.reason.as_str()),
            Some(p.until),
            false,
            p.last_error.clone(),
        )
    } else if let Some(first) = quota.iter().min_by_key(|p| p.until) {
        (
            "limited",
            Some(first.reason.as_str()),
            Some(first.until),
            quota.iter().all(|p| p.reset_known),
            first.last_error.clone(),
        )
    } else if let Some(first) = pauses.iter().min_by_key(|p| p.until) {
        // Rate limits on some models: the provider works, slowly.
        (
            "busy",
            Some(first.reason.as_str()),
            Some(first.until),
            pauses.iter().all(|p| p.reset_known),
            first.last_error.clone(),
        )
    } else {
        ("ok", None, None, false, None)
    };
    // The plans this account can have, free ones included, and the one it
    // has (or the one declared for its provider before plans moved here).
    let provider_key = host.provider_key();
    let plans: Vec<Value> = st
        .ranking
        .snapshot
        .plans
        .iter()
        .filter(|p| Some(p.provider_key.as_str()) == provider_key)
        .map(|p| {
            let endpoint = crate::hosts::catalog::plan_endpoint(&p.provider_key, &p.plan);
            json!({ "plan": p.plan, "plan_en": p.plan_en, "price": p.price,
                    "price_en": p.price_en, "cli_ok": p.cli_ok,
                    "free": plan_is_free(&st.ranking.snapshot, p),
                    "base_url": endpoint.map(|e| e.base_url),
                    "key_url": endpoint.and_then(|e| e.key_url) })
        })
        .collect();
    let plan = host.plan.clone().or_else(|| {
        st.config
            .plans
            .iter()
            .find(|p| Some(p.provider_key.as_str()) == provider_key)
            .map(|p| p.plan.clone())
    });
    json!({
        "id": host.id,
        "kind": host.kind,
        "label": host.label,
        "provider_key": provider_key,
        "plan": plan,
        "plans": plans,
        "enabled": host.enabled,
        "auth": host.auth,
        "vibe": host.vibe,
        "base_url": host.base_url,
        "has_key": has_key,
        "models": models,
        "free_models": free,
        "last_sync": host.last_sync,
        "sync_failure": host.sync_failure,
        "state": state,
        "reason": reason,
        "until": until,
        "reset_known": reset_known,
        "paused_models": pauses.len(),
        "last_error": error.as_deref().map(readable_error),
        "credits": Value::Null,
    })
}

/// What is left on the account, when the provider's API says so.
async fn credits(id: &str, kind: HostKind, base: &str, key: &str) -> Option<Value> {
    if let Some((at, value)) = CREDITS
        .lock()
        .ok()?
        .get_or_insert_with(HashMap::new)
        .get(id)
    {
        if at.elapsed() < CREDITS_TTL {
            return Some(value.clone());
        }
    }
    let value = match kind {
        HostKind::OpenRouter => openrouter_credits(base, key).await?,
        _ => return None,
    };
    CREDITS
        .lock()
        .ok()?
        .get_or_insert_with(HashMap::new)
        .insert(id.to_string(), (Instant::now(), value.clone()));
    Some(value)
}

/// OpenRouter's `GET /key`: spend, limit and what remains of it.
async fn openrouter_credits(base: &str, key: &str) -> Option<Value> {
    let url = format!("{}/key", base.trim_end_matches('/'));
    let resp = reqwest::Client::new()
        .get(url)
        .bearer_auth(key)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    let data = resp.json::<Value>().await.ok()?.get("data")?.clone();
    Some(json!({
        "currency": "USD",
        "usage": data.get("usage"),
        "limit": data.get("limit"),
        "remaining": data.get("limit_remaining"),
        "free_tier": data.get("is_free_tier"),
    }))
}

/// Try a provider now: a tiny request to one of its models. When it answers,
/// its pauses go, so the router uses it again at once.
/// Models a provider test tries before it gives up on the account.
const PROBE_TRIES: usize = 4;

/// The refusal is about this model (not offered here, not in this region),
/// not about the account: another model may answer.
fn model_unavailable(result: &Value) -> bool {
    let status = result.get("status").and_then(Value::as_u64).unwrap_or(0);
    if status == 401 || status == 429 {
        return false;
    }
    let text = result
        .get("error")
        .map(|e| e.to_string().to_ascii_lowercase())
        .unwrap_or_default();
    [
        "not available in your region",
        "region",
        "no endpoints",
        "model not found",
        "not a valid model",
        "does not exist",
        "not supported",
        "unavailable",
        // OpenCode's data-training policy: the model is refused while the
        // workspace leaves training on, another model may still answer.
        "trains on request data",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

pub async fn probe(state: &SharedState, id: &str) -> Result<Value> {
    if id == CLAUDE_CODE {
        let mut st = state.write().expect("state lock");
        st.tiers.quota.status = None;
        st.tiers.quota.resets_at = None;
        st.tiers.clear_pause("anthropic");
        st.save_pauses();
        return Ok(json!({"ok": true, "cleared": true}));
    }
    let candidates: Vec<String> = {
        let st = state.read().expect("state lock");
        let catalog = st
            .catalog
            .get(id)
            .context("this provider has no model yet: sync it")?;
        // Free models that call tools, then any that call tools, then the
        // rest. Skip models already paused on a quota or rate limit: testing
        // the account must not fail on a model whose allowance is spent while
        // a sibling still answers.
        let now = crate::ranking::now_ms();
        let paused: std::collections::HashSet<String> = st
            .tiers
            .pauses()
            .into_iter()
            .filter(|p| p.host_id == id && p.until > now)
            .map(|p| p.key)
            .collect();
        let open = |m: &&crate::catalog::ModelRef| !paused.contains(m.key.as_str());
        let mut order: Vec<String> = Vec::new();
        let tiers: [&dyn Fn(&&crate::catalog::ModelRef) -> bool; 3] =
            [&|m| m.tools && m.free, &|m| m.tools, &|_| true];
        for keep in tiers {
            for m in catalog.models.iter().filter(open).filter(keep) {
                if !order.contains(&m.key) {
                    order.push(m.key.clone());
                }
            }
        }
        if order.is_empty() {
            order.extend(catalog.models.first().map(|m| m.key.clone()));
        }
        order.truncate(PROBE_TRIES);
        order
    };
    let mut key = candidates
        .first()
        .cloned()
        .context("this provider has no model yet: sync it")?;
    let mut result = Value::Null;
    for candidate in &candidates {
        key = candidate.clone();
        result = Box::pin(super::dispatch(
            state,
            "catalog.probe",
            &json!({ "key": key }),
        ))
        .await?;
        if result.get("ok").and_then(Value::as_bool) == Some(true) || !model_unavailable(&result) {
            break;
        }
    }
    if result.get("ok").and_then(Value::as_bool) == Some(true) {
        let mut st = state.write().expect("state lock");
        let keys: Vec<String> = st
            .tiers
            .pauses()
            .into_iter()
            .filter(|p| p.host_id == id)
            .map(|p| p.key)
            .collect();
        for key in keys {
            st.tiers.clear_pause(&key);
            st.tiers.answered(&key);
        }
        st.save_pauses();
    }
    let mut out = result;
    out["model"] = json!(key);
    if let Some(error) = out.get("error").filter(|e| !e.is_null()) {
        out["error"] = json!(error_text(error));
    }
    // A refusal on a limit is the provider still at its limit, not a broken
    // provider: say until when, from the pauses its models already carry.
    if out.get("ok").and_then(Value::as_bool) != Some(true) {
        let status = out.get("status").and_then(Value::as_u64).unwrap_or(0) as u16;
        let detail = out
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let limit = matches!(
            crate::tiers::Refusal::classify(status, None, &detail),
            crate::tiers::Refusal::Quota(_) | crate::tiers::Refusal::RateLimit
        );
        if limit {
            let st = state.read().expect("state lock");
            let now = crate::ranking::now_ms();
            let until = st
                .tiers
                .pauses()
                .into_iter()
                .filter(|p| p.host_id == id && p.until > now && p.reset_known)
                .map(|p| p.until)
                .max()
                // The refusal itself may name its reset ("Resets in 67h…"),
                // before any real request has recorded a pause.
                .or_else(|| {
                    crate::tiers::retry_after(&axum::http::HeaderMap::new(), &detail)
                        .map(|secs| now.saturating_add(secs.saturating_mul(1000)))
                });
            out["limited"] = json!(true);
            out["until"] = json!(until);
        }
    }
    Ok(out)
}

/// Is this plan free? The export names each CLI's free plan; a `$0` price says
/// the same for the others.
pub fn plan_is_free(snapshot: &crate::ranking::Snapshot, plan: &crate::ranking::Plan) -> bool {
    let named = snapshot
        .clis
        .iter()
        .any(|c| c.provider_key == plan.provider_key && c.free_plan.as_deref() == Some(&plan.plan));
    // `$0`, `$0/month`, `$0 (beta)`; not `$0.03/h`.
    let price = plan.price_en.trim_start();
    let zero = ["$0", "0 $", "0$"].iter().any(|z| {
        price.strip_prefix(z).is_some_and(|rest| {
            !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == ',')
        })
    });
    named || zero
}

/// The export's plans, each with `free`.
pub fn plans_with_free(snapshot: &crate::ranking::Snapshot) -> Vec<Value> {
    snapshot
        .plans
        .iter()
        .map(|p| {
            let mut v = serde_json::to_value(p).unwrap_or(Value::Null);
            v["free"] = json!(plan_is_free(snapshot, p));
            let endpoint = crate::hosts::catalog::plan_endpoint(&p.provider_key, &p.plan);
            v["base_url"] = json!(endpoint.map(|e| e.base_url));
            v["key_url"] = json!(endpoint.and_then(|e| e.key_url));
            v
        })
        .collect()
}

/// Per provider key, how many ranking models it serves for free: free rows,
/// free-quota rows, and rows a free plan third-party CLIs may use covers.
pub fn free_by_provider(
    snapshot: &crate::ranking::Snapshot,
) -> std::collections::BTreeMap<String, usize> {
    let free_plans: Vec<&crate::ranking::Plan> = snapshot
        .plans
        .iter()
        .filter(|p| p.cli_ok != "no" && plan_is_free(snapshot, p))
        .collect();
    let mut out = std::collections::BTreeMap::new();
    for m in &snapshot.models {
        let free = matches!(m.access.as_str(), "free" | "free_quota")
            || free_plans
                .iter()
                .any(|p| p.provider_key == m.provider_key && p.covers.covers(&m.id));
        if free {
            *out.entry(m.provider_key.clone()).or_insert(0) += 1;
        }
    }
    out
}

/// `HTTP 429: {"error":{"message":"…"}}` → `HTTP 429 · …`.
fn readable_error(raw: &str) -> String {
    match raw.split_once(": ") {
        Some((status, body)) if status.starts_with("HTTP ") => {
            let words = error_text(&json!(body));
            if words.is_empty() {
                status.to_string()
            } else {
                format!("{status} · {words}")
            }
        }
        _ => error_text(&json!(raw)),
    }
}

/// The words of a provider's error, out of the JSON it is often wrapped in
/// (`{"error":{"message":…}}`, `{"message":…,"type":…}`, a string of either).
pub fn error_text(error: &Value) -> String {
    match error {
        Value::String(s) => match serde_json::from_str::<Value>(s.trim()) {
            Ok(inner) if inner.is_object() => error_text(&inner),
            _ => s.trim().to_string(),
        },
        Value::Object(map) => ["message", "error", "detail", "error_description"]
            .iter()
            .find_map(|k| map.get(*k).filter(|v| !v.is_null()))
            .map(error_text)
            .unwrap_or_else(|| error.to_string()),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The Models screen: every model of the ranking, best first at `effort`,
/// with the providers you have that serve it; then the catalog models the
/// ranking does not know. One line per model name.
pub fn ranked_models(st: &AppState, effort: &str) -> Value {
    use std::collections::BTreeMap;
    // What /model shows now, tier rows aside: the picks, and whatever an
    // older picker policy put there (it becomes picks at the first change).
    let shown: std::collections::HashSet<&str> = st
        .aliases
        .values()
        .filter(|t| crate::config::TierRowsSettings::parse_alias(&t.alias).is_none())
        .map(|t| t.key.as_str())
        .collect();
    let in_picker = |key: &str| shown.contains(key);
    let host_label = |id: &str| {
        st.hosts
            .get(id)
            .map(|h| h.label.clone())
            .unwrap_or_else(|| id.to_string())
    };
    // Catalog keys each ranking row reached, enabled providers only.
    let mut reached: HashMap<String, Vec<crate::ranking::Matched>> = HashMap::new();
    for m in st.ranking.matches(&st.hosts, &st.catalog) {
        if st.hosts.get(&m.host_id).is_some_and(|h| h.enabled) {
            reached.entry(m.ranking_id.clone()).or_default().push(m);
        }
    }
    let mut seen_keys = std::collections::HashSet::new();
    let mut by_name: BTreeMap<String, Value> = BTreeMap::new();
    for row in &st.ranking.snapshot.models {
        let name = if row.name.is_empty() {
            row.id.clone()
        } else {
            row.name.clone()
        };
        let score = st.ranking.score_at(row, effort);
        let offers: Vec<Value> = reached
            .get(&row.id)
            .map(|list| {
                list.iter()
                    .map(|m| {
                        seen_keys.insert(m.key.clone());
                        let model = st.catalog.find(&m.key);
                        json!({
                            "key": m.key,
                            "host_id": m.host_id,
                            "host_label": host_label(&m.host_id),
                            "access": row.access,
                            "free": model.map(|m| m.free).unwrap_or(false),
                            "tools": model.map(|m| m.tools).unwrap_or(false),
                            "in_picker": in_picker(&m.key),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let entry = by_name.entry(name.clone()).or_insert_with(|| {
            json!({
                "name": name,
                "score": Value::Null,
                "confidence": row.confidence,
                "access": [],
                "price_mixed": row.price_mixed,
                "context": row.context,
                "offers": [],
            })
        });
        if let Some(score) = score {
            if entry["score"].as_f64().is_none_or(|s| score > s) {
                entry["score"] = json!(score);
                entry["tier"] = json!(super::tier_of_score(&st.ranking, score, effort));
                entry["confidence"] = json!(row.confidence);
            }
        }
        if !row.access.is_empty()
            && !entry["access"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == row.access.as_str()))
        {
            entry["access"]
                .as_array_mut()
                .unwrap()
                .push(json!(row.access));
        }
        if let (Some(price), current) = (row.price_mixed, entry["price_mixed"].as_f64()) {
            if current.is_none_or(|c| price < c) {
                entry["price_mixed"] = json!(price);
            }
        }
        entry["offers"].as_array_mut().unwrap().extend(offers);
    }
    let mut ranked: Vec<Value> = by_name.into_values().collect();
    ranked.sort_by(|a, b| {
        let (x, y) = (a["score"].as_f64(), b["score"].as_f64());
        y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal)
    });
    // Catalog models the ranking does not know, so any can still be picked.
    let mut unranked: Vec<Value> = Vec::new();
    for host in st.hosts.enabled() {
        let Some(catalog) = st.catalog.get(&host.id) else {
            continue;
        };
        for model in &catalog.models {
            if seen_keys.contains(&model.key) {
                continue;
            }
            unranked.push(json!({
                "name": model.label,
                "score": Value::Null,
                "unranked": true,
                "access": if model.free { json!(["free"]) } else { json!([]) },
                "context": model.context,
                "offers": [{
                    "key": model.key,
                    "host_id": host.id,
                    "host_label": host.label,
                    "free": model.free,
                    "tools": model.tools,
                    "in_picker": in_picker(&model.key),
                }],
            }));
        }
    }
    unranked.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    ranked.extend(unranked);
    json!({ "effort": effort, "models": ranked })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_free_at_zero_not_at_a_few_cents() {
        let snapshot = crate::ranking::Snapshot::default();
        let plan = |price: &str| crate::ranking::Plan {
            provider_key: "x".into(),
            price_en: price.into(),
            ..Default::default()
        };
        assert!(plan_is_free(&snapshot, &plan("$0/month")));
        assert!(plan_is_free(&snapshot, &plan("$0 (beta)")));
        assert!(!plan_is_free(
            &snapshot,
            &plan("$0.031232877/h with a monthly")
        ));
        assert!(!plan_is_free(&snapshot, &plan("$10/month")));
    }

    #[test]
    fn a_plan_refusal_reads_as_such_until_a_sync_succeeds() {
        let dir =
            std::env::temp_dir().join(format!("passerelle-plan-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st =
            AppState::load(crate::paths::Paths::for_root(&dir), Default::default()).expect("state");
        let mut grok = crate::hosts::Host::new(HostKind::Grok, "Grok Build");
        grok.auth = "vault".into();
        grok.sync_failure = Some(crate::hosts::SyncFailure {
            code: "plan_no_api".into(),
            message: "Grok Build /models HTTP 403 Forbidden: permission".into(),
        });
        st.vault.set(grok.secret_key(), "token");
        st.hosts.upsert(grok.clone());
        let row = host(&st, &grok, 0);
        assert_eq!(row["state"], "plan_no_api");
        assert_eq!(row["sync_failure"]["code"], "plan_no_api");
        assert!(row["last_error"]
            .as_str()
            .is_some_and(|text| text.contains("403")));

        // A successful sync clears it, and the row reads normal again.
        grok.sync_failure = None;
        let row = host(&st, &grok, 0);
        assert_eq!(row["state"], "ok");
        assert!(row["last_error"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_training_policy_refusal_is_about_the_model() {
        let refused = json!({
            "status": 400,
            "error": "Every provider serving this model trains on request data. Turn on \"Allow paid endpoints that train on request data\" at https://opencode.ai/console/org/settings/privacy#training to use it.",
        });
        assert!(model_unavailable(&refused));
        // A refused account is not about the model: another model cannot help.
        assert!(!model_unavailable(
            &json!({"status": 401, "error": "bad key"})
        ));
        assert!(!model_unavailable(
            &json!({"status": 429, "error": "slow down"})
        ));
    }

    #[test]
    fn an_error_reads_as_its_message() {
        let wrapped =
            json!(r#"{"message":"Free usage limit reached.","type":"FreeUsageLimitError"}"#);
        assert_eq!(error_text(&wrapped), "Free usage limit reached.");
        let nested = json!({"error": {"message": "Invalid key", "code": 401}});
        assert_eq!(error_text(&nested), "Invalid key");
        assert_eq!(error_text(&json!("plain words")), "plain words");
    }
}
