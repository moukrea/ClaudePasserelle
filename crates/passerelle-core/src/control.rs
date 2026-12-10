//! Local control socket for the CLI and the Tauri app.
//!
//! Unix: `~/.local/state/passerelle/control.sock` (0600), one JSON object per
//! line. Windows: a loopback TCP port with a random key (later slice).

use crate::catalog;
use crate::config::{PickerProjection, Settings, TierRule};
use crate::hosts::{Host, HostKind};
use crate::settings::claude;
use crate::state::{AppState, SharedState};
use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};
use std::path::Path;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
#[cfg(not(unix))]
use tokio::net::{TcpListener, TcpStream};
#[cfg(unix)]
use tokio::net::{UnixListener, UnixStream};

pub async fn serve(state: SharedState) -> Result<()> {
    #[cfg(unix)]
    {
        let path = state.read().expect("state lock").paths.control_socket();
        if let Some(parent) = path.parent() {
            crate::store::private_dir(parent)?;
        }
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)
            .with_context(|| format!("bind control socket {}", path.display()))?;
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        }
        loop {
            let (stream, _) = listener.accept().await?;
            let state = state.clone();
            tokio::spawn(async move {
                if let Err(e) = client(state, stream, None).await {
                    tracing::debug!("control client ended: {e:#}");
                }
            });
        }
    }
    #[cfg(not(unix))]
    {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let key = uuid::Uuid::new_v4().simple().to_string();
        let control_path = state.read().expect("state lock").paths.control_json();
        crate::store::write_json(
            &control_path,
            &json!({"port": port, "key": key, "pid": std::process::id()}),
        )?;
        loop {
            let (stream, _) = listener.accept().await?;
            let state = state.clone();
            let key = key.clone();
            tokio::spawn(async move {
                if let Err(e) = client(state, stream, Some(key)).await {
                    tracing::debug!("control client ended: {e:#}");
                }
            });
        }
    }
}

async fn client<S>(state: SharedState, stream: S, key: Option<String>) -> Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let parsed: Result<Value, _> = serde_json::from_str(&line);
        let (id, reply) = match parsed {
            Ok(req) => {
                let id = req.get("id").cloned().unwrap_or(Value::Null);
                if let Some(expected) = &key {
                    if req.get("key").and_then(Value::as_str) != Some(expected.as_str()) {
                        let out = json!({"id": id, "ok": false, "error": "bad key"});
                        writer.write_all(out.to_string().as_bytes()).await?;
                        writer.write_all(b"\n").await?;
                        writer.flush().await?;
                        continue;
                    }
                }
                let method = req
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
                let reply =
                    crate::logs::control(&method, &params, dispatch(&state, &method, &params))
                        .await;
                (id, reply)
            }
            Err(e) => (
                Value::Null,
                Err(anyhow::anyhow!("invalid JSON request: {e}")),
            ),
        };
        let out = match reply {
            Ok(result) => json!({"id": id, "ok": true, "result": result}),
            Err(e) => json!({"id": id, "ok": false, "error": format!("{e:#}")}),
        };
        writer.write_all(out.to_string().as_bytes()).await?;
        writer.write_all(b"\n").await?;
        writer.flush().await?;
    }
    Ok(())
}

pub async fn call(paths: &crate::paths::Paths, method: &str, params: Value) -> Result<Value> {
    #[cfg(unix)]
    {
        let path = paths.control_socket();
        let stream = UnixStream::connect(&path).await.with_context(|| {
            format!(
                "connect to {} (is `passerelle serve` running?)",
                path.display()
            )
        })?;
        let (reader, mut writer) = tokio::io::split(stream);
        let req = json!({"id": 1, "method": method, "params": params});
        writer.write_all(req.to_string().as_bytes()).await?;
        writer.write_all(b"\n").await?;
        writer.flush().await?;
        let mut lines = BufReader::new(reader).lines();
        let line = lines
            .next_line()
            .await?
            .context("daemon closed the connection without an answer")?;
        let resp: Value = serde_json::from_str(&line).context("parse control answer")?;
        if resp.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(resp.get("result").cloned().unwrap_or(Value::Null))
        } else {
            bail!(
                "{}",
                resp.get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("control call failed")
            )
        }
    }
    #[cfg(not(unix))]
    {
        let control_path = paths.control_json();
        let config: Value = serde_json::from_slice(
            &std::fs::read(&control_path)
                .with_context(|| format!("read {}", control_path.display()))?,
        )?;
        let port = config
            .get("port")
            .and_then(Value::as_u64)
            .context("control.json has no port")? as u16;
        let key = config
            .get("key")
            .and_then(Value::as_str)
            .context("control.json has no key")?
            .to_string();
        let stream = TcpStream::connect(("127.0.0.1", port)).await?;
        let (reader, mut writer) = tokio::io::split(stream);
        let req = json!({"id": 1, "method": method, "params": params, "key": key});
        writer.write_all(req.to_string().as_bytes()).await?;
        writer.write_all(b"\n").await?;
        writer.flush().await?;
        let mut lines = BufReader::new(reader).lines();
        let line = lines
            .next_line()
            .await?
            .context("daemon closed the connection without an answer")?;
        let resp: Value = serde_json::from_str(&line).context("parse control answer")?;
        if resp.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(resp.get("result").cloned().unwrap_or(Value::Null))
        } else {
            bail!(
                "{}",
                resp.get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("control call failed")
            )
        }
    }
}

fn integration(state: &SharedState) -> Result<claude::IntegrationStatus> {
    let st = state.read().expect("state lock");
    claude::status(&st.paths.claude_settings_file(), &st.config.base_url())
}

fn public_host(st: &AppState, host: &Host) -> Value {
    let (models, free) = st
        .catalog
        .get(&host.id)
        .map(|c| (c.models.len(), c.models.iter().filter(|m| m.free).count()))
        .unwrap_or((0, 0));
    json!({
        "id": host.id,
        "kind": host.kind,
        "label": host.label,
        "enabled": host.enabled,
        "auth": host.auth,
        "vibe": host.vibe,
        "base_url": host.base_url,
        "has_key": st.vault.has(&host.secret_key()),
        "models": models,
        "free_models": free,
        "last_sync": host.last_sync,
        "sync_failure": host.sync_failure,
    })
}

/// The Codex client version the model list is asked for: the backend only
/// lists the models a client of that version can run.
const CODEX_CLIENT_VERSION: &str = "1.9.0";

struct ChatGptModelInfo {
    id: String,
    label: String,
    context: u64,
    vision: bool,
    efforts: Vec<String>,
}

/// The models a ChatGPT account may use through Codex, as the backend lists
/// them for that account (`visibility: list`); the curated list when the
/// backend cannot be read.
async fn chatgpt_catalog(host_id: &str, token_json: &str) -> catalog::HostCatalog {
    let listed = async {
        let tokens: Value = serde_json::from_str(token_json).ok()?;
        let access = tokens.get("access_token")?.as_str()?;
        let mut req = reqwest::Client::new()
            .get(format!(
                "https://chatgpt.com/backend-api/codex/models?client_version={CODEX_CLIENT_VERSION}"
            ))
            .bearer_auth(access)
            .header("originator", "codex_cli_rs")
            .timeout(std::time::Duration::from_secs(30));
        if let Some(account) = tokens.get("account_id").and_then(Value::as_str) {
            req = req.header("chatgpt-account-id", account);
        }
        let resp = req.send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let body: Value = resp.json().await.ok()?;
        let models: Vec<ChatGptModelInfo> = body
            .get("models")?
            .as_array()?
            .iter()
            .filter(|m| m.get("visibility").and_then(Value::as_str) == Some("list"))
            .filter_map(|m| {
                let slug = m.get("slug")?.as_str()?.to_string();
                let name = m
                    .get("display_name")
                    .and_then(Value::as_str)
                    .unwrap_or(&slug)
                    .to_string();
                let context = m
                    .get("context_window")
                    .and_then(Value::as_u64)
                    .unwrap_or(272_000);
                let vision = m
                    .get("input_modalities")
                    .and_then(Value::as_array)
                    .is_some_and(|a| a.iter().any(|x| x == "image"));
                let efforts: Vec<String> = m
                    .get("supported_reasoning_levels")
                    .and_then(Value::as_array)
                    .map(|levels| {
                        levels
                            .iter()
                            .filter_map(|l| l.get("effort").and_then(Value::as_str))
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                Some(ChatGptModelInfo {
                    id: slug,
                    label: format!("{name} (ChatGPT)"),
                    context,
                    vision,
                    efforts,
                })
            })
            .collect();
        (!models.is_empty()).then_some(models)
    }
    .await;
    match listed {
        Some(models) => build_chatgpt_catalog(host_id, &models),
        None => oauth_openai_catalog(host_id),
    }
}

/// The curated list, for when the backend's own list cannot be read.
fn oauth_openai_catalog(host_id: &str) -> catalog::HostCatalog {
    let known: Vec<ChatGptModelInfo> = [
        ("gpt-6-luna", "GPT-6-Luna (ChatGPT)"),
        ("gpt-5.6-luna", "GPT-5.6-Luna (ChatGPT)"),
    ]
    .iter()
    .map(|(id, label)| ChatGptModelInfo {
        id: (*id).to_string(),
        label: (*label).to_string(),
        context: 272_000,
        vision: true,
        efforts: Vec::new(),
    })
    .collect();
    build_chatgpt_catalog(host_id, &known)
}

fn build_chatgpt_catalog(host_id: &str, known: &[ChatGptModelInfo]) -> catalog::HostCatalog {
    let now = crate::store::now_rfc3339();
    let models = known
        .iter()
        .map(|m| catalog::ModelRef {
            key: format!("{host_id}/{}", m.id),
            host_id: host_id.to_string(),
            upstream_id: m.id.clone(),
            label: m.label.clone(),
            context: u32::try_from(m.context).unwrap_or(u32::MAX),
            max_output: 128_000,
            tools: true,
            vision: m.vision,
            pdf: true,
            reasoning: true,
            structured_outputs: true,
            cache: catalog::CacheSupport::Automatic,
            free: false,
            pricing: catalog::Pricing::default(),
            capabilities_source: "chatgpt-oauth".into(),
            last_seen: now.clone(),
            family: m.id.clone(),
            latest: true,
            efforts: m.efforts.clone(),
            canonical_id: String::new(),
        })
        .collect();
    catalog::HostCatalog {
        fetched_at: now,
        models,
    }
}

fn save_hosts(state: &mut AppState) -> Result<()> {
    state.hosts.save(&state.paths.hosts_file())
}

fn save_vault(state: &mut AppState) -> Result<()> {
    state.vault.save(&state.paths.vault_file())
}

fn save_catalog(state: &mut AppState) -> Result<()> {
    state.catalog.save(&state.paths.models_cache())
}

/// Remember a refusal the provider itself classified, so the provider row can
/// still explain it after the toast is gone. Returns its code.
fn record_sync_failure(
    state: &SharedState,
    host_id: &str,
    error: &anyhow::Error,
) -> Option<String> {
    let failure = error
        .downcast_ref::<catalog::SyncError>()
        .map(|e| crate::hosts::SyncFailure {
            code: e.code.to_string(),
            message: e.message.clone(),
        });
    let mut st = state.write().expect("state lock");
    let host = st.hosts.get_mut(host_id)?;
    let same = host.sync_failure.as_ref().map(|f| (&f.code, &f.message))
        == failure.as_ref().map(|f| (&f.code, &f.message));
    if !same {
        host.sync_failure = failure.clone();
        let _ = save_hosts(&mut st);
    }
    failure.map(|f| f.code)
}

/// The credential a catalog sync sends for an OAuth host, refreshed the way the
/// proxy would and persisted so the next request does not refresh again.
/// Returns `None` when the stored bundle is unreadable; the sync then runs
/// without a key and the provider's own error is reported.
async fn oauth_catalog_key(
    state: &SharedState,
    client: &reqwest::Client,
    host: &Host,
) -> Option<String> {
    let raw = state
        .read()
        .expect("state lock")
        .vault
        .get(&format!("host:{}:oauth", host.id))
        .map(str::to_string);
    let persist = |bundle: String| {
        let mut st = state.write().expect("state lock");
        st.vault.set(format!("host:{}:oauth", host.id), bundle);
        let _ = save_vault(&mut st);
    };
    match host.kind {
        HostKind::Grok => {
            let tokens =
                serde_json::from_str::<crate::oauth::grok::GrokTokens>(raw.as_deref()?).ok()?;
            match crate::oauth::grok::ensure_fresh(client, &tokens).await {
                Ok(fresh) => {
                    if let Ok(saved) = serde_json::to_string(&fresh) {
                        persist(saved);
                    }
                    Some(fresh.access_token)
                }
                Err(_) => Some(tokens.access_token),
            }
        }
        HostKind::Copilot => {
            let tokens =
                serde_json::from_str::<crate::oauth::copilot::CopilotTokens>(raw.as_deref()?)
                    .ok()?;
            match crate::oauth::copilot::ensure_fresh(client, &tokens).await {
                Ok(fresh) => {
                    if let Ok(saved) = serde_json::to_string(&fresh) {
                        persist(saved);
                    }
                    Some(fresh.copilot_token)
                }
                Err(_) => Some(tokens.copilot_token),
            }
        }
        HostKind::Antigravity | HostKind::GeminiCli => {
            let credential = crate::providers::antigravity::credential(
                client,
                crate::providers::antigravity::client_for(host.kind),
                raw.as_deref(),
            )
            .await
            .ok()?;
            persist(credential.bundle.clone());
            Some(credential.access_token)
        }
        HostKind::Mistral => {
            let tokens =
                serde_json::from_str::<crate::oauth::mistral::VibeTokens>(raw.as_deref()?).ok()?;
            match crate::oauth::mistral::ensure_fresh(client, &tokens).await {
                Ok(fresh) => {
                    if let Ok(saved) = serde_json::to_string(&fresh) {
                        persist(saved);
                    }
                    Some(fresh.access_token)
                }
                Err(_) => Some(tokens.access_token),
            }
        }
        HostKind::OpenCode => {
            let tokens =
                serde_json::from_str::<crate::oauth::opencode::OpencodeTokens>(raw.as_deref()?)
                    .ok()?;
            match crate::oauth::opencode::ensure_fresh(client, &tokens).await {
                Ok(fresh) => {
                    if let Ok(saved) = serde_json::to_string(&fresh) {
                        persist(saved);
                    }
                    Some(fresh.access)
                }
                Err(_) => Some(tokens.access),
            }
        }
        _ => None,
    }
}

mod providers;

pub async fn dispatch(state: &SharedState, method: &str, params: &Value) -> Result<Value> {
    match method {
        "providers.status" => providers::status(state).await,
        "providers.probe" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .context("providers.probe needs id")?;
            providers::probe(state, id).await
        }
        "models.ranked" => {
            let st = state.read().expect("state lock");
            let effort = params
                .get("effort")
                .and_then(Value::as_str)
                .unwrap_or(&st.config.tier_rows.default_effort)
                .to_string();
            Ok(providers::ranked_models(&st, &effort))
        }
        // Put a model in /model, or take it out: the picker is the tier rows
        // plus the models picked here.
        "picker.pick" => {
            let key = params
                .get("key")
                .and_then(Value::as_str)
                .context("picker.pick needs key")?
                .to_string();
            let on = params.get("on").and_then(Value::as_bool).unwrap_or(true);
            {
                let mut st = state.write().expect("state lock");
                let st = &mut *st;
                adopt_manual_picker(&mut st.config.picker, &st.aliases);
                if on {
                    st.config.picker.overrides.insert(key, true);
                } else {
                    st.config.picker.overrides.remove(&key);
                }
                let path = st.paths.config_file();
                st.config.save(&path)?;
            }
            Box::pin(dispatch(state, "picker.apply", &json!({}))).await
        }
        "version" => Ok(json!({
            "version": crate::VERSION,
            "name": "Claude Passerelle"
        })),
        "state" => {
            let st = state.read().expect("state lock");
            let mut snapshot = st.snapshot();
            drop(st);
            snapshot["integration"] = serde_json::to_value(integration(state)?)?;
            Ok(snapshot)
        }
        // The bar's quick switch: native only, or native plus providers.
        "routing.native_only" => {
            let on = params
                .get("on")
                .and_then(Value::as_bool)
                .context("routing.native_only needs on")?;
            let mut st = state.write().expect("state lock");
            st.config.routing.native_only = on;
            st.hosts.suspended = on;
            let path = st.paths.config_file();
            st.config.save(&path)?;
            st.refresh_ranking_match();
            st.rebuild_aliases();
            Ok(json!({ "native_only": on }))
        }
        "bascule.status" => {
            let st = state.read().expect("state lock");
            Ok(crate::bascule::status(&st))
        }
        "bascule.set" => {
            let on = params
                .get("enabled")
                .and_then(Value::as_bool)
                .context("bascule.set needs enabled")?;
            let mut st = state.write().expect("state lock");
            st.config.bascule.enabled = on;
            let path = st.paths.config_file();
            st.config.save(&path)?;
            Ok(crate::bascule::status(&st))
        }
        "settings.get" => {
            let st = state.read().expect("state lock");
            Ok(serde_json::to_value(&st.config)?)
        }
        "settings.set" => {
            let value = params
                .get("settings")
                .cloned()
                .unwrap_or_else(|| params.clone());
            let mut next: Settings =
                serde_json::from_value(value).context("invalid settings payload")?;
            next.normalize();
            {
                let st = state.read().expect("state lock");
                next.save(&st.paths.config_file())?;
            }
            let mut st = state.write().expect("state lock");
            st.hosts.suspended = next.routing.native_only;
            st.config = next.clone();
            st.rebuild_aliases();
            Ok(serde_json::to_value(next)?)
        }
        "settings.paths" => {
            let st = state.read().expect("state lock");
            Ok(json!({
                "config": st.paths.config.display().to_string(),
                "config_file": st.paths.config_file().display().to_string(),
                "state": st.paths.state.display().to_string(),
                "claude_config": st.paths.claude_config.display().to_string(),
                "claude_settings": st.paths.claude_settings_file().display().to_string(),
                "socket": st.paths.control_socket().display().to_string(),
            }))
        }
        "integration.status" => Ok(serde_json::to_value(integration(state)?)?),
        "integration.install" | "integration.repair" => {
            let build = {
                let st = state.read().expect("state lock");
                st.build_picker()
            };
            let (path, base_url, auto_mode, bypass) = {
                let st = state.read().expect("state lock");
                (
                    st.paths.claude_settings_file(),
                    st.config.base_url(),
                    st.config.safety.auto_mode_native,
                    st.config.safety.bypass_permissions,
                )
            };
            let model_settings: Map<String, Value> = build
                .model_settings
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            claude::install(
                &path,
                &base_url,
                &build.rows,
                &model_settings,
                auto_mode,
                bypass,
            )?;
            {
                let mut st = state.write().expect("state lock");
                st.aliases = build.aliases;
                st.save_names();
                // A default model saved under an id from before 0.2 follows
                // its row to the new name.
                if let Some(new) = claude::default_model(&path)?.and_then(|m| st.renamed_alias(&m))
                {
                    claude::set_default_model(&path, &new)?;
                }
            }
            Ok(serde_json::to_value(integration(state)?)?)
        }
        "integration.uninstall" => {
            let (path, base_url) = {
                let st = state.read().expect("state lock");
                (st.paths.claude_settings_file(), st.config.base_url())
            };
            claude::uninstall(&path, &base_url)?;
            Ok(serde_json::to_value(integration(state)?)?)
        }
        m if m.starts_with("mod.") => crate::claude_mod::dispatch(state, m, params).await,
        "hosts.list" => {
            let st = state.read().expect("state lock");
            let hosts: Vec<Value> = st.hosts.hosts.iter().map(|h| public_host(&st, h)).collect();
            Ok(json!(hosts))
        }
        "hosts.presets" => {
            let presets: Vec<Value> = crate::hosts::catalog::PRESETS
                .iter()
                .map(|preset| {
                    json!({
                        "key": preset.key,
                        "label": preset.label,
                        "kind": preset.kind,
                        "base_url": preset.base_url,
                        "auth_header": preset.auth_header,
                    })
                })
                .collect();
            Ok(json!(presets))
        }
        "integrations.list" => {
            let integrations: Vec<Value> = crate::integrations::INTEGRATIONS
                .iter()
                .map(|integration| {
                    json!({
                        "key": integration.key,
                        "label": integration.label,
                        "section": integration.section,
                        "kind": integration.kind,
                        "auth": integration.auth,
                        "base_url": integration.base_url,
                        "cache": integration.cache,
                        "invalidators": integration.invalidators,
                        "status": integration.status,
                        "provider": integration.provider,
                        "note": integration.note,
                    })
                })
                .collect();
            Ok(json!(integrations))
        }
        "hosts.add" => {
            // A preset key ("groq", "zai", …) fills in the kind, base URL and
            // credential header, so adding a provider is one call.
            let preset = params
                .get("preset")
                .and_then(Value::as_str)
                .and_then(crate::hosts::catalog::find);
            let kind: HostKind = match preset {
                Some(preset) => preset.kind,
                None => serde_json::from_value(
                    params
                        .get("kind")
                        .cloned()
                        .context("hosts.add needs kind")?,
                )
                .context("invalid host kind")?,
            };
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| preset.map(|preset| preset.label.to_string()))
                .unwrap_or_else(|| kind.label().to_string());
            let mut host = match preset {
                Some(preset) => crate::hosts::catalog::host_for(preset, &label),
                None => Host::new(kind, label),
            };
            if let Some(base) = params
                .get("base_url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                host.base_url = Some(base.to_string());
            }
            if let Some(enabled) = params.get("enabled").and_then(Value::as_bool) {
                host.enabled = enabled;
            }
            if params.get("vibe").and_then(Value::as_bool).unwrap_or(false) {
                host.vibe = true;
            }
            // The subscription, before the first sync: a plan with its own
            // address must list its models there, with its own key.
            if let Some(plan) = params
                .get("plan")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|p| !p.is_empty())
            {
                host.plan = Some(plan.to_string());
                host.follow_plan();
            }
            if let Some(headers) = params.get("headers").and_then(Value::as_object) {
                for (name, value) in headers {
                    if let Some(value) = value.as_str() {
                        if !value.trim().is_empty() {
                            host.headers.insert(name.clone(), value.trim().to_string());
                        }
                    }
                }
            }
            let api_key = params
                .get("api_key")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            {
                let mut st = state.write().expect("state lock");
                if let Some(key) = &api_key {
                    st.vault.set(host.secret_key(), key.clone());
                    save_vault(&mut st)?;
                }
                st.hosts.upsert(host.clone());
                save_hosts(&mut st)?;
            }

            let mut sync = json!({"ok": false, "count": 0, "error": "not synced"});
            if host.kind != HostKind::AnthropicNative {
                let client = reqwest::Client::new();
                match catalog::sync_host(&client, &host, api_key.as_deref()).await {
                    Ok(cat) => {
                        let count = cat.models.len();
                        let mut st = state.write().expect("state lock");
                        st.catalog.put(host.id.clone(), cat);
                        save_catalog(&mut st)?;
                        if let Some(h) = st.hosts.get_mut(&host.id) {
                            h.sync_failure = None;
                            h.touch_sync();
                        }
                        save_hosts(&mut st)?;
                        st.rebuild_aliases();
                        sync = json!({"ok": true, "count": count});
                    }
                    Err(e) => {
                        let code = record_sync_failure(state, &host.id, &e);
                        sync = json!({"ok": false, "count": 0,
                                      "error": format!("{e:#}"), "code": code});
                    }
                }
            }
            let st = state.read().expect("state lock");
            let host_json = st
                .hosts
                .get(&host.id)
                .map(|h| public_host(&st, h))
                .unwrap_or(Value::Null);
            Ok(json!({"host": host_json, "sync": sync}))
        }
        "hosts.update" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .context("hosts.update needs id")?;
            let mut st = state.write().expect("state lock");
            let (secret_key, updated) = {
                let host = st
                    .hosts
                    .get_mut(id)
                    .with_context(|| format!("unknown host {id}"))?;
                if let Some(label) = params.get("label").and_then(Value::as_str) {
                    host.label = label.to_string();
                }
                if let Some(enabled) = params.get("enabled").and_then(Value::as_bool) {
                    host.enabled = enabled;
                }
                if let Some(plan) = params.get("plan") {
                    host.plan = plan
                        .as_str()
                        .map(str::trim)
                        .filter(|p| !p.is_empty())
                        .map(str::to_string);
                    host.follow_plan();
                }
                if let Some(base) = params.get("base_url").and_then(Value::as_str) {
                    host.base_url = if base.trim().is_empty() {
                        None
                    } else {
                        Some(base.trim().to_string())
                    };
                }
                if let Some(headers) = params.get("headers").and_then(Value::as_object) {
                    for (name, value) in headers {
                        if let Some(value) = value.as_str() {
                            if !value.trim().is_empty() {
                                host.headers.insert(name.clone(), value.trim().to_string());
                            }
                        }
                    }
                }
                (host.secret_key(), host.clone())
            };
            if let Some(key) = params.get("api_key").and_then(Value::as_str) {
                if key.trim().is_empty() {
                    st.vault.remove(&secret_key);
                } else {
                    st.vault.set(secret_key, key.trim().to_string());
                }
                save_vault(&mut st)?;
            }
            if params.get("plan").is_some() {
                // A plan chosen on the account replaces one declared for the
                // whole provider before plans moved onto accounts.
                if let Some(key) = updated.provider_key() {
                    st.config.plans.retain(|p| p.provider_key != key);
                    let path = st.paths.config_file();
                    st.config.save(&path)?;
                }
            }
            save_hosts(&mut st)?;
            st.rebuild_aliases();
            Ok(public_host(&st, &updated))
        }
        "hosts.remove" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .context("hosts.remove needs id")?;
            let mut st = state.write().expect("state lock");
            let removed = st
                .hosts
                .remove(id)
                .with_context(|| format!("unknown host {id}"))?;
            st.vault.remove(&removed.secret_key());
            st.catalog.hosts.remove(id);
            save_hosts(&mut st)?;
            save_vault(&mut st)?;
            save_catalog(&mut st)?;
            st.rebuild_aliases();
            Ok(json!({"removed": removed.id}))
        }
        "auth.copilot.start" => {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()?;
            let start = crate::oauth::copilot::start(&client).await?;
            Ok(json!({
                "verification_url": start.verification_url,
                "user_code": start.user_code,
                "start": start,
            }))
        }
        "auth.copilot.finish" => {
            let start: crate::oauth::device::DeviceStart = serde_json::from_value(
                params
                    .get("start")
                    .cloned()
                    .context("auth.copilot.finish needs start")?,
            )
            .context("invalid device start payload")?;
            let host_id = params
                .get("host_id")
                .and_then(Value::as_str)
                .context("auth.copilot.finish needs host_id")?;
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()?;
            let tokens = crate::oauth::copilot::finish(&client, &start).await?;
            let token_json = serde_json::to_string(&tokens)?;
            {
                let mut st = state.write().expect("state lock");
                st.vault.set(format!("host:{host_id}:oauth"), token_json);
                if let Some(host) = st.hosts.get_mut(host_id) {
                    host.auth = "oauth".into();
                    if let Some(api_base) = tokens.api_base.as_deref() {
                        if host
                            .base_url
                            .as_deref()
                            .is_none_or(|u| u == "https://api.githubcopilot.com")
                        {
                            host.base_url = Some(api_base.to_string());
                        }
                    }
                }
                save_vault(&mut st)?;
                save_hosts(&mut st)?;
            }
            let client = reqwest::Client::new();
            let host = {
                let st = state.read().expect("state lock");
                st.hosts.get(host_id).cloned().context("unknown host")?
            };
            let sync = catalog::sync_host(&client, &host, Some(&tokens.copilot_token)).await;
            let count = match sync {
                Ok(cat) => {
                    let count = cat.models.len();
                    let mut st = state.write().expect("state lock");
                    st.catalog.put(host_id.to_string(), cat);
                    if let Some(h) = st.hosts.get_mut(host_id) {
                        h.touch_sync();
                    }
                    save_hosts(&mut st)?;
                    save_catalog(&mut st)?;
                    count
                }
                Err(_) => 0,
            };
            let mut st = state.write().expect("state lock");
            st.rebuild_aliases();
            Ok(json!({"ok": true, "models": count}))
        }
        "auth.codebuddy.start" => {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()?;
            let start = crate::oauth::codebuddy::start(&client).await?;
            Ok(json!({
                "verification_url": start.verification_url,
                "user_code": start.state,
                "start": start,
            }))
        }
        "auth.codebuddy.finish" => {
            let start: crate::oauth::codebuddy::CodeBuddyStart = serde_json::from_value(
                params
                    .get("start")
                    .cloned()
                    .context("auth.codebuddy.finish needs start")?,
            )
            .context("invalid CodeBuddy start payload")?;
            let host_id = params
                .get("host_id")
                .and_then(Value::as_str)
                .context("auth.codebuddy.finish needs host_id")?;
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(180))
                .build()?;
            let tokens = crate::oauth::codebuddy::poll(&client, &start).await?;
            let token_json = serde_json::to_string(&tokens)?;
            let host = {
                let mut st = state.write().expect("state lock");
                st.vault.set(format!("host:{host_id}:oauth"), token_json);
                if let Some(host) = st.hosts.get_mut(host_id) {
                    host.auth = "oauth".into();
                }
                save_vault(&mut st)?;
                save_hosts(&mut st)?;
                st.hosts.get(host_id).cloned().context("unknown host")?
            };
            let client = reqwest::Client::new();
            let count = match catalog::sync_host(&client, &host, Some(&tokens.access_token)).await {
                Ok(cat) => {
                    let count = cat.models.len();
                    let mut st = state.write().expect("state lock");
                    st.catalog.put(host_id.to_string(), cat);
                    save_catalog(&mut st)?;
                    count
                }
                Err(e) => {
                    return Ok(json!({"ok": false, "error": format!("{e:#}")}));
                }
            };
            let mut st = state.write().expect("state lock");
            st.rebuild_aliases();
            Ok(json!({"ok": true, "models": count}))
        }
        // Adopt the Google login a Code Assist CLI already holds: Antigravity's
        // keyring bundle (or its exported file), or the Gemini CLI's
        // `~/.gemini/oauth_creds.json`. The host kind decides which one.
        "auth.antigravity.import" | "auth.gemini.import" => {
            let host_id = params
                .get("host_id")
                .and_then(Value::as_str)
                .context("auth.antigravity.import needs host_id")?;
            let host = {
                let st = state.read().expect("state lock");
                st.hosts.get(host_id).cloned().context("unknown host")?
            };
            let source = crate::providers::antigravity::client_for(host.kind);
            if !matches!(host.kind, HostKind::Antigravity | HostKind::GeminiCli) {
                bail!("{} is not a Google Code Assist host", host.label);
            }
            let client = reqwest::Client::new();
            // No stored bundle on purpose: this call is what adopts the CLI's
            // session, refreshing it with the CLI's own installed-app client.
            let credential =
                crate::providers::antigravity::credential(&client, source, None).await?;
            {
                let mut st = state.write().expect("state lock");
                st.vault
                    .set(format!("host:{host_id}:oauth"), credential.bundle.clone());
                if let Some(host) = st.hosts.get_mut(host_id) {
                    host.auth = "oauth".into();
                }
                save_vault(&mut st)?;
                save_hosts(&mut st)?;
            }
            let count =
                match catalog::sync_host(&client, &host, Some(&credential.access_token)).await {
                    Ok(cat) => {
                        let count = cat.models.len();
                        let mut st = state.write().expect("state lock");
                        st.catalog.put(host_id.to_string(), cat);
                        save_catalog(&mut st)?;
                        count
                    }
                    Err(e) => return Ok(json!({"ok": false, "error": format!("{e:#}")})),
                };
            let mut st = state.write().expect("state lock");
            st.rebuild_aliases();
            Ok(json!({"ok": true, "models": count}))
        }
        "auth.grok.import" => {
            let host_id = params
                .get("host_id")
                .and_then(Value::as_str)
                .context("auth.grok.import needs host_id")?;
            let client = reqwest::Client::new();
            let imported = match crate::oauth::grok::cli_session() {
                crate::oauth::grok::CliSession::Xai(tokens) => tokens,
                crate::oauth::grok::CliSession::CursorOnly => bail!(
                    "the Grok CLI is signed in through Cursor, whose session cannot serve third-party tools; run `grok login --oauth` for its xAI sign-in, or use an xAI API key"
                ),
                crate::oauth::grok::CliSession::Missing => {
                    bail!("no Grok CLI session found; run `grok login` first")
                }
            };
            // The CLI may have left an expired token; refresh it now so the
            // first request does not fail and the bundle gains its expiry.
            // A rejected refresh means the CLI's own session is gone: say so
            // instead of storing a dead token.
            let tokens = crate::oauth::grok::ensure_fresh(&client, &imported)
                .await
                .context("the Grok CLI session is expired and could not be refreshed; run `grok login` again")?;
            let token_json = serde_json::to_string(&tokens)?;
            {
                let mut st = state.write().expect("state lock");
                st.vault.set(format!("host:{host_id}:oauth"), token_json);
                if let Some(host) = st.hosts.get_mut(host_id) {
                    host.auth = "oauth".into();
                }
                save_vault(&mut st)?;
                save_hosts(&mut st)?;
            }
            let host = {
                let st = state.read().expect("state lock");
                st.hosts.get(host_id).cloned().context("unknown host")?
            };
            let count = match catalog::sync_host(&client, &host, Some(&tokens.access_token)).await {
                Ok(cat) => {
                    let count = cat.models.len();
                    let mut st = state.write().expect("state lock");
                    st.catalog.put(host_id.to_string(), cat);
                    if let Some(h) = st.hosts.get_mut(host_id) {
                        h.sync_failure = None;
                        h.touch_sync();
                    }
                    save_catalog(&mut st)?;
                    save_hosts(&mut st)?;
                    count
                }
                Err(e) => {
                    let code = record_sync_failure(state, host_id, &e);
                    return Ok(json!({"ok": false, "error": format!("{e:#}"), "code": code}));
                }
            };
            let mut st = state.write().expect("state lock");
            st.rebuild_aliases();
            Ok(json!({"ok": true, "imported": true, "models": count}))
        }
        "auth.grok.start" => {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()?;
            let start = crate::oauth::grok::start(&client).await?;
            Ok(json!({
                "verification_url": start.verification_url,
                "user_code": start.user_code,
                "start": start,
            }))
        }
        "auth.grok.finish" => {
            let start: crate::oauth::device::DeviceStart = serde_json::from_value(
                params
                    .get("start")
                    .cloned()
                    .context("auth.grok.finish needs start")?,
            )
            .context("invalid device start payload")?;
            let host_id = params
                .get("host_id")
                .and_then(Value::as_str)
                .context("auth.grok.finish needs host_id")?;
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()?;
            let tokens = crate::oauth::grok::finish(&client, &start).await?;
            let token_json = serde_json::to_string(&tokens)?;
            {
                let mut st = state.write().expect("state lock");
                st.vault.set(format!("host:{host_id}:oauth"), token_json);
                if let Some(host) = st.hosts.get_mut(host_id) {
                    host.auth = "oauth".into();
                }
                save_vault(&mut st)?;
                save_hosts(&mut st)?;
            }
            let host = {
                let st = state.read().expect("state lock");
                st.hosts.get(host_id).cloned().context("unknown host")?
            };
            let client = reqwest::Client::new();
            let count = match catalog::sync_host(&client, &host, Some(&tokens.access_token)).await {
                Ok(cat) => {
                    let count = cat.models.len();
                    let mut st = state.write().expect("state lock");
                    st.catalog.put(host_id.to_string(), cat);
                    if let Some(h) = st.hosts.get_mut(host_id) {
                        h.sync_failure = None;
                        h.touch_sync();
                    }
                    save_catalog(&mut st)?;
                    save_hosts(&mut st)?;
                    count
                }
                Err(e) => {
                    let code = record_sync_failure(state, host_id, &e);
                    return Ok(json!({"ok": false, "error": format!("{e:#}"), "code": code}));
                }
            };
            let mut st = state.write().expect("state lock");
            st.rebuild_aliases();
            Ok(json!({"ok": true, "models": count}))
        }
        // Adopt the Mistral Vibe CLI's own sign-in: its API key first (OS
        // keyring, environment, `~/.vibe/.env`), else the OIDC session from
        // its token store, refreshed when needed. Vibe-provisioned keys bill
        // the Vibe subscription only when requests carry
        // `metadata.call_source` (see providers::openai).
        "auth.mistral.import" => {
            let host_id = params
                .get("host_id")
                .and_then(Value::as_str)
                .context("auth.mistral.import needs host_id")?;
            let host = {
                let st = state.read().expect("state lock");
                st.hosts
                    .get(host_id)
                    .cloned()
                    .with_context(|| format!("unknown host {host_id}"))?
            };
            if host.kind != HostKind::Mistral {
                bail!("host {host_id} is not a Mistral host");
            }
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()
                .context("build Mistral HTTP client")?;
            let (key, mode, source) = if let Some((key, source)) =
                crate::oauth::mistral::cli_api_key()
            {
                let mut st = state.write().expect("state lock");
                st.vault.set(host.secret_key(), key.clone());
                st.vault.remove(&format!("host:{host_id}:oauth"));
                if let Some(h) = st.hosts.get_mut(host_id) {
                    h.auth = "vault".into();
                    h.vibe = true;
                    h.sync_failure = None;
                }
                save_vault(&mut st)?;
                save_hosts(&mut st)?;
                (key, "api_key", source)
            } else {
                let (tokens, source) = crate::oauth::mistral::cli_tokens().context(
                    "no Mistral Vibe sign-in found; run `vibe` and sign in, or set MISTRAL_API_KEY",
                )?;
                let fresh = crate::oauth::mistral::ensure_fresh(&client, &tokens)
                        .await
                        .context("the Mistral Vibe session is expired and could not be refreshed; sign in with `vibe` again")?;
                let mut st = state.write().expect("state lock");
                st.vault.set(
                    format!("host:{host_id}:oauth"),
                    serde_json::to_string(&fresh)?,
                );
                st.vault.remove(&host.secret_key());
                if let Some(h) = st.hosts.get_mut(host_id) {
                    h.auth = "oauth".into();
                    h.vibe = true;
                    h.sync_failure = None;
                }
                save_vault(&mut st)?;
                save_hosts(&mut st)?;
                (fresh.access_token, "oauth", source)
            };
            let count = match catalog::sync_host(&client, &host, Some(&key)).await {
                Ok(cat) => {
                    let count = cat.models.len();
                    let mut st = state.write().expect("state lock");
                    st.catalog.put(host_id.to_string(), cat);
                    if let Some(h) = st.hosts.get_mut(host_id) {
                        h.sync_failure = None;
                        h.touch_sync();
                    }
                    save_catalog(&mut st)?;
                    save_hosts(&mut st)?;
                    count
                }
                Err(e) => {
                    let code = record_sync_failure(state, host_id, &e);
                    return Ok(json!({"ok": false, "error": format!("{e:#}"), "code": code}));
                }
            };
            let mut st = state.write().expect("state lock");
            st.rebuild_aliases();
            Ok(json!({"ok": true, "mode": mode, "source": source, "models": count}))
        }
        // Adopt the OpenCode account the CLI already holds: its device-login
        // session (refreshed on the same endpoint the CLI uses), or the API key
        // typed into it. The account token is what bills Zen and Go; a plain
        // key is a different thing.
        "auth.opencode.import" => {
            let host_id = params
                .get("host_id")
                .and_then(Value::as_str)
                .context("auth.opencode.import needs host_id")?;
            let host = {
                let st = state.read().expect("state lock");
                st.hosts
                    .get(host_id)
                    .cloned()
                    .with_context(|| format!("unknown host {host_id}"))?
            };
            if host.kind != HostKind::OpenCode {
                bail!("host {host_id} is not an OpenCode host");
            }
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()
                .context("build OpenCode HTTP client")?;
            let (credential, source) = crate::oauth::opencode::cli_credential().context(
                "no OpenCode sign-in found; run `opencode` and sign in, or add an API key",
            )?;
            let (key, mode) = match credential {
                crate::oauth::opencode::Credential::Key(key) => {
                    let mut st = state.write().expect("state lock");
                    st.vault.set(host.secret_key(), key.clone());
                    st.vault.remove(&format!("host:{host_id}:oauth"));
                    if let Some(h) = st.hosts.get_mut(host_id) {
                        h.auth = "vault".into();
                        h.sync_failure = None;
                    }
                    save_vault(&mut st)?;
                    save_hosts(&mut st)?;
                    (key, "api_key")
                }
                crate::oauth::opencode::Credential::OAuth(tokens) => {
                    let fresh = crate::oauth::opencode::ensure_fresh(&client, &tokens)
                        .await
                        .context("the OpenCode session expired and could not be refreshed; run `opencode` again")?;
                    let mut st = state.write().expect("state lock");
                    st.vault.set(
                        format!("host:{host_id}:oauth"),
                        serde_json::to_string(&fresh)?,
                    );
                    st.vault.remove(&host.secret_key());
                    if let Some(h) = st.hosts.get_mut(host_id) {
                        h.auth = "oauth".into();
                        h.sync_failure = None;
                    }
                    save_vault(&mut st)?;
                    save_hosts(&mut st)?;
                    (fresh.access, "oauth")
                }
            };
            let count = match catalog::sync_host(&client, &host, Some(&key)).await {
                Ok(cat) => {
                    let count = cat.models.len();
                    let mut st = state.write().expect("state lock");
                    st.catalog.put(host_id.to_string(), cat);
                    if let Some(h) = st.hosts.get_mut(host_id) {
                        h.sync_failure = None;
                        h.touch_sync();
                    }
                    save_catalog(&mut st)?;
                    save_hosts(&mut st)?;
                    count
                }
                Err(e) => {
                    let code = record_sync_failure(state, host_id, &e);
                    return Ok(json!({"ok": false, "error": format!("{e:#}"), "code": code}));
                }
            };
            let mut st = state.write().expect("state lock");
            st.rebuild_aliases();
            Ok(json!({"ok": true, "mode": mode, "source": source, "models": count}))
        }
        "auth.openai" | "auth.openai.import" => {
            let host_id = params
                .get("host_id")
                .and_then(Value::as_str)
                .context("auth.openai needs host_id")?;
            let host = {
                let st = state.read().expect("state lock");
                st.hosts
                    .get(host_id)
                    .cloned()
                    .with_context(|| format!("unknown host {host_id}"))?
            };
            if host.kind != HostKind::OpenAI {
                bail!("host {host_id} is not an OpenAI host");
            }
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()
                .context("build OAuth HTTP client")?;
            let tokens = if method == "auth.openai.import" {
                let imported = crate::oauth::openai::from_cli_auth()
                    .context("no Codex CLI session found; run `codex login` first")?;
                if !imported.access_token.is_empty() && crate::oauth::openai::is_expired(&imported)
                {
                    crate::oauth::openai::ensure_fresh(&client, &imported)
                        .await
                        .context("the Codex CLI session is expired and could not be refreshed; run `codex login` again")?
                } else {
                    imported
                }
            } else {
                crate::oauth::openai::login(&client).await?
            };
            let api_ok = match &tokens.api_key {
                Some(key) => crate::oauth::openai::probe_api_key(&client, key).await,
                None => false,
            };
            let token_key = format!("host:{host_id}:oauth");
            let token_json = serde_json::to_string(&tokens)?;

            if api_ok {
                let key = tokens.api_key.clone().unwrap_or_default();
                {
                    let mut st = state.write().expect("state lock");
                    st.vault.set(token_key, token_json);
                    st.vault.set(host.secret_key(), key.clone());
                    if let Some(h) = st.hosts.get_mut(host_id) {
                        h.auth = "vault".into();
                    }
                    save_vault(&mut st)?;
                    save_hosts(&mut st)?;
                }
                let sync = catalog::sync_host(&client, &host, Some(&key)).await;
                let mut st = state.write().expect("state lock");
                let models = match sync {
                    Ok(cat) => {
                        let count = cat.models.len();
                        st.catalog.put(host_id.to_string(), cat);
                        if let Some(h) = st.hosts.get_mut(host_id) {
                            h.touch_sync();
                        }
                        save_catalog(&mut st)?;
                        save_hosts(&mut st)?;
                        count
                    }
                    Err(_) => 0,
                };
                st.rebuild_aliases();
                Ok(json!({
                    "mode": "api_key",
                    "account_id": tokens.account_id,
                    "models": models,
                }))
            } else {
                let oauth_catalog = chatgpt_catalog(host_id, &token_json).await;
                let mut st = state.write().expect("state lock");
                st.vault.set(token_key, token_json);
                if let Some(h) = st.hosts.get_mut(host_id) {
                    h.auth = "oauth".into();
                }
                let count = oauth_catalog.models.len();
                st.catalog.put(host_id.to_string(), oauth_catalog);
                if let Some(h) = st.hosts.get_mut(host_id) {
                    h.touch_sync();
                }
                save_vault(&mut st)?;
                save_hosts(&mut st)?;
                save_catalog(&mut st)?;
                st.rebuild_aliases();
                Ok(json!({
                    "mode": "oauth",
                    "account_id": tokens.account_id,
                    "models": count,
                    "note": "ChatGPT OAuth uses the Codex Responses adapter."
                }))
            }
        }
        "catalog.sync" => {
            let only = params.get("id").and_then(Value::as_str).map(str::to_string);
            let client = reqwest::Client::new();
            let hosts = {
                let st = state.read().expect("state lock");
                st.hosts.clone()
            };
            let vault = {
                let st = state.read().expect("state lock");
                st.vault.clone()
            };
            let mut results = Vec::new();
            for host in hosts.hosts.iter().filter(|h| h.enabled) {
                if host.kind == HostKind::AnthropicNative {
                    continue;
                }
                if only.as_deref().is_some_and(|id| id != host.id) {
                    continue;
                }
                // ChatGPT OAuth reads the account's own Codex model list;
                // refresh an expired token first so sync does not silently fall
                // back to the curated list.
                if host.auth == "oauth" && host.kind == HostKind::OpenAI {
                    let token = vault
                        .get(&format!("host:{}:oauth", host.id))
                        .map(str::to_string);
                    let count = match token {
                        Some(raw) => {
                            let effective = match serde_json::from_str::<
                                crate::oauth::openai::OpenAITokens,
                            >(&raw)
                            {
                                Ok(tokens) => {
                                    match crate::oauth::openai::ensure_fresh(&client, &tokens).await
                                    {
                                        Ok(fresh) if fresh.access_token != tokens.access_token => {
                                            let saved = serde_json::to_string(&fresh)
                                                .unwrap_or(raw.clone());
                                            let mut st = state.write().expect("state lock");
                                            st.vault.set(
                                                format!("host:{}:oauth", host.id),
                                                saved.clone(),
                                            );
                                            let _ = save_vault(&mut st);
                                            saved
                                        }
                                        _ => raw,
                                    }
                                }
                                Err(_) => raw,
                            };
                            let fresh = chatgpt_catalog(&host.id, &effective).await;
                            let count = fresh.models.len();
                            let mut st = state.write().expect("state lock");
                            st.catalog.put(host.id.clone(), fresh);
                            if let Some(h) = st.hosts.get_mut(&host.id) {
                                h.touch_sync();
                            }
                            let _ = save_catalog(&mut st);
                            let _ = save_hosts(&mut st);
                            st.rebuild_aliases();
                            count
                        }
                        None => 0,
                    };
                    results.push(json!({
                        "host_id": host.id,
                        "ok": true,
                        "count": count,
                        "error": null
                    }));
                    continue;
                }
                let oauth_key = if host.auth == "oauth" {
                    oauth_catalog_key(state, &client, host).await
                } else {
                    None
                };
                let key = oauth_key.or_else(|| vault.get(&host.secret_key()).map(str::to_string));
                match catalog::sync_host(&client, host, key.as_deref()).await {
                    Ok(cat) => {
                        let count = cat.models.len();
                        let mut st = state.write().expect("state lock");
                        st.catalog.put(host.id.clone(), cat);
                        if let Some(h) = st.hosts.get_mut(&host.id) {
                            h.sync_failure = None;
                            h.touch_sync();
                        }
                        save_catalog(&mut st)?;
                        save_hosts(&mut st)?;
                        results.push(
                            json!({"host_id": host.id, "ok": true, "count": count, "error": null}),
                        );
                    }
                    Err(e) => {
                        let code = record_sync_failure(state, &host.id, &e);
                        results.push(json!({
                            "host_id": host.id,
                            "ok": false,
                            "count": 0,
                            "error": format!("{e:#}"),
                            "code": code,
                        }));
                    }
                }
            }
            let mut st = state.write().expect("state lock");
            st.rebuild_aliases();
            Ok(json!({
                "results": results,
                "models": st.catalog.model_count(),
                "aliases": st.aliases.len(),
            }))
        }
        "catalog.list" => {
            let host_filter = params.get("host_id").and_then(Value::as_str);
            let query = params
                .get("query")
                .and_then(Value::as_str)
                .map(|s| s.to_ascii_lowercase());
            let free_only = params.get("free").and_then(Value::as_bool).unwrap_or(false);
            let tools_only = params
                .get("tools")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let min_context = params
                .get("min_context")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32;
            let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(1000) as usize;
            // Listing mode: `latest` keeps one row per model family, `all`
            // shows every checkpoint the provider exposes.
            let latest_only = match params.get("latest").and_then(Value::as_str) {
                Some("all") => false,
                Some(_) => true,
                None => true,
            };
            let st = state.read().expect("state lock");
            let mut out = Vec::new();
            for host in &st.hosts.hosts {
                if host_filter.is_some_and(|id| id != host.id) {
                    continue;
                }
                let Some(cat) = st.catalog.get(&host.id) else {
                    continue;
                };
                for m in &cat.models {
                    if latest_only && !m.latest {
                        continue;
                    }
                    if free_only && !m.free {
                        continue;
                    }
                    if tools_only && !m.tools {
                        continue;
                    }
                    if m.context < min_context {
                        continue;
                    }
                    if let Some(q) = &query {
                        if !m.label.to_ascii_lowercase().contains(q)
                            && !m.upstream_id.to_ascii_lowercase().contains(q)
                        {
                            continue;
                        }
                    }
                    out.push(json!({
                        "key": m.key,
                        "host_id": m.host_id,
                        "host_label": host.label,
                        "id": m.upstream_id,
                        "label": m.label,
                        "context": m.context,
                        "max_output": m.max_output,
                        "tools": m.tools,
                        "vision": m.vision,
                        "pdf": m.pdf,
                        "reasoning": m.reasoning,
                        "structured_outputs": m.structured_outputs,
                        "free": m.free,
                        "pricing": m.pricing,
                        "cache": m.cache,
                        "family": m.family,
                        "latest": m.latest,
                    }));
                    if out.len() >= limit {
                        return Ok(json!({"models": out, "count": out.len()}));
                    }
                }
            }
            Ok(json!({"models": out, "count": out.len()}))
        }
        "picker.get" => {
            let st = state.read().expect("state lock");
            Ok(serde_json::to_value(&st.config.picker)?)
        }
        "picker.set" => {
            let picker: PickerProjection = serde_json::from_value(
                params
                    .get("picker")
                    .cloned()
                    .context("picker.set needs picker")?,
            )
            .context("invalid picker payload")?;
            let mut st = state.write().expect("state lock");
            st.config.picker = picker;
            st.config.save(&st.paths.config_file())?;
            st.rebuild_aliases();
            Ok(json!({"picker": st.config.picker, "aliases": st.aliases.len()}))
        }
        "picker.preview" => {
            let st = state.read().expect("state lock");
            let build = st.build_picker();
            Ok(json!({
                "rows": build.rows,
                "model_settings": build.model_settings,
                "aliases": build.aliases.values().map(|a| json!({
                    "alias": a.alias,
                    "key": a.key,
                    "upstream_id": a.upstream_id,
                    "label": a.label,
                    "context": a.context,
                })).collect::<Vec<_>>(),
            }))
        }
        "picker.apply" => {
            let build = {
                let st = state.read().expect("state lock");
                st.build_picker()
            };
            let (path, base_url, auto_mode, bypass) = {
                let st = state.read().expect("state lock");
                (
                    st.paths.claude_settings_file(),
                    st.config.base_url(),
                    st.config.safety.auto_mode_native,
                    st.config.safety.bypass_permissions,
                )
            };
            let model_settings: Map<String, Value> = build
                .model_settings
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            claude::install(
                &path,
                &base_url,
                &build.rows,
                &model_settings,
                auto_mode,
                bypass,
            )?;
            {
                let mut st = state.write().expect("state lock");
                st.aliases = build.aliases;
                st.save_names();
                // A default model saved under an id from before 0.2 follows
                // its row to the new name.
                if let Some(new) = claude::default_model(&path)?.and_then(|m| st.renamed_alias(&m))
                {
                    claude::set_default_model(&path, &new)?;
                }
            }
            Ok(json!({
                "applied": true,
                "rows": build.rows.len(),
                "integration": integration(state)?,
            }))
        }
        "safety.get" => {
            let st = state.read().expect("state lock");
            Ok(serde_json::to_value(&st.config.safety)?)
        }
        "safety.set" => {
            {
                let mut st = state.write().expect("state lock");
                if let Some(v) = params.get("auto_mode_native").and_then(Value::as_bool) {
                    st.config.safety.auto_mode_native = v;
                }
                if let Some(v) = params.get("bypass_permissions").and_then(Value::as_bool) {
                    st.config.safety.bypass_permissions = v;
                }
                st.config.save(&st.paths.config_file())?;
            }
            let build = {
                let st = state.read().expect("state lock");
                st.build_picker()
            };
            let (path, base_url, auto_mode, bypass) = {
                let st = state.read().expect("state lock");
                (
                    st.paths.claude_settings_file(),
                    st.config.base_url(),
                    st.config.safety.auto_mode_native,
                    st.config.safety.bypass_permissions,
                )
            };
            let model_settings: Map<String, Value> = build
                .model_settings
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            claude::install(
                &path,
                &base_url,
                &build.rows,
                &model_settings,
                auto_mode,
                bypass,
            )?;
            {
                let mut st = state.write().expect("state lock");
                st.aliases = build.aliases;
                st.save_names();
                // A default model saved under an id from before 0.2 follows
                // its row to the new name.
                if let Some(new) = claude::default_model(&path)?.and_then(|m| st.renamed_alias(&m))
                {
                    claude::set_default_model(&path, &new)?;
                }
            }
            Ok(json!({
                "safety": state.read().expect("state lock").config.safety,
                "integration": integration(state)?,
            }))
        }
        "profiles.prompt" => {
            let enabled = params
                .get("enabled")
                .and_then(Value::as_bool)
                .context("profiles.prompt needs enabled")?;
            let mut st = state.write().expect("state lock");
            st.config.profile_prompt = enabled;
            st.config.save(&st.paths.config_file())?;
            Ok(json!({"profile_prompt": enabled}))
        }
        "profiles.list" => {
            let st = state.read().expect("state lock");
            Ok(json!({
                "profiles": st.config.profiles,
                "pending": st.pending_profiles(),
                "main_models": st.main_models,
                "last_main_model": st.last_main_model,
                "profile_prompt": st.config.profile_prompt,
            }))
        }
        "profiles.get" => {
            let main = params
                .get("main_model")
                .and_then(Value::as_str)
                .context("profiles.get needs main_model")?;
            let st = state.read().expect("state lock");
            Ok(serde_json::to_value(
                st.config.profile(main).cloned().unwrap_or_default(),
            )?)
        }
        "profiles.set" => {
            let main = params
                .get("main_model")
                .and_then(Value::as_str)
                .context("profiles.set needs main_model")?
                .to_string();
            let mut tiers: std::collections::BTreeMap<String, TierRule> =
                serde_json::from_value(params.get("tiers").cloned().unwrap_or_else(|| json!({})))
                    .context("invalid profile tiers")?;
            let mut st = state.write().expect("state lock");
            let fill = if st.main_is_foreign_non_anthropic(&main) {
                TierRule::follow_main()
            } else {
                TierRule::default()
            };
            for tier in crate::config::Tier::ALL {
                tiers
                    .entry(tier.as_str().to_string())
                    .or_insert_with(|| fill.clone());
            }
            st.config.profiles.insert(main.clone(), tiers);
            st.config.save(&st.paths.config_file())?;
            Ok(json!({"main_model": main, "saved": true}))
        }
        "profiles.remove" => {
            let main = params
                .get("main_model")
                .and_then(Value::as_str)
                .context("profiles.remove needs main_model")?;
            let mut st = state.write().expect("state lock");
            st.config.profiles.remove(main);
            st.config.save(&st.paths.config_file())?;
            Ok(json!({"main_model": main, "removed": true}))
        }
        "tiers.get" => {
            let st = state.read().expect("state lock");
            Ok(serde_json::to_value(&st.config.tiers)?)
        }
        "tiers.set" => {
            let tier = params
                .get("tier")
                .and_then(Value::as_str)
                .context("tiers.set needs tier")?;
            let rule: TierRule = serde_json::from_value(
                params
                    .get("rule")
                    .cloned()
                    .context("tiers.set needs rule")?,
            )
            .context("invalid tier rule")?;
            let mut st = state.write().expect("state lock");
            st.config.tiers.insert(tier.to_string(), rule);
            st.config.save(&st.paths.config_file())?;
            Ok(serde_json::to_value(&st.config.tiers)?)
        }
        "tiers.simulate" => Ok(json!({"implemented": false})),
        "proxy.status" => {
            let st = state.read().expect("state lock");
            Ok(serde_json::to_value(&st.proxy)?)
        }
        "proxy.restart" => bail!("proxy.restart is not implemented yet"),
        "catalog.probe" => {
            let key = params
                .get("key")
                .and_then(Value::as_str)
                .context("catalog.probe needs key")?;
            // Grok and Copilot refresh an expired token the same way the proxy
            // does; without this the probe 401s while real traffic works.
            let refreshed_oauth: std::collections::BTreeMap<String, String> = {
                let http = reqwest::Client::new();
                let raw = {
                    let st = state.read().expect("state lock");
                    st.hosts
                        .hosts
                        .iter()
                        .filter(|h| h.auth == "oauth")
                        .filter_map(|h| {
                            st.vault
                                .get(&format!("host:{}:oauth", h.id))
                                .map(|value| (h.id.clone(), h.kind, value.to_string()))
                        })
                        .collect::<Vec<_>>()
                };
                let mut out = std::collections::BTreeMap::new();
                for (host_id, kind, value) in raw {
                    match kind {
                        HostKind::Grok => {
                            if let Ok(tokens) =
                                serde_json::from_str::<crate::oauth::grok::GrokTokens>(&value)
                            {
                                if let Ok(fresh) =
                                    crate::oauth::grok::ensure_fresh(&http, &tokens).await
                                {
                                    if let Ok(saved) = serde_json::to_string(&fresh) {
                                        // Always persist: the bundle may gain an
                                        // expiry it did not have, and a stale
                                        // copy would 401 on the next call.
                                        let mut st = state.write().expect("state lock");
                                        st.vault
                                            .set(format!("host:{host_id}:oauth"), saved.clone());
                                        let _ = st.vault.save(&st.paths.vault_file());
                                        out.insert(host_id, saved);
                                    }
                                }
                            }
                        }
                        HostKind::Copilot => {
                            if let Ok(tokens) =
                                serde_json::from_str::<crate::oauth::copilot::CopilotTokens>(&value)
                            {
                                if let Ok(fresh) =
                                    crate::oauth::copilot::ensure_fresh(&http, &tokens).await
                                {
                                    if let Ok(saved) = serde_json::to_string(&fresh) {
                                        let mut st = state.write().expect("state lock");
                                        st.vault
                                            .set(format!("host:{host_id}:oauth"), saved.clone());
                                        let _ = st.vault.save(&st.paths.vault_file());
                                        out.insert(host_id, saved);
                                    }
                                }
                            }
                        }
                        HostKind::Mistral => {
                            if let Ok(tokens) =
                                serde_json::from_str::<crate::oauth::mistral::VibeTokens>(&value)
                            {
                                if let Ok(fresh) =
                                    crate::oauth::mistral::ensure_fresh(&http, &tokens).await
                                {
                                    if let Ok(saved) = serde_json::to_string(&fresh) {
                                        let mut st = state.write().expect("state lock");
                                        st.vault
                                            .set(format!("host:{host_id}:oauth"), saved.clone());
                                        let _ = st.vault.save(&st.paths.vault_file());
                                        out.insert(host_id, saved);
                                    }
                                }
                            }
                        }
                        HostKind::OpenCode => {
                            if let Ok(tokens) = serde_json::from_str::<
                                crate::oauth::opencode::OpencodeTokens,
                            >(&value)
                            {
                                if let Ok(fresh) =
                                    crate::oauth::opencode::ensure_fresh(&http, &tokens).await
                                {
                                    if let Ok(saved) = serde_json::to_string(&fresh) {
                                        let mut st = state.write().expect("state lock");
                                        st.vault
                                            .set(format!("host:{host_id}:oauth"), saved.clone());
                                        let _ = st.vault.save(&st.paths.vault_file());
                                        out.insert(host_id, saved);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                out
            };
            let (model, host, api_key) = {
                let st = state.read().expect("state lock");
                let model = st
                    .catalog
                    .find(key)
                    .cloned()
                    .with_context(|| format!("unknown model {key}"))?;
                let host = st
                    .hosts
                    .get(&model.host_id)
                    .cloned()
                    .with_context(|| format!("unknown host {}", model.host_id))?;
                // OAuth hosts keep their credential under a separate key.
                let key = if host.auth == "oauth" {
                    // Prefer the refreshed bundle resolved above.
                    refreshed_oauth
                        .get(&host.id)
                        .cloned()
                        .or_else(|| {
                            st.vault
                                .get(&format!("host:{}:oauth", host.id))
                                .map(str::to_string)
                        })
                        .and_then(|raw| match host.kind {
                            HostKind::Grok => {
                                serde_json::from_str::<crate::oauth::grok::GrokTokens>(&raw)
                                    .ok()
                                    .map(|t| t.access_token)
                            }
                            HostKind::Copilot => {
                                serde_json::from_str::<crate::oauth::copilot::CopilotTokens>(&raw)
                                    .ok()
                                    .map(|t| t.copilot_token)
                            }
                            HostKind::Mistral => {
                                serde_json::from_str::<crate::oauth::mistral::VibeTokens>(&raw)
                                    .ok()
                                    .map(|t| t.access_token)
                            }
                            HostKind::OpenCode => {
                                serde_json::from_str::<crate::oauth::opencode::OpencodeTokens>(&raw)
                                    .ok()
                                    .map(|t| t.access)
                            }
                            _ => None,
                        })
                } else {
                    st.vault.get(&host.secret_key()).map(str::to_string)
                };
                (model, host, key)
            };
            // Google Code Assist refreshes and persists its own bundle, and the
            // token endpoint must not be called under the state lock.
            let google = if matches!(host.kind, HostKind::Antigravity | HostKind::GeminiCli) {
                let stored = {
                    let st = state.read().expect("state lock");
                    st.vault
                        .get(&format!("host:{}:oauth", host.id))
                        .map(str::to_string)
                };
                let http = reqwest::Client::new();
                let credential = crate::providers::antigravity::credential(
                    &http,
                    crate::providers::antigravity::client_for(host.kind),
                    stored.as_deref(),
                )
                .await?;
                {
                    let mut st = state.write().expect("state lock");
                    st.vault
                        .set(format!("host:{}:oauth", host.id), credential.bundle.clone());
                    let _ = st.vault.save(&st.paths.vault_file());
                }
                Some(credential)
            } else {
                None
            };
            // ChatGPT OAuth has no standard endpoint: the probe goes through
            // Claude Passerelle's own proxy, which speaks the Codex path the
            // real requests take. Other OAuth hosts (Grok, Copilot) answer on
            // their normal endpoint.
            if host.auth == "oauth" && host.kind == HostKind::OpenAI {
                let listen = state
                    .read()
                    .expect("state lock")
                    .config
                    .proxy
                    .listen
                    .clone();
                let alias = crate::projection::alias_for(&model.key);
                let started = std::time::Instant::now();
                let resp = reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(60))
                    .build()?
                    .post(format!("http://{listen}/v1/messages"))
                    // A subagent's class: the probe is never taken for the
                    // model a session picked.
                    .header("x-claude-code-agent-id", "passerelle-probe")
                    .json(&json!({
                        "model": alias,
                        "max_tokens": 16,
                        "messages": [{"role": "user", "content": "Reply OK."}],
                        // The Codex path streams, and only streams.
                        "stream": true,
                    }))
                    .send()
                    .await?;
                let status = resp.status();
                let text = resp.text().await.unwrap_or_default();
                let value: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
                // A stream can still fail inside: an `error` event.
                let streamed = text.contains("message_stop") && !text.contains("event: error");
                return Ok(json!({
                    "ok": status.is_success() && streamed,
                    "status": status.as_u16(),
                    "latency_ms": started.elapsed().as_millis() as u64,
                    "error": if status.is_success() && streamed {
                        Value::Null
                    } else if status.is_success() {
                        json!(text.lines().find(|l| l.starts_with("data:") && l.contains("error")).map(|l| l.trim_start_matches("data:").trim()).unwrap_or("the stream ended early"))
                    } else {
                        probe_error(&value)
                    }
                }));
            }
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()?;
            let started = std::time::Instant::now();
            let result = if host.kind.is_anthropic_compatible() {
                let body = json!({
                    "model": model.upstream_id,
                    "max_tokens": 64,
                    "stream": false,
                    "messages": [{"role": "user", "content": "Call the probe_ping tool with ok=true. No explanation."}],
                    "tools": [{
                        "name": "probe_ping",
                        "description": "Probe that the model can call a tool.",
                        "input_schema": {"type": "object", "properties": {"ok": {"type": "boolean"}}, "required": ["ok"]}
                    }],
                    "tool_choice": {"type": "auto"}
                });
                let mut req = client.post(host.messages_url()?).json(&body);
                if let Some(key) = api_key.as_deref() {
                    req = host.apply_credential(req, key);
                }
                for (name, value) in host.request_headers() {
                    req = req.header(name, value);
                }
                for (name, value) in host.session_headers(None) {
                    req = req.header(name, value);
                }
                let resp = req.send().await?;
                let status = resp.status();
                let value: Value = resp.json().await.unwrap_or_else(|_| json!({}));
                let tool = value
                    .get("content")
                    .and_then(Value::as_array)
                    .and_then(|items| {
                        items
                            .iter()
                            .find(|b| b.get("type").and_then(Value::as_str) == Some("tool_use"))
                    })
                    .and_then(|b| b.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                json!({
                    "ok": status.is_success(),
                    "status": status.as_u16(),
                    "tool": tool,
                    "latency_ms": started.elapsed().as_millis() as u64,
                    "error": if status.is_success() { Value::Null } else { probe_error(&value) }
                })
            } else if host.kind.is_openai_compatible() {
                // Grok serves the Responses API, which names the field
                // `max_output_tokens`; sending `max_tokens` there is a 400.
                let max_field = match host.kind {
                    HostKind::OpenAI => "max_completion_tokens",
                    HostKind::Grok => "max_output_tokens",
                    _ => "max_tokens",
                };
                // The Responses API wants flat tools; Chat Completions wants
                // them nested under `function`.
                let tool = if host.kind == HostKind::Grok {
                    json!({
                        "type": "function",
                        "name": "probe_ping",
                        "description": "Probe that the model can call a tool.",
                        "parameters": {"type": "object", "properties": {"ok": {"type": "boolean"}}, "required": ["ok"]}
                    })
                } else {
                    json!({
                        "type": "function",
                        "function": {
                            "name": "probe_ping",
                            "description": "Probe that the model can call a tool.",
                            "parameters": {"type": "object", "properties": {"ok": {"type": "boolean"}}, "required": ["ok"]}
                        }
                    })
                };
                let mut body = json!({
                    "model": model.upstream_id,
                    "stream": false,
                    "messages": [{"role": "user", "content": "Call the probe_ping tool with ok=true. No explanation."}],
                    "tools": [tool],
                    "tool_choice": "auto"
                });
                if let Some(object) = body.as_object_mut() {
                    object.insert(max_field.into(), json!(64));
                    // The Responses API names the turn list `input`.
                    if host.kind == HostKind::Grok {
                        if let Some(messages) = object.remove("messages") {
                            object.insert("input".into(), messages);
                        }
                    }
                }
                // A Vibe-provisioned key bills the Vibe plan only when the body
                // says it comes from Vibe; the probe must speak like real
                // traffic, so it carries the same marker.
                if host.vibe {
                    crate::providers::openai::inject_vibe_metadata(&mut body);
                }
                let mut req = client.post(host.messages_url()?).json(&body);
                if let Some(key) = api_key.as_deref() {
                    req = host.apply_credential(req, key);
                }
                for (name, value) in host.request_headers() {
                    req = req.header(name, value);
                }
                for (name, value) in host.session_headers(None) {
                    req = req.header(name, value);
                }
                let resp = req.send().await?;
                let status = resp.status();
                let value: Value = resp.json().await.unwrap_or_else(|_| json!({}));
                let tool = value
                    .get("choices")
                    .and_then(Value::as_array)
                    .and_then(|c| c.first())
                    .and_then(|c| c.get("message"))
                    .and_then(|m| m.get("tool_calls"))
                    .and_then(Value::as_array)
                    .and_then(|calls| calls.first())
                    .and_then(|c| c.get("function"))
                    .and_then(|f| f.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                json!({
                    "ok": status.is_success(),
                    "status": status.as_u16(),
                    "tool": tool,
                    "latency_ms": started.elapsed().as_millis() as u64,
                    "error": if status.is_success() { Value::Null } else { probe_error(&value) }
                })
            } else if matches!(host.kind, HostKind::Antigravity | HostKind::GeminiCli) {
                // The cloudcode endpoint is POST-only and speaks generateContent.
                let credential = google
                    .as_ref()
                    .context("Google credential was not resolved for the probe")?;
                let project = credential.project.clone();
                // A model served as one id per thinking level is cataloged once;
                // the probe must name the same variant a real request would.
                let upstream = crate::providers::antigravity::variant_for(
                    &model.upstream_id,
                    &model.efforts,
                    None,
                );
                let body = json!({
                    "model": upstream,
                    "project": project,
                    "request": {
                        "contents": [{"role": "user", "parts": [{"text": "Call the probe_ping tool with ok=true. No explanation."}]}],
                        "tools": [{
                            "functionDeclarations": [{
                                "name": "probe_ping",
                                "description": "Probe that the model can call a tool.",
                                "parameters": {"type": "object", "properties": {"ok": {"type": "boolean"}}, "required": ["ok"]}
                            }]
                        }],
                        "toolConfig": {"functionCallingConfig": {"mode": "AUTO"}},
                        "generationConfig": {"maxOutputTokens": 64}
                    }
                });
                // Honour the same base override the proxy uses, so a capture
                // proxy sees the probe too.
                let probe_url = format!("{}/v1internal:generateContent", host.base_url()?);
                let mut req = client
                    .post(probe_url)
                    .header("content-type", "application/json")
                    .header("accept", "application/json")
                    .bearer_auth(&credential.access_token)
                    .json(&body);
                // The license gate reads the client identity.
                for (name, value) in host.request_headers() {
                    req = req.header(name, value);
                }
                for (name, value) in host.session_headers(None) {
                    req = req.header(name, value);
                }
                let resp = req.send().await?;
                let status = resp.status();
                let value: Value = resp.json().await.unwrap_or_else(|_| json!({}));
                let tool = value
                    .get("candidates")
                    .and_then(Value::as_array)
                    .and_then(|c| c.first())
                    .and_then(|c| c.get("content"))
                    .and_then(|c| c.get("parts"))
                    .and_then(Value::as_array)
                    .and_then(|parts| parts.iter().find(|p| p.get("functionCall").is_some()))
                    .and_then(|p| p.get("functionCall"))
                    .and_then(|c| c.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                json!({
                    "ok": status.is_success(),
                    "status": status.as_u16(),
                    "tool": tool,
                    "latency_ms": started.elapsed().as_millis() as u64,
                    "error": if status.is_success() { Value::Null } else { probe_error(&value) }
                })
            } else {
                json!({"ok": false, "error": "probe is not supported for this host"})
            };
            Ok(result)
        }
        "quota.status" => {
            let st = state.read().expect("state lock");
            Ok(quota_status(&st))
        }
        "quota.clear" => {
            let key = params
                .get("key")
                .and_then(Value::as_str)
                .map(str::to_string);
            let mut st = state.write().expect("state lock");
            match key.as_deref() {
                None => {
                    st.tiers.clear_all_pauses();
                    st.tiers.quota.status = None;
                    st.tiers.quota.resets_at = None;
                }
                Some("anthropic") => {
                    st.tiers.quota.status = None;
                    st.tiers.quota.resets_at = None;
                }
                Some(key) => st.tiers.clear_pause(key),
            }
            st.save_pauses();
            Ok(quota_status(&st))
        }
        "sessions.pins" => {
            let st = state.read().expect("state lock");
            Ok(json!(st.tiers.pins()))
        }
        "plans.get" => {
            let st = state.read().expect("state lock");
            let (owned, implied) = owned_and_implied(&st);
            Ok(json!({
                "owned": owned,
                "implied": implied,
                "available": providers::plans_with_free(&st.ranking.snapshot),
                "free_models": providers::free_by_provider(&st.ranking.snapshot),
            }))
        }
        "plans.set" => {
            let owned: Vec<crate::config::OwnedPlan> =
                serde_json::from_value(params.get("owned").cloned().unwrap_or(json!([])))
                    .map_err(|e| anyhow::anyhow!("plans.set needs owned: {e}"))?;
            let mut st = state.write().expect("state lock");
            st.config.plans = owned;
            st.config.save(&st.paths.config_file())?;
            let (owned, implied) = owned_and_implied(&st);
            Ok(json!({
                "owned": owned,
                "implied": implied,
                "available": providers::plans_with_free(&st.ranking.snapshot),
                "free_models": providers::free_by_provider(&st.ranking.snapshot),
            }))
        }
        "ranking.status" => {
            let st = state.read().expect("state lock");
            Ok(serde_json::to_value(st.ranking.status())?)
        }
        "ranking.refresh" => {
            let client = reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(10))
                .build()?;
            let (cache_file, etag_file) = {
                let st = state.read().expect("state lock");
                (st.paths.ranking_cache(), st.paths.ranking_etag())
            };
            let fetched = match crate::ranking::fetch(&client, &etag_file, &cache_file).await {
                Ok(snapshot) => Ok(snapshot),
                Err(e) => Err(format!("{e:#}")),
            };
            let mut st = state.write().expect("state lock");
            match fetched {
                Ok(snapshot) => {
                    st.ranking.snapshot = snapshot;
                    st.ranking.source = crate::ranking::Source::Remote;
                    st.ranking.fetched_at = crate::ranking::now_ms();
                    st.ranking.last_error = None;
                }
                Err(e) => st.ranking.last_error = Some(e),
            }
            st.refresh_ranking_match();
            Ok(serde_json::to_value(st.ranking.status())?)
        }
        "tiers.config.get" => {
            let st = state.read().expect("state lock");
            Ok(serde_json::to_value(&st.config.tier_rows)?)
        }
        "tiers.config.set" => {
            let rows: crate::config::TierRowsSettings =
                serde_json::from_value(params.get("config").cloned().unwrap_or(Value::Null))
                    .map_err(|e| anyhow::anyhow!("tiers.config.set needs a config: {e}"))?;
            let mut st = state.write().expect("state lock");
            st.config.tier_rows = rows;
            st.config.save(&st.paths.config_file())?;
            st.rebuild_aliases();
            Ok(serde_json::to_value(&st.config.tier_rows)?)
        }
        "tiers.candidates" => {
            let tier = params
                .get("tier")
                .and_then(Value::as_str)
                .and_then(tier_from_str)
                .context("tiers.candidates needs a tier")?;
            let mode: crate::config::TierRowMode =
                serde_json::from_value(params.get("mode").cloned().unwrap_or(json!("auto")))
                    .map_err(|e| anyhow::anyhow!("tiers.candidates needs a mode: {e}"))?;
            let st = state.read().expect("state lock");
            let effort = params
                .get("effort")
                .and_then(Value::as_str)
                .unwrap_or(&st.config.tier_rows.default_effort)
                .to_string();
            let (owned, implied) = owned_and_implied(&st);
            let handpicked = if mode == crate::config::TierRowMode::Handpicked {
                st.config
                    .tier_rows
                    .handpicked
                    .get(tier)
                    .cloned()
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let ctx = crate::ranking::RowContext {
                hosts: &st.hosts,
                catalog: &st.catalog,
                owned: &owned,
                implied: &implied,
                allow_partial_plans: st.config.tier_rows.allow_partial_plans,
                // The screen lists the models switched off in place, with a
                // `disabled` flag, so they can be switched back on.
                disabled: &[],
            };
            let switched_off: &[String] = st
                .config
                .tier_rows
                .disabled
                .get(tier)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let order = st.config.tier_rows.order(tier);
            let (band, candidates, excluded) = crate::ranking::candidates(
                &st.ranking,
                tier,
                &effort,
                order.clone(),
                &handpicked,
                &ctx,
            );
            let now = crate::ranking::now_ms();
            let candidates: Vec<Value> = candidates
                .into_iter()
                .map(|candidate| {
                    let pause = st.tiers.paused_until(&candidate.key, now);
                    let mut value = serde_json::to_value(&candidate).unwrap_or(Value::Null);
                    if let Some(object) = value.as_object_mut() {
                        object.insert("available".into(), json!(pause.is_none()));
                        object.insert(
                            "disabled".into(),
                            json!(
                                handpicked.is_empty()
                                    && switched_off.iter().any(|k| k == &candidate.key)
                            ),
                        );
                        object.insert("paused_until".into(), json!(pause.map(|p| p.until)));
                        object.insert("reason".into(), json!(pause.map(|p| p.reason.as_str())));
                        object.insert(
                            "pinned_sessions".into(),
                            json!(st.tiers.pinned_count(&candidate.key)),
                        );
                    }
                    value
                })
                .collect();
            Ok(json!({
                "tier": tier.as_str(),
                "mode": mode.as_str(),
                "effort": effort,
                "policy": order.policy,
                "dir": order.dir,
                "priority": order.priority,
                "band": band,
                "claude": claude_entry(&st, tier),
                "candidates": candidates,
                "excluded": excluded,
            }))
        }
        "tiers.models" => {
            let st = state.read().expect("state lock");
            let effort = params
                .get("effort")
                .and_then(Value::as_str)
                .unwrap_or(&st.config.tier_rows.default_effort)
                .to_string();
            let (owned, implied) = owned_and_implied(&st);
            let ctx = crate::ranking::RowContext {
                hosts: &st.hosts,
                catalog: &st.catalog,
                owned: &owned,
                implied: &implied,
                allow_partial_plans: true,
                disabled: &[],
            };
            let matched: std::collections::HashMap<String, String> = st
                .ranking
                .matches(&st.hosts, &st.catalog)
                .into_iter()
                .map(|m| (m.key, m.ranking_id))
                .collect();
            let mut rows = Vec::new();
            for host in st.hosts.enabled() {
                let Some(entry) = st.catalog.get(&host.id) else {
                    continue;
                };
                for model in &entry.models {
                    let row = matched.get(&model.key).and_then(|id| st.ranking.model(id));
                    let tier = row.and_then(|row| {
                        let score = st.ranking.score_at(row, &effort)?;
                        tier_of_score(&st.ranking, score, &effort)
                    });
                    rows.push(json!({
                        "key": model.key,
                        "host_id": model.host_id,
                        "label": model.label,
                        "ranking_id": row.map(|r| r.id.clone()),
                        "score": row.and_then(|r| st.ranking.score_at(r, &effort)),
                        "tier": tier,
                        "access": row.map(|r| r.access.clone()),
                        "price_mixed": row.and_then(|r| r.price_mixed),
                        "context": model.context,
                        "tools": model.tools,
                    }));
                }
            }
            let _ = ctx;
            Ok(Value::Array(rows))
        }
        "usage.summary" => {
            let limit = params
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(10_000) as usize;
            let path = state.read().expect("state lock").paths.usage_file();
            let records = crate::usage::read(&path, limit)?;
            Ok(crate::usage::summary(&records))
        }
        "usage.records" => {
            let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(200) as usize;
            let path = state.read().expect("state lock").paths.usage_file();
            let records = crate::usage::read(&path, limit)?;
            Ok(serde_json::to_value(records)?)
        }
        "usage.clear" => {
            let path = state.read().expect("state lock").paths.usage_file();
            crate::usage::clear(&path)?;
            Ok(json!({"cleared": true}))
        }
        "doctor.run" => crate::doctor::run(state.clone()).await,
        "events.recent" => Ok(json!([])),
        "logs.tail" => Ok(json!([])),
        "update.check" => {
            let fresh = crate::update::check(&reqwest::Client::new(), crate::VERSION).await;
            state.write().expect("state lock").update = fresh.clone();
            Ok(serde_json::to_value(fresh)?)
        }
        other => bail!("unknown control method {other:?}"),
    }
}

/// `haiku`, `sonnet`, `opus`, `fable`: the tiers that have a row.
fn tier_from_str(name: &str) -> Option<crate::config::Tier> {
    use crate::config::Tier;
    match name {
        "fable" => Some(Tier::Fable),
        "opus" => Some(Tier::Opus),
        "sonnet" => Some(Tier::Sonnet),
        "haiku" => Some(Tier::Haiku),
        _ => None,
    }
}

/// The plans the person declared, and those an OAuth host proves by itself:
/// being signed in to Copilot is owning its plan.
pub fn owned_and_implied(
    st: &crate::state::AppState,
) -> (Vec<crate::config::OwnedPlan>, Vec<crate::config::OwnedPlan>) {
    use crate::config::OwnedPlan;
    use crate::hosts::HostKind;
    let mut implied = Vec::new();
    for host in st.hosts.enabled() {
        let provider_key = match host.kind {
            // Copilot always answers to a subscription: a GitHub token that
            // lists its models is a Copilot seat, OAuth or not.
            HostKind::Copilot => "copilot",
            HostKind::Grok => "xai",
            HostKind::OpenAI => "openai",
            _ => continue,
        };
        if provider_key != "copilot" && host.auth != "oauth" {
            continue;
        }
        // The plan's own name, as the export spells it: a signed-in host
        // proves it owns one plan of that provider, but which one is not
        // knowable from the token. The crossing names the export uses are
        // matched by `plans_for_provider` below.
        implied.push(OwnedPlan {
            provider_key: provider_key.into(),
            plan: String::new(),
        });
    }
    let mut owned = st.config.plans.clone();
    for host in st.hosts.enabled() {
        if let (Some(key), Some(plan)) = (host.provider_key(), host.plan.as_ref()) {
            owned.push(OwnedPlan {
                provider_key: key.into(),
                plan: plan.clone(),
            });
        }
    }
    (owned, implied)
}

/// The native entry of a row: the Claude model of that tier, and whether it
/// is available. `null` when `claude_first` is off, so the GUI cannot show
/// "Claude first" for a row that never tries it.
fn claude_entry(st: &crate::state::AppState, tier: crate::config::Tier) -> Value {
    if !st.config.tier_rows.claude_first {
        return Value::Null;
    }
    let Some(model) = st.ranking.snapshot.claude.get(tier.as_str()).cloned() else {
        return Value::Null;
    };
    let now = crate::ranking::now_ms();
    let blocked_until = st.tiers.quota.blocked_until().filter(|until| *until > now);
    json!({
        "model": model,
        "available": blocked_until.is_none(),
        "paused_until": blocked_until,
        "reason": blocked_until.map(|_| st.tiers.quota.rejection_reason()),
    })
}

/// `quota.status`: the Claude Code quota and every active pause.
/// The picker becomes "tier rows plus the models you picked": what an older
/// policy put in /model stays there, as picks, and the policy goes.
fn adopt_manual_picker(
    picker: &mut crate::config::PickerProjection,
    aliases: &std::collections::BTreeMap<String, crate::projection::AliasTarget>,
) {
    use crate::config::ProjectionMode;
    if picker.mode == ProjectionMode::Manual && picker.providers.is_empty() {
        return;
    }
    for target in aliases.values() {
        if crate::config::TierRowsSettings::parse_alias(&target.alias).is_none() {
            picker.overrides.insert(target.key.clone(), true);
        }
    }
    picker.overrides.retain(|_, on| *on);
    picker.mode = ProjectionMode::Manual;
    picker.providers.clear();
    picker.max_rows = picker.max_rows.max(100);
}

fn quota_status(st: &crate::state::AppState) -> Value {
    json!({
        "anthropic": st.tiers.quota,
        "pauses": st.tiers.pauses(),
    })
}

/// Which tier a score falls in, at an effort level.
fn tier_of_score(
    ranking: &crate::ranking::Ranking,
    score: f64,
    effort: &str,
) -> Option<&'static str> {
    use crate::config::Tier;
    for tier in [Tier::Fable, Tier::Opus, Tier::Sonnet, Tier::Haiku] {
        if let Some(band) = ranking.band(tier, effort) {
            if band.contains(score) {
                return Some(tier.as_str());
            }
        }
    }
    None
}

/// Remove a stale socket before a daemon start.
pub fn cleanup_socket(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// A tiny helper for tests: always serialize a response.
pub fn response_ok(id: Value, result: Value) -> Value {
    json!({"id": id, "ok": true, "result": result})
}

/// A refused probe's error: under `error` for most providers, at the top for
/// some (Mistral answers `{"message": …, "type": …}`).
fn probe_error(value: &Value) -> Value {
    match value.get("error") {
        Some(error) if !error.is_null() => error.clone(),
        _ if value.get("message").is_some() || value.get("detail").is_some() => value.clone(),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_pick_keeps_what_model_already_showed() {
        use crate::config::{PickerProjection, ProjectionMode, ProviderMode};
        let target = |alias: &str, key: &str| crate::projection::AliasTarget {
            alias: alias.into(),
            key: key.into(),
            host_id: "openrouter-1".into(),
            upstream_id: String::new(),
            virtual_model: String::new(),
            label: String::new(),
            context: 0,
        };
        let mut aliases = std::collections::BTreeMap::new();
        aliases.insert("a".into(), target("passerelle/tier/opus-auto", "x"));
        aliases.insert(
            "b".into(),
            target("passerelle/openrouter/glm", "openrouter-1/glm"),
        );
        let mut picker = PickerProjection::default();
        picker
            .providers
            .insert("openrouter-1".into(), ProviderMode::All);
        picker.overrides.insert("openrouter-1/old".into(), false);
        adopt_manual_picker(&mut picker, &aliases);
        assert_eq!(picker.mode, ProjectionMode::Manual);
        assert!(picker.providers.is_empty());
        assert_eq!(picker.overrides.len(), 1);
        assert_eq!(picker.overrides.get("openrouter-1/glm"), Some(&true));
    }

    #[test]
    fn response_shape() {
        assert_eq!(
            response_ok(json!(3), json!({"a": 1})),
            json!({"id": 3, "ok": true, "result": {"a": 1}})
        );
    }
}
