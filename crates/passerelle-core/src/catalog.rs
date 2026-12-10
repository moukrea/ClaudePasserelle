//! Provider model catalogs. The first slice fully implements OpenRouter's
//! public `/models` endpoint; the other providers are added behind the same
//! `ModelRef` shape.

use crate::hosts::{Host, HostKind, Hosts};
use crate::vault::Vault;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CacheSupport {
    None,
    Automatic,
    Explicit,
    Anthropic,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Pricing {
    pub input: Option<f64>,
    pub output: Option<f64>,
    pub cache_read: Option<f64>,
    pub cache_write: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRef {
    pub key: String,
    pub host_id: String,
    pub upstream_id: String,
    pub label: String,
    pub context: u32,
    pub max_output: u32,
    pub tools: bool,
    pub vision: bool,
    pub pdf: bool,
    pub reasoning: bool,
    pub structured_outputs: bool,
    pub cache: CacheSupport,
    pub free: bool,
    pub pricing: Pricing,
    pub capabilities_source: String,
    pub last_seen: String,
    /// Canonical family, e.g. `mistral-large` for `mistral-large-2512`,
    /// `mistral-large-4` and `mistral-large-latest`. Providers expose several
    /// checkpoints of the same model; the family keeps them comparable.
    #[serde(default)]
    pub family: String,
    /// Newest checkpoint of its family in this catalog. The `/model`
    /// projection can hide the older checkpoints and aliases.
    #[serde(default)]
    pub latest: bool,
    /// Effort levels the provider declares for this model, when it says so
    /// (OpenRouter's `supported_efforts`). Empty means unknown: the adapter
    /// then falls back to its per-provider default.
    #[serde(default)]
    pub efforts: Vec<String>,
    /// The provider's own canonical name for the model, shared by every alias
    /// (`mistral-medium`, `mistral-medium-3.5`, `magistral-medium-latest` all
    /// report `mistral-medium-latest`). Empty when the provider does not say.
    #[serde(default)]
    pub canonical_id: String,
}

impl ModelRef {
    pub fn display_context(&self) -> String {
        if self.context >= 1_000_000 {
            format!("{}M", self.context / 1_000_000)
        } else {
            format!("{}K", self.context / 1000)
        }
    }
}

/// A trailing token that dates or versions a checkpoint without naming a
/// different model: `mistral-large-2512`, `mistral-large-latest`, and the
/// `:free` / `:batch` qualifiers of aggregators.
fn is_checkpoint_token(token: &str) -> bool {
    token == "latest" || (token.len() >= 3 && token.chars().all(|c| c.is_ascii_digit()))
}

/// Tokens that name the vendor rather than the model; dropping them lets
/// `zai-glm-5-2` and `glm-5-2` share one family.
fn is_vendor_token(token: &str) -> bool {
    matches!(token, "zai" | "z-ai")
}

/// The family groups checkpoints of one model:
/// `mistral-large-2512`, `mistral-large-latest` -> `mistral-large`, and
/// `mistral-medium-3-5`, `mistral-medium-3.5` -> `mistral-medium-3-5`.
/// Version numbers stay in the family, so `mistral-large-4` is a separate
/// generation from `mistral-large`, while `mistral-large-4-0` (a build of
/// v4) folds back into it.
fn family_of(upstream_id: &str) -> String {
    let last = upstream_id
        .trim_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(upstream_id);
    let base = last.split([':', '@']).next().unwrap_or(last);
    let tokens: Vec<String> = base
        .split(['-', '_', '.'])
        .filter(|token| !token.is_empty())
        .map(|token| token.to_ascii_lowercase())
        .collect();
    let start = usize::from(tokens.first().is_some_and(|token| is_vendor_token(token)));
    let mut end = tokens.len();
    while end > start + 1 && is_checkpoint_token(&tokens[end - 1]) {
        end -= 1;
    }
    // `mistral-large-4-0` is a build of v4, not a family of its own; the
    // build suffix is dropped so both ids share the v4 family.
    if end > start + 2
        && tokens[end - 1] == "0"
        && tokens[end - 2].chars().all(|c| c.is_ascii_digit())
    {
        end -= 1;
    }
    tokens[start..end].join("-")
}

/// Words that are neither acronyms nor plain names: `14b`/`3b` are parameter
/// counts and stay lower case, `cli` is an initialism.
fn case_token(token: &str) -> String {
    let lower = token.to_ascii_lowercase();
    if lower == "cli" {
        return "CLI".into();
    }
    if lower.len() <= 4
        && lower.ends_with('b')
        && lower[..lower.len() - 1].chars().all(|c| c.is_ascii_digit())
    {
        return lower;
    }
    if token
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        format!("{}{}", &token[..1].to_ascii_uppercase(), &token[1..])
    } else {
        token.to_string()
    }
}

/// Acronyms that keep their uppercase spelling in a label.
fn acronym(token: &str) -> Option<&'static str> {
    match token.to_ascii_lowercase().as_str() {
        "glm" => Some("GLM"),
        "gpt" => Some("GPT"),
        "moe" => Some("MoE"),
        "vl" => Some("VL"),
        "ocr" => Some("OCR"),
        "tts" => Some("TTS"),
        "fim" => Some("FIM"),
        _ => None,
    }
}

/// First token -> (brand, whether the token is consumed). `mistral-large-4`
/// already carries Mistral in its id; `codestral-2508` does not, so the brand
/// is prefixed while the product name is kept.
/// Mistral serves third-party models and does not say so in their ids: the
/// id `zai-glm-5-2` is simply `glm-5-2` from Z.ai. Look the sibling spelling
/// up in the catalog rather than guessing from a prefix.
fn vendor_from_siblings(id: &str, siblings: &BTreeSet<String>) -> Option<&'static str> {
    // Both spellings exist in the same catalog; whichever row we are on, the
    // pair proves the model is Z.ai's.
    let bare = id.trim_start_matches("zai-");
    if siblings.contains(bare) && siblings.contains(&format!("zai-{bare}")) {
        return Some("Z.ai");
    }
    // Z.ai's models are the only ones Mistral serves with a vendor prefix:
    // an id that pairs `glm-` with `zai-glm-` is theirs even when the
    // canonical id drops the prefix.
    if bare.starts_with("glm-") {
        return Some("Z.ai");
    }
    None
}

fn brand_of(token: &str) -> Option<(&'static str, bool)> {
    match token.to_ascii_lowercase().as_str() {
        "mistral" | "deepseek" | "qwen" | "meta" | "google" | "openai" | "anthropic"
        | "microsoft" | "moonshotai" | "nvidia" | "baidu" | "tencent" | "xiaomi" | "upstage"
        | "cohere" | "sakana" | "bytedance" | "zai" | "z-ai" => Some((brand_name(token), true)),
        "codestral" | "ministral" | "magistral" | "pixtral" | "voxtral" | "devstral" => {
            Some(("Mistral", false))
        }
        "gpt" | "o1" | "o3" | "o4" => Some(("OpenAI", false)),
        "gemini" | "gemma" => Some(("Google", false)),
        "llama" => Some(("Meta", false)),
        "claude" => Some(("Anthropic", false)),
        "command" => Some(("Cohere", false)),
        _ => None,
    }
}

fn brand_name(token: &str) -> &'static str {
    match token.to_ascii_lowercase().as_str() {
        "mistral" => "Mistral",
        "zai" | "z-ai" => "Z.ai",
        "deepseek" => "DeepSeek",
        "qwen" => "Qwen",
        "meta" => "Meta",
        "google" => "Google",
        "openai" => "OpenAI",
        "anthropic" => "Anthropic",
        "microsoft" => "Microsoft",
        "moonshotai" => "Moonshot",
        "nvidia" => "NVIDIA",
        "baidu" => "Baidu",
        "tencent" => "Tencent",
        "xiaomi" => "Xiaomi",
        "upstage" => "Upstage",
        "cohere" => "Cohere",
        "sakana" => "Sakana",
        "bytedance" => "ByteDance",
        _ => "AI",
    }
}

/// `mistral-large-4` -> `Mistral Large 4`, `deepseek-v4-1-flash-1017` ->
/// `DeepSeek V4.1 Flash 1017`. OpenAI-compatible catalogs only return ids,
/// so the label is derived once and Claude Code never shows a raw API name.
fn prettify(upstream_id: &str, kind: HostKind) -> String {
    let raw = upstream_id.trim_matches('/');
    let (vendor, name) = match raw.split_once('/') {
        Some((vendor, name)) => (Some(vendor), name),
        None => (None, raw),
    };
    let base = name.split([':', '@']).next().unwrap_or(name);
    let mut tokens: Vec<String> = base
        .split(['-', '_', '.'])
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect();

    let mut brand: Option<String> = vendor
        .and_then(|vendor| brand_of(vendor).map(|(brand, _)| brand.to_string()))
        .or_else(|| {
            tokens
                .first()
                .and_then(|token| brand_of(token))
                .map(|(brand, _)| brand.to_string())
        });
    // A leading vendor token is dropped when the brand names it: the brand
    // is prepended anyway, so keeping it would read `Mistral Mistral Large`.
    if tokens
        .first()
        .and_then(|token| brand_of(token))
        .is_some_and(|(_, consumed)| consumed)
    {
        tokens.remove(0);
    }
    if brand.is_none() {
        // `kind` only decides the vendor when the id itself names nobody.
        brand = match kind {
            HostKind::Mistral => Some("Mistral".to_string()),
            HostKind::OpenAI => Some("OpenAI".to_string()),
            HostKind::Ollama => Some("Ollama".to_string()),
            _ => None,
        };
    }

    let mut words: Vec<String> = Vec::new();
    if let Some(brand) = brand {
        let already = tokens.first().is_some_and(|token| {
            token
                .to_ascii_lowercase()
                .starts_with(&brand.to_ascii_lowercase())
        });
        if !already {
            words.push(brand);
        }
    }
    for (index, token) in tokens.iter().enumerate() {
        let previous = if index == 0 {
            None
        } else {
            Some(&tokens[index - 1])
        };
        let small_number = token.len() <= 2 && token.chars().all(|c| c.is_ascii_digit());
        let previous_ends_with_digit =
            previous.is_some_and(|prev| prev.ends_with(|c: char| c.is_ascii_digit()));
        // `3` `5` -> `3.5`, `v4` `1` -> `V4.1`, but `1017` stays a checkpoint.
        if small_number && previous_ends_with_digit && !words.is_empty() {
            let last = words.pop().unwrap();
            words.push(format!("{last}.{token}"));
            continue;
        }
        if let Some(acronym) = acronym(token) {
            words.push(acronym.to_string());
            continue;
        }
        let word = case_token(token);
        words.push(word);
    }
    words.join(" ")
}

/// Mark the newest checkpoint of each family. Among checkpoints of one
/// family the longest concrete id wins (`mistral-large-2512` over the
/// `-latest` alias), which keeps a `/model` row pointing at a real model.
fn mark_latest(models: &mut [ModelRef]) {
    use std::collections::HashMap;
    let mut best: HashMap<(String, String), usize> = HashMap::new();
    for (index, model) in models.iter().enumerate() {
        let key = (model.host_id.clone(), model.family.clone());
        match best.get(&key) {
            Some(&current) if !newer_checkpoint(&models[current], model) => {}
            _ => {
                best.insert(key, index);
            }
        }
    }
    for model in models.iter_mut() {
        model.latest = false;
    }
    for index in best.values() {
        models[*index].latest = true;
    }
}

fn newer_checkpoint(current: &ModelRef, candidate: &ModelRef) -> bool {
    // A concrete checkpoint beats a `-latest` alias. Among concrete ids, a
    // build suffix (`-4-0`) is older than its base (`-4`), and otherwise the
    // longest id is the newest checkpoint.
    let rank = |model: &ModelRef| -> (u8, std::cmp::Reverse<usize>, usize) {
        let lower = model.upstream_id.to_ascii_lowercase();
        let concrete = u8::from(!lower.ends_with("-latest"));
        // Only a trailing `-0` marks a build: `mistral-large-4-0` is older
        // than its base `mistral-large-4`, while `-4` is itself a version.
        let build = lower.rsplit_once('-').is_some_and(|(rest, tail)| {
            tail == "0"
                && rest.rsplit('-').next().is_some_and(|version| {
                    !version
                        .chars()
                        .any(|c| c.is_ascii_alphabetic() && version.len() > 4)
                })
        });
        (
            concrete,
            std::cmp::Reverse(usize::from(build)),
            model.upstream_id.len(),
        )
    };
    rank(candidate) > rank(current)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostCatalog {
    pub fetched_at: String,
    #[serde(default)]
    pub models: Vec<ModelRef>,
}

impl HostCatalog {
    /// Fill missing family names and recompute the newest checkpoint per
    /// family. Idempotent; used after a sync and when loading an old cache.
    pub fn refresh_latest(&mut self) {
        for model in &mut self.models {
            if model.family.is_empty() {
                model.family = family_of(&model.upstream_id);
            }
        }
        mark_latest(&mut self.models);
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CatalogCache {
    #[serde(default)]
    pub hosts: BTreeMap<String, HostCatalog>,
}

impl CatalogCache {
    pub fn load(path: &Path) -> Result<Self> {
        let mut cache: Self = crate::store::read_json(path)?.unwrap_or_default();
        cache.refresh_latest();
        Ok(cache)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        crate::store::write_json(path, self)
    }

    pub fn get(&self, host_id: &str) -> Option<&HostCatalog> {
        self.hosts.get(host_id)
    }

    pub fn put(&mut self, host_id: impl Into<String>, mut catalog: HostCatalog) {
        catalog.refresh_latest();
        self.hosts.insert(host_id.into(), catalog);
    }

    /// Recompute `family`/`latest` for every cached catalog. Older caches
    /// predate these fields (serde defaults: empty family, `latest: false`);
    /// without this migration, enabling `latest_only` hides the whole
    /// catalog until the next network sync.
    pub fn refresh_latest(&mut self) {
        for catalog in self.hosts.values_mut() {
            catalog.refresh_latest();
        }
    }

    pub fn model_count(&self) -> usize {
        self.hosts.values().map(|c| c.models.len()).sum()
    }

    pub fn find(&self, key: &str) -> Option<&ModelRef> {
        self.hosts
            .values()
            .flat_map(|c| c.models.iter())
            .find(|m| m.key == key)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostSyncResult {
    pub host_id: String,
    pub ok: bool,
    pub count: usize,
    pub error: Option<String>,
}

pub async fn sync_all(
    client: &reqwest::Client,
    hosts: &Hosts,
    vault: &Vault,
    cache: &mut CatalogCache,
) -> Vec<HostSyncResult> {
    let mut results = Vec::new();
    for host in hosts.enabled() {
        if host.kind == HostKind::AnthropicNative {
            continue;
        }
        let key = vault.get(&host.secret_key()).map(str::to_string);
        match sync_host(client, host, key.as_deref()).await {
            Ok(catalog) => {
                let count = catalog.models.len();
                cache.put(host.id.clone(), catalog);
                results.push(HostSyncResult {
                    host_id: host.id.clone(),
                    ok: true,
                    count,
                    error: None,
                });
            }
            Err(e) => results.push(HostSyncResult {
                host_id: host.id.clone(),
                ok: false,
                count: 0,
                error: Some(format!("{e:#}")),
            }),
        }
    }
    results
}

/// A sync refusal the provider itself classified. The code is stable and the
/// GUI translates it; the message keeps the provider's own words.
#[derive(Debug)]
pub struct SyncError {
    pub code: &'static str,
    pub message: String,
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SyncError {}

/// A 403 that is about the plan, not the credential. xAI's Grok Build proxy
/// answers this to every `/models` and chat call made on a free X plan: the
/// account is entitled to the app but not to the Code CLI's API.
fn plan_refusal(status: reqwest::StatusCode, text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    if status == reqwest::StatusCode::FORBIDDEN && lower.contains("grok code cli permission") {
        return Some("plan_no_api");
    }
    None
}

pub async fn sync_host(
    client: &reqwest::Client,
    host: &Host,
    api_key: Option<&str>,
) -> Result<HostCatalog> {
    match host.kind {
        HostKind::OpenRouter => sync_openrouter(client, host, api_key).await,
        HostKind::Ollama => sync_ollama(client, host).await,
        HostKind::OpenAI
        | HostKind::Mistral
        | HostKind::CustomOpenAI
        | HostKind::OpenCode
        | HostKind::Copilot
        | HostKind::CodeBuddy => sync_openai_models(client, host, api_key).await,
        HostKind::Grok => sync_openai_models(client, host, api_key).await,
        HostKind::Antigravity | HostKind::GeminiCli => {
            sync_antigravity_models(client, host, api_key).await
        }
        // Anthropic's `/v1/models` has the same `data[].id` shape.
        HostKind::CustomAnthropic => sync_openai_models(client, host, api_key).await,
        HostKind::AnthropicNative => bail!("the native Anthropic host has no catalog"),
    }
}

#[derive(Debug, Deserialize)]
struct OpenRouterResponse {
    #[serde(default)]
    data: Vec<OpenRouterModel>,
}

/// OpenRouter's `/models` payload is loosely specified: most optional fields
/// can be `null` (not merely absent), notably `top_provider` and
/// `top_provider.max_completion_tokens`, which are null for a large share of
/// the catalog. Deserializing those into plain `u32`/`Vec<String>`/`String`
/// rejects the whole response on the first such model, so every optional field
/// here is nullable and normalized during mapping.
#[derive(Debug, Deserialize)]
struct OpenRouterModel {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    context_length: Option<u32>,
    #[serde(default)]
    pricing: Option<OpenRouterPricing>,
    #[serde(default)]
    supported_parameters: Option<Vec<String>>,
    #[serde(default)]
    architecture: Option<OpenRouterArchitecture>,
    #[serde(default)]
    top_provider: Option<OpenRouterTopProvider>,
    #[serde(default)]
    reasoning: Option<OpenRouterReasoning>,
}

#[derive(Debug, Default, Deserialize)]
struct OpenRouterReasoning {
    #[serde(default)]
    supported_efforts: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
struct OpenRouterPricing {
    #[serde(default)]
    prompt: Option<serde_json::Value>,
    #[serde(default)]
    completion: Option<serde_json::Value>,
    #[serde(default)]
    input_cache_read: Option<serde_json::Value>,
    #[serde(default)]
    input_cache_write: Option<serde_json::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct OpenRouterArchitecture {
    #[serde(default)]
    input_modalities: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
struct OpenRouterTopProvider {
    #[serde(default)]
    context_length: Option<u32>,
    #[serde(default)]
    max_completion_tokens: Option<u32>,
}

fn parse_price(value: &str) -> Option<f64> {
    value.trim().parse::<f64>().ok()
}

/// Pricing is documented as strings, but some endpoints return JSON numbers.
/// Accept both, and treat `null`/missing as unknown.
fn parse_price_value(value: Option<&serde_json::Value>) -> Option<f64> {
    match value? {
        serde_json::Value::String(text) => parse_price(text),
        serde_json::Value::Number(number) => number.as_f64(),
        _ => None,
    }
}

/// A vault entry can carry stray whitespace from a paste or an import. A
/// newline in particular makes reqwest reject the Authorization header.
fn normalize_api_key(api_key: Option<&str>) -> Option<&str> {
    api_key.map(str::trim).filter(|key| !key.is_empty())
}

const USER_AGENT: &str = concat!("passerelle/", env!("CARGO_PKG_VERSION"));

fn response_snippet(text: &str) -> String {
    const MAX_CHARS: usize = 400;
    let text = text.trim();
    if text.chars().count() <= MAX_CHARS {
        text.to_string()
    } else {
        let mut snippet: String = text.chars().take(MAX_CHARS).collect();
        snippet.push('…');
        snippet
    }
}

fn has(items: &[String], needle: &str) -> bool {
    items.iter().any(|s| s.eq_ignore_ascii_case(needle))
}

async fn sync_openrouter(
    client: &reqwest::Client,
    host: &Host,
    api_key: Option<&str>,
) -> Result<HostCatalog> {
    let url = host.model_list_url()?;
    let mut req = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .timeout(Duration::from_secs(30));
    if let Some(key) = normalize_api_key(api_key) {
        req = req.bearer_auth(key);
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("OpenRouter /models request to {url}"))?;
    let status = resp.status();
    // Read the body ourselves so parse failures can show the server payload
    // instead of an opaque `error decoding response body`.
    let text = resp
        .text()
        .await
        .context("read OpenRouter /models response body")?;
    if !status.is_success() {
        bail!(
            "OpenRouter /models HTTP {status}: {}",
            response_snippet(&text)
        );
    }
    let body: OpenRouterResponse = serde_json::from_str(&text).with_context(|| {
        format!(
            "parse OpenRouter /models response ({} bytes): {}",
            text.len(),
            response_snippet(&text)
        )
    })?;

    let now = crate::store::now_rfc3339();
    let mut models: Vec<ModelRef> = body
        .data
        .into_iter()
        .map(|m| {
            let id = m.id;
            let pricing = m.pricing.unwrap_or_default();
            let supported = m.supported_parameters.unwrap_or_default();
            let modalities = m
                .architecture
                .and_then(|architecture| architecture.input_modalities)
                .unwrap_or_default();
            let top_provider = m.top_provider.unwrap_or_default();
            let efforts = m
                .reasoning
                .unwrap_or_default()
                .supported_efforts
                .unwrap_or_default();
            let prompt = parse_price_value(pricing.prompt.as_ref());
            let completion = parse_price_value(pricing.completion.as_ref());
            let free = id.ends_with(":free") || (prompt == Some(0.0) && completion == Some(0.0));
            let context = m
                .context_length
                .filter(|context| *context > 0)
                .or_else(|| top_provider.context_length.filter(|context| *context > 0))
                .unwrap_or(0);
            let max_output = top_provider
                .max_completion_tokens
                .filter(|tokens| *tokens > 0)
                .unwrap_or_else(|| (context / 4).max(1024));
            let vision = has(&modalities, "image");
            let pdf = has(&modalities, "file") || has(&modalities, "pdf");
            let reasoning = has(&supported, "reasoning") || has(&supported, "include_reasoning");
            let cache = if id.starts_with("anthropic/") {
                CacheSupport::Anthropic
            } else {
                CacheSupport::Explicit
            };
            let label = m
                .name
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| id.clone());
            ModelRef {
                family: family_of(&id),
                key: format!("{}/{}", host.id, id),
                host_id: host.id.clone(),
                upstream_id: id.clone(),
                label,
                context,
                max_output,
                tools: has(&supported, "tools"),
                vision,
                pdf,
                reasoning,
                structured_outputs: has(&supported, "structured_outputs"),
                cache,
                free,
                pricing: Pricing {
                    input: prompt,
                    output: completion,
                    cache_read: parse_price_value(pricing.input_cache_read.as_ref()),
                    cache_write: parse_price_value(pricing.input_cache_write.as_ref()),
                },
                capabilities_source: "openrouter".into(),
                last_seen: now.clone(),
                latest: false,
                efforts,
                canonical_id: String::new(),
            }
        })
        .collect();
    mark_latest(&mut models);

    Ok(HostCatalog {
        fetched_at: now,
        models,
    })
}

async fn sync_ollama(client: &reqwest::Client, host: &Host) -> Result<HostCatalog> {
    let url = host.model_list_url()?;
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .context("Ollama /api/tags request")?;
    if !resp.status().is_success() {
        bail!("Ollama /api/tags HTTP {}", resp.status());
    }
    #[derive(Deserialize)]
    struct Tags {
        #[serde(default)]
        models: Vec<Tag>,
    }
    #[derive(Deserialize)]
    struct Tag {
        name: String,
    }
    let tags: Tags = resp.json().await.context("parse Ollama /api/tags")?;
    let now = crate::store::now_rfc3339();
    let mut models: Vec<ModelRef> = tags
        .models
        .into_iter()
        .map(|m| ModelRef {
            family: family_of(&m.name),
            key: format!("{}/{}", host.id, m.name),
            host_id: host.id.clone(),
            upstream_id: m.name.clone(),
            label: m.name.clone(),
            context: 200_000,
            max_output: 32_000,
            tools: !m.name.to_ascii_lowercase().contains("embed"),
            vision: false,
            pdf: false,
            reasoning: false,
            structured_outputs: false,
            cache: CacheSupport::None,
            free: true,
            pricing: Pricing::default(),
            capabilities_source: "ollama".into(),
            last_seen: now.clone(),
            latest: false,
            efforts: Vec::new(),
            canonical_id: String::new(),
        })
        .collect();
    mark_latest(&mut models);
    Ok(HostCatalog {
        fetched_at: now,
        models,
    })
}

/// Models that cannot be used as chat completions. Keeping them in the
/// catalog only adds noise (and broken `/model` rows): embeddings, OCR, TTS,
/// transcription, moderation, FIM-only code models, etc.
fn is_non_chat_model(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    [
        "embed",
        "tts",
        "whisper",
        "dall-e",
        "moderation",
        "transcribe",
        "audio",
        "realtime",
        "image",
        "ocr",
        "voxtral",
        "fim",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

async fn sync_openai_models(
    client: &reqwest::Client,
    host: &Host,
    api_key: Option<&str>,
) -> Result<HostCatalog> {
    let url = host.model_list_url()?;
    let mut req = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .timeout(Duration::from_secs(30));
    if let Some(key) = normalize_api_key(api_key) {
        // An Anthropic-shaped host reads its key from `x-api-key`.
        req = if host.kind == HostKind::CustomAnthropic {
            host.apply_credential(req, key)
        } else {
            req.bearer_auth(key)
        };
    }
    if host.kind == HostKind::CustomAnthropic {
        req = req.header("anthropic-version", "2023-06-01");
    }
    for (name, value) in host.request_headers() {
        req = req.header(name, value);
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("{} /models request to {url}", host.label))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .with_context(|| format!("read {} /models response body", host.label))?;
    if !status.is_success() {
        if let Some(code) = plan_refusal(status, &text) {
            return Err(SyncError {
                code,
                message: format!(
                    "{} /models HTTP {status}: {}",
                    host.label,
                    response_snippet(&text)
                ),
            }
            .into());
        }
        bail!(
            "{} /models HTTP {status}: {}",
            host.label,
            response_snippet(&text)
        );
    }
    #[derive(Deserialize)]
    struct List {
        #[serde(default)]
        data: Vec<Item>,
    }
    /// Catalogs disagree on where the truth lives: Mistral puts a boolean
    /// `capabilities.reasoning`, OpenCode an object with an `effort` list.
    /// Keep the raw value and normalize per provider.
    #[derive(Deserialize)]
    struct Item {
        id: String,
        #[serde(default)]
        max_context_length: Option<u32>,
        #[serde(default)]
        context_length: Option<u32>,
        /// Mistral's canonical name, shared by every alias of one model.
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        capabilities: Option<serde_json::Value>,
        /// OpenCode: `{context, input, output}`.
        #[serde(default)]
        limit: Option<serde_json::Value>,
        /// OpenCode: `{text: {input: {price, cache}, output: {price}}}`.
        #[serde(default)]
        cost: Option<serde_json::Value>,
        /// OpenCode: `{input: [...], output: [...]}`.
        #[serde(default)]
        modalities: Option<serde_json::Value>,
        /// OpenCode: `chat` for chat models; anything else is not a chat model.
        #[serde(default)]
        r#type: Option<String>,
        /// GitHub Copilot: `{is_premium: false, multiplier: 0}` on 0x models.
        #[serde(default)]
        billing: Option<serde_json::Value>,
    }

    /// Read a nested boolean, tolerating both `{"supported": true}` and `true`.
    fn cap_flag(capabilities: Option<&serde_json::Value>, key: &str) -> Option<bool> {
        let value = capabilities?.get(key)?;
        if let Some(flag) = value.as_bool() {
            return Some(flag);
        }
        value.get("supported").and_then(serde_json::Value::as_bool)
    }

    /// OpenCode lists the effort levels a model accepts, which is exactly what
    /// the adapters need to avoid a 400 on `xhigh`/`max`.
    fn cap_efforts(capabilities: Option<&serde_json::Value>) -> Vec<String> {
        capabilities
            .and_then(|value| value.get("reasoning"))
            .and_then(|value| value.get("effort"))
            .and_then(serde_json::Value::as_array)
            .map(|levels| {
                levels
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn nested_u32(value: Option<&serde_json::Value>, path: &[&str]) -> Option<u32> {
        let mut current = value?;
        for key in path {
            current = current.get(*key)?;
        }
        current.as_u64().and_then(|n| u32::try_from(n).ok())
    }

    fn nested_f64(value: Option<&serde_json::Value>, path: &[&str]) -> Option<f64> {
        let mut current = value?;
        for key in path {
            current = current.get(*key)?;
        }
        current.as_f64()
    }

    let list: List = serde_json::from_str(&text).with_context(|| {
        format!(
            "parse {} /models response ({} bytes): {}",
            host.label,
            text.len(),
            response_snippet(&text)
        )
    })?;
    // A canonical name shared by several ids means the provider lists product
    // aliases next to the model itself (`mistral-vibe-cli-with-tools` beside
    // `mistral-medium-3.5`, both named `mistral-medium-latest`). Keep the
    // version-like id and drop the product one.
    let canonical = |item: &Item| {
        item.name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("")
            .to_string()
    };
    let mut name_counts: std::collections::HashMap<String, usize> = Default::default();
    for item in &list.data {
        *name_counts.entry(canonical(item)).or_default() += 1;
    }
    let is_product_alias = |item: &Item| {
        let shared = name_counts.get(&canonical(item)).copied().unwrap_or(0) > 1;
        let lower = item.id.to_ascii_lowercase();
        let qualifier = ["vibe", "cli", "with-tools", "desktop", "notebook"]
            .iter()
            .any(|token| lower.contains(token));
        shared && qualifier && canonical(item) != item.id
    };

    let now = crate::store::now_rfc3339();
    let mut models: Vec<ModelRef> = list
        .data
        .into_iter()
        // OpenCode marks non-chat rows with `type`; Copilot marks them with
        // `capabilities.type`. Mistral sends `type: base`, so check per kind.
        .filter(|m| {
            host.kind != HostKind::OpenCode
                || m.r#type.as_deref().map(|t| t == "chat").unwrap_or(true)
        })
        .filter(|m| {
            host.kind != HostKind::Copilot
                || m.capabilities
                    .as_ref()
                    .and_then(|c| c.get("type"))
                    .and_then(serde_json::Value::as_str)
                    .map(|t| t == "chat")
                    .unwrap_or(true)
        })
        .filter(|m| !is_non_chat_model(&m.id))
        .filter(|m| !is_product_alias(m))
        .filter(|m| {
            // `capabilities.completion_chat` is authoritative when served:
            // embedding, OCR and moderation models also appear in the list.
            cap_flag(m.capabilities.as_ref(), "completion_chat").unwrap_or(true)
        })
        .map(|m| {
            let lower = m.id.to_ascii_lowercase();
            let caps = m.capabilities.as_ref();
            // Copilot puts the window under `capabilities.limits`, OpenCode
            // under `limit`; Mistral and OpenAI use a flat field.
            let api_context = m
                .max_context_length
                .or(m.context_length)
                .filter(|context| *context > 0)
                .or_else(|| nested_u32(m.limit.as_ref(), &["context"]))
                .or_else(|| {
                    nested_u32(
                        m.capabilities.as_ref(),
                        &["limits", "max_context_window_tokens"],
                    )
                });
            let api_output = nested_u32(m.limit.as_ref(), &["output"])
                .or_else(|| nested_u32(m.capabilities.as_ref(), &["limits", "max_output_tokens"]));
            let input_price = nested_f64(m.cost.as_ref(), &["text", "input", "price"]);
            let output_price = nested_f64(m.cost.as_ref(), &["text", "output", "price"]);
            let priced_free = matches!((input_price, output_price), (Some(0.0), Some(0.0)));
            let copilot_zero_x = host.kind == HostKind::Copilot
                && m.billing.as_ref().is_some_and(|b| {
                    b.get("is_premium").and_then(serde_json::Value::as_bool) == Some(false)
                        || b.get("multiplier").and_then(serde_json::Value::as_f64) == Some(0.0)
                });
            let image_input = m
                .modalities
                .as_ref()
                .and_then(|value| value.get("input"))
                .and_then(serde_json::Value::as_array)
                .map(|items| {
                    items.iter().filter_map(serde_json::Value::as_str).any(|m| {
                        m.eq_ignore_ascii_case("image")
                            || m.to_ascii_lowercase().starts_with("image/")
                    })
                })
                .unwrap_or(false)
                || caps
                    .and_then(|c| c.get("supports"))
                    .and_then(|s| s.get("vision"))
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);

            let (context, max_output, vision, reasoning) = match host.kind {
                HostKind::OpenAI => {
                    let context = api_context.unwrap_or(if lower.contains("gpt-5") {
                        400_000
                    } else {
                        200_000
                    });
                    let vision = lower.contains("gpt-4o")
                        || lower.contains("gpt-4.1")
                        || lower.contains("gpt-5")
                        || lower.starts_with("o3")
                        || lower.starts_with("o4");
                    let reasoning = lower.starts_with("o1")
                        || lower.starts_with("o3")
                        || lower.starts_with("o4")
                        || lower.contains("gpt-5");
                    (context, 128_000, vision, reasoning)
                }
                HostKind::Mistral => {
                    let context = api_context.unwrap_or_else(|| {
                        if lower.contains("large") {
                            256_000
                        } else {
                            128_000
                        }
                    });
                    let vision =
                        cap_flag(caps, "vision").unwrap_or_else(|| lower.contains("pixtral"));
                    let reasoning = cap_flag(caps, "reasoning").unwrap_or_else(|| {
                        lower.contains("magistral")
                            || lower.contains("large-4")
                            || lower.contains("medium-3-5")
                            || lower.contains("medium-3.5")
                            || lower.contains("small-2603")
                            || lower.contains("glm-5")
                            || lower.contains("deepseek-v4")
                    });
                    (context, 32_000, vision, reasoning)
                }
                // OpenCode, Copilot and custom endpoints: trust the catalog.
                _ => (
                    api_context.unwrap_or(200_000),
                    api_output.unwrap_or(32_000),
                    image_input,
                    cap_flag(caps, "reasoning")
                        .or_else(|| {
                            caps.and_then(|c| c.get("supports"))
                                .and_then(|s| s.get("reasoning"))
                                .and_then(serde_json::Value::as_bool)
                        })
                        .unwrap_or(false),
                ),
            };
            let free = priced_free
                || copilot_zero_x
                || lower.ends_with(":free")
                || lower.ends_with("-free");
            // Copilot: `capabilities.supports.tool_calls` / `tools`; Mistral:
            // `function_calling`; OpenCode: `tools.supported`.
            let tools = cap_flag(caps, "tools")
                .or_else(|| cap_flag(caps, "function_calling"))
                .or_else(|| {
                    caps.and_then(|c| c.get("supports"))
                        .and_then(|s| s.get("tool_calls").or_else(|| s.get("tools")))
                        .and_then(serde_json::Value::as_bool)
                })
                .unwrap_or(true);
            let structured = caps
                .and_then(|value| value.get("structured_output"))
                .and_then(serde_json::Value::as_bool)
                .or_else(|| {
                    caps.and_then(|c| c.get("supports"))
                        .and_then(|s| s.get("structured_outputs"))
                        .and_then(serde_json::Value::as_bool)
                })
                .unwrap_or(false);
            let efforts = cap_efforts(caps);
            // `mistral-medium-latest` names the model; the moving alias suffix
            // is noise in a label.
            let strip_latest =
                |id: &str| -> String { id.strip_suffix("-latest").unwrap_or(id).to_string() };
            let label = m
                .name
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty() && !name.contains(' '))
                .map(|name| prettify(&strip_latest(name), host.kind))
                .unwrap_or_else(|| prettify(&strip_latest(&m.id), host.kind));
            let canonical = m
                .name
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty() && !name.contains(' '))
                .unwrap_or_default()
                .to_string();
            let family = if canonical.is_empty() {
                family_of(&m.id)
            } else {
                family_of(&canonical)
            };
            ModelRef {
                family,
                key: format!("{}/{}", host.id, m.id),
                host_id: host.id.clone(),
                upstream_id: m.id.clone(),
                label,
                context,
                max_output,
                tools,
                vision,
                pdf: false,
                reasoning,
                structured_outputs: structured,
                cache: CacheSupport::Automatic,
                free,
                pricing: Pricing {
                    input: input_price,
                    output: output_price,
                    cache_read: nested_f64(m.cost.as_ref(), &["text", "input", "cache", "read"]),
                    cache_write: nested_f64(m.cost.as_ref(), &["text", "input", "cache", "write"]),
                },
                capabilities_source: if caps.is_some() {
                    "provider"
                } else {
                    "heuristic"
                }
                .into(),
                last_seen: now.clone(),
                latest: false,
                efforts,
                canonical_id: canonical,
            }
        })
        .collect();
    normalise_labels(&mut models, host.kind);
    mark_latest(&mut models);
    Ok(HostCatalog {
        fetched_at: now,
        models,
    })
}

/// Relabel third-party models served by a provider whose own branding would
/// otherwise be wrong: Mistral lists `zai-glm-5-2` and `glm-5-2` for the same
/// Z.ai model, and only the pair reveals whose model it is.
fn normalise_labels(models: &mut [ModelRef], kind: HostKind) {
    use std::collections::BTreeSet;
    let ids: BTreeSet<String> = models.iter().map(|m| m.upstream_id.clone()).collect();
    // The provider prefix is only right for its own models: Mistral serves
    // Z.ai and DeepSeek models, and `prettify` would stamp Mistral on them.
    let is_mistral_house = |id: &str| {
        id.starts_with("mistral-")
            || id.starts_with("codestral")
            || id.starts_with("ministral")
            || id.starts_with("magistral")
            || id.starts_with("pixtral")
            || id.starts_with("voxtral")
            || id.starts_with("devstral")
    };
    for model in models.iter_mut() {
        if kind != HostKind::Mistral || is_mistral_house(&model.upstream_id) {
            continue;
        }
        // `prettify` derives the vendor from the id when the id names one
        // (`deepseek-…`); `glm-5-2` names none, so the sibling spelling
        // (`zai-glm-5-2`) supplies `Z.ai`.
        let bare = model.upstream_id.trim_start_matches("zai-");
        let label = prettify(bare, HostKind::CustomOpenAI);
        model.label = match vendor_from_siblings(&model.upstream_id, &ids) {
            Some(vendor) if !label.starts_with(vendor) => format!("{vendor} {label}"),
            _ => label,
        };
    }
}

/// Turn Antigravity's catalog into model rows.
///
/// The payload is a map keyed by model id, in camelCase
/// (`{"models": {"gemini-4-hydrogen-high": {"displayName": …}}}`), plus
/// `groupedModels`, which names the models served as one id per thinking
/// level: `gemini-4-hydrogen` with `supportedThinkingLevels` low…xhigh is
/// listed as `gemini-4-hydrogen-low`, `-medium`, `-high`, `-xhigh` (and
/// `-tiered-<level>` copies on another quota tier). Claude Code picks the
/// effort per request, so a group becomes one row whose `efforts` are those
/// levels; the adapter appends the level the request asks for. Autocomplete
/// models (`tab_*`), the internal safety monitor (`*-sonar`), image
/// generators (`imageGenerationModelIds`) and models the plan cannot serve
/// (`-disabled`, `disabled: true`) are left out. Legacy ids the endpoint now
/// serves as another model carry that model's name (`gemini-2.5-flash` says
/// "Gemini 3.5 Flash Lite"): when a row's own id is that name, the legacy
/// aliases go.
fn antigravity_models(text: &str, host: &Host, now: &str) -> Result<Vec<ModelRef>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct List {
        #[serde(default)]
        models: std::collections::BTreeMap<String, Model>,
        #[serde(default)]
        grouped_models: std::collections::BTreeMap<String, Group>,
        #[serde(default)]
        image_generation_model_ids: Vec<String>,
    }
    #[derive(Deserialize, Clone, Default)]
    #[serde(rename_all = "camelCase")]
    struct Model {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        display_name: Option<String>,
        #[serde(default)]
        max_tokens: Option<u32>,
        #[serde(default)]
        max_output_tokens: Option<u32>,
        #[serde(default)]
        supports_images: bool,
        #[serde(default)]
        supports_thinking: Option<bool>,
        #[serde(default)]
        disabled: bool,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Group {
        #[serde(default)]
        display_name: Option<String>,
        #[serde(default)]
        supported_thinking_levels: Vec<Level>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Level {
        thinking_suffix: String,
    }

    let list: List = serde_json::from_str(text)?;
    let row = |id: String, m: &Model, label: String, efforts: Vec<String>| ModelRef {
        family: family_of(&id),
        key: format!("{}/{}", host.id, id),
        host_id: host.id.clone(),
        upstream_id: id,
        label,
        context: m.max_tokens.unwrap_or(1_000_000),
        max_output: m.max_output_tokens.unwrap_or(32_000),
        tools: true,
        vision: m.supports_images,
        pdf: false,
        reasoning: m.supports_thinking.unwrap_or(true),
        structured_outputs: false,
        cache: CacheSupport::Automatic,
        free: true,
        pricing: Pricing::default(),
        capabilities_source: "antigravity".into(),
        last_seen: now.to_string(),
        latest: false,
        efforts,
        canonical_id: String::new(),
    };

    let mut rows = Vec::new();
    let mut grouped = std::collections::BTreeSet::new();
    for (base, group) in &list.grouped_models {
        let levels: Vec<String> = group
            .supported_thinking_levels
            .iter()
            .map(|l| l.thinking_suffix.clone())
            .filter(|level| list.models.contains_key(&format!("{base}-{level}")))
            .collect();
        if levels.is_empty() {
            continue;
        }
        for level in &group.supported_thinking_levels {
            grouped.insert(format!("{base}-{}", level.thinking_suffix));
            grouped.insert(format!("{base}-tiered-{}", level.thinking_suffix));
        }
        // Capabilities are the same at every level; take the first one's.
        let first = &list.models[&format!("{base}-{}", levels[0])];
        let label = group.display_name.clone().unwrap_or_else(|| base.clone());
        rows.push(row(base.clone(), first, label, levels));
    }
    for (id, m) in &list.models {
        if grouped.contains(id)
            || m.disabled
            || id.ends_with("-disabled")
            || id.starts_with("tab_")
            || id.ends_with("-sonar")
        {
            continue;
        }
        // `models/gemini-3-flash` -> `gemini-3-flash`.
        let id = m
            .name
            .as_deref()
            .map(|name| name.rsplit('/').next().unwrap_or(name).to_string())
            .unwrap_or_else(|| id.clone());
        if list.image_generation_model_ids.contains(&id) {
            continue;
        }
        let label = m.display_name.clone().unwrap_or_else(|| readable(&id));
        rows.push(row(id, m, label, Vec::new()));
    }
    let slug = |label: &str| label.to_ascii_lowercase().replace(' ', "-");
    let named: std::collections::BTreeSet<String> = rows
        .iter()
        .filter(|m| m.upstream_id == slug(&m.label))
        .map(|m| m.label.clone())
        .collect();
    rows.retain(|m| m.upstream_id == slug(&m.label) || !named.contains(&m.label));
    Ok(rows)
}

/// `gemini-3.8-flash-tiered` -> `Gemini 3.8 Flash Tiered`, for a model the
/// endpoint lists without a display name.
fn readable(id: &str) -> String {
    id.split(['-', '_'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The Code Assist catalog, shared by Antigravity and the Gemini CLI.
/// The payload is Gemini-shaped (`models` with `name`/`displayName`), and the
/// free plan only serves a subset, so keep whatever the account is offered.
async fn sync_antigravity_models(
    client: &reqwest::Client,
    host: &Host,
    api_key: Option<&str>,
) -> Result<HostCatalog> {
    let url = host.model_list_url()?;
    // The caller passes the access token it resolved from the vault; without
    // one, adopt the CLI's own session (first add, or a file/env fallback).
    let token = match api_key.map(str::trim).filter(|token| !token.is_empty()) {
        Some(token) => token.to_string(),
        None => {
            crate::providers::antigravity::credential(
                client,
                crate::providers::antigravity::client_for(host.kind),
                None,
            )
            .await?
            .access_token
        }
    };
    // The cloudcode endpoint is POST-only: a GET answers 404, which is what
    // made this look like a wrong path rather than a wrong method.
    let mut request = client
        .post(&url)
        .bearer_auth(&token)
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body("{}")
        .timeout(Duration::from_secs(30));
    for (name, value) in host.request_headers() {
        request = request.header(name, value);
    }
    let resp = request
        .send()
        .await
        .with_context(|| format!("Code Assist model list request to {url}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!(
            "Code Assist model list HTTP {status}: {}",
            response_snippet(&text)
        );
    }
    let now = crate::store::now_rfc3339();
    let models = antigravity_models(&text, host, &now).with_context(|| {
        format!(
            "parse Code Assist model list ({} bytes): {}",
            text.len(),
            response_snippet(&text)
        )
    })?;
    Ok(HostCatalog {
        fetched_at: now,
        models,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn antigravity_thinking_levels_become_one_model() {
        let host = Host {
            id: "antigravity-1".into(),
            kind: HostKind::Antigravity,
            ..Host::default()
        };
        let text = r#"{
          "models": {
            "gemini-4-hydrogen-low": {"displayName": "Gemini 4 Hydrogen (Low)", "maxTokens": 1048576, "maxOutputTokens": 262144, "supportsImages": true, "supportsThinking": true},
            "gemini-4-hydrogen-medium": {"displayName": "Gemini 4 Hydrogen (Medium)", "maxTokens": 1048576, "maxOutputTokens": 262144},
            "gemini-4-hydrogen-high": {"displayName": "Gemini 4 Hydrogen (High)", "maxTokens": 1048576, "maxOutputTokens": 262144},
            "gemini-4-hydrogen-xhigh": {"displayName": "Gemini 4 Hydrogen (XHigh)", "maxTokens": 1048576, "maxOutputTokens": 262144},
            "gemini-4-hydrogen-tiered-high": {"displayName": "Gemini 4 Hydrogen (High)"},
            "gemini-4-hydrogen-sonar": {},
            "gemini-3-flash": {"displayName": "Gemini 3 Flash", "maxTokens": 1048576, "maxOutputTokens": 65536},
            "gemini-2.5-flash": {"displayName": "Gemini 3.5 Flash Lite"},
            "gemini-3.5-flash-lite": {"displayName": "Gemini 3.5 Flash Lite"},
            "gemini-3.8-flash-tiered": {},
            "gemini-3.1-flash-image": {"displayName": "Gemini 3.1 Flash Image"},
            "tab_flash_lite_preview": {},
            "claude-opus-5-5-disabled": {"displayName": "Claude Opus 5.5", "disabled": true}
          },
          "imageGenerationModelIds": ["gemini-3.1-flash-image"],
          "groupedModels": {
            "gemini-4-hydrogen": {"displayName": "Gemini 4 Hydrogen", "supportedThinkingLevels": [
              {"thinkingSuffix": "low"}, {"thinkingSuffix": "medium"}, {"thinkingSuffix": "high"}, {"thinkingSuffix": "xhigh"}
            ]}
          }
        }"#;
        let rows = antigravity_models(text, &host, "now").unwrap();
        let ids: Vec<&str> = rows.iter().map(|m| m.upstream_id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "gemini-4-hydrogen",
                "gemini-3-flash",
                "gemini-3.5-flash-lite",
                "gemini-3.8-flash-tiered"
            ]
        );
        assert_eq!(rows[3].label, "Gemini 3.8 Flash Tiered");
        let hydrogen = &rows[0];
        assert_eq!(hydrogen.label, "Gemini 4 Hydrogen");
        assert_eq!(hydrogen.efforts, vec!["low", "medium", "high", "xhigh"]);
        assert_eq!(hydrogen.max_output, 262_144);
        assert!(hydrogen.vision);
        assert_eq!(rows[1].label, "Gemini 3 Flash");
        assert!(rows[1].efforts.is_empty());
    }

    use super::*;
    use axum::extract::State;
    use axum::http::{header, HeaderMap, StatusCode, Uri};
    use axum::routing::get;
    use axum::Router;
    use std::sync::{Arc, Mutex};

    #[test]
    fn parses_price_strings() {
        assert_eq!(parse_price("0"), Some(0.0));
        assert_eq!(parse_price("0.000003"), Some(0.000003));
        assert_eq!(parse_price(" 0.5 "), Some(0.5));
        assert_eq!(parse_price(""), None);
        assert_eq!(parse_price_value(Some(&serde_json::json!("0"))), Some(0.0));
        assert_eq!(
            parse_price_value(Some(&serde_json::json!(0.25))),
            Some(0.25)
        );
        assert_eq!(parse_price_value(Some(&serde_json::Value::Null)), None);
    }

    #[test]
    fn families_group_checkpoints_of_one_model() {
        assert_eq!(family_of("mistral-large-2512"), "mistral-large");
        assert_eq!(family_of("mistral-large-latest"), "mistral-large");
        assert_eq!(family_of("mistral-large-4"), "mistral-large-4");
        assert_eq!(family_of("zai-glm-latest"), "glm");
        assert_eq!(family_of("deepseek-v4-1-flash-1017"), "deepseek-v4-1-flash");
        // Provider prefixes never leak into the family.
        assert_eq!(family_of("mistralai/mistral-small-2603"), "mistral-small");
        // Version-only ids keep their version so siblings stay distinct.
        assert_eq!(family_of("mistral-medium-3-5"), "mistral-medium-3-5");
    }

    #[test]
    fn a_build_zero_is_older_than_its_base() {
        let host = Host::new(HostKind::Mistral, "Mistral");
        let model = |id: &str| ModelRef {
            family: family_of(id),
            key: format!("{}/{id}", host.id),
            host_id: host.id.clone(),
            upstream_id: id.to_string(),
            label: prettify(id, HostKind::Mistral),
            context: 100_000,
            max_output: 8_000,
            tools: true,
            vision: false,
            pdf: false,
            reasoning: false,
            structured_outputs: false,
            cache: CacheSupport::Automatic,
            free: false,
            pricing: Pricing::default(),
            capabilities_source: "heuristic".into(),
            last_seen: String::new(),
            latest: false,
            efforts: Vec::new(),
            canonical_id: String::new(),
        };
        let mut models = vec![
            model("mistral-large-4"),
            model("mistral-large-4-0"),
            model("mistral-medium-3"),
            model("mistral-medium-2604"),
        ];
        mark_latest(&mut models);
        let latest: Vec<&str> = models
            .iter()
            .filter(|m| m.latest)
            .map(|m| m.upstream_id.as_str())
            .collect();
        // `-4` beats its build `-4-0`; a dated checkpoint beats the shorter
        // `-3` only within one family, which these two are not.
        assert_eq!(
            latest,
            vec!["mistral-large-4", "mistral-medium-3", "mistral-medium-2604"]
        );
    }

    #[test]
    fn third_party_models_under_mistral_keep_their_vendor() {
        let host = Host::new(HostKind::Mistral, "Mistral");
        let mk = |id: &str| ModelRef {
            family: family_of(id),
            key: format!("{}/{id}", host.id),
            host_id: host.id.clone(),
            upstream_id: id.to_string(),
            label: prettify(id, HostKind::Mistral),
            context: 100_000,
            max_output: 8_000,
            tools: true,
            vision: false,
            pdf: false,
            reasoning: false,
            structured_outputs: false,
            cache: CacheSupport::Automatic,
            free: false,
            pricing: Pricing::default(),
            capabilities_source: "provider".into(),
            last_seen: String::new(),
            latest: false,
            efforts: Vec::new(),
            canonical_id: String::new(),
        };
        let mut models = vec![
            mk("glm-5-2"),
            mk("zai-glm-5-2"),
            mk("deepseek-v4-1-flash-1017"),
            mk("mistral-large-4"),
        ];
        normalise_labels(&mut models, HostKind::Mistral);
        let label = |id: &str| {
            models
                .iter()
                .find(|m| m.upstream_id == id)
                .unwrap()
                .label
                .clone()
        };
        // Mistral must not brand Z.ai's model as its own.
        assert_eq!(label("glm-5-2"), "Z.ai GLM 5.2");
        assert_eq!(label("zai-glm-5-2"), "Z.ai GLM 5.2");
        assert_eq!(
            label("deepseek-v4-1-flash-1017"),
            "DeepSeek V4.1 Flash 1017"
        );
        // Its own models keep the Mistral prefix.
        assert_eq!(label("mistral-large-4"), "Mistral Large 4");
    }

    #[test]
    fn prettifies_openai_compatible_ids() {
        assert_eq!(
            prettify("mistral-large-4", HostKind::Mistral),
            "Mistral Large 4"
        );
        assert_eq!(
            prettify("mistral-medium-3-5", HostKind::Mistral),
            "Mistral Medium 3.5"
        );
        // Third-party ids keep their own vendor, never Mistral.
        assert_eq!(
            prettify("deepseek-v4-1-flash-1017", HostKind::Mistral),
            "DeepSeek V4.1 Flash 1017"
        );
        assert_eq!(
            prettify("zai-glm-5-3-flash", HostKind::Mistral),
            "Z.ai GLM 5.3 Flash"
        );
        assert_eq!(
            prettify("codestral-2508", HostKind::Mistral),
            "Mistral Codestral 2508"
        );
        assert_eq!(prettify("gpt-5.2", HostKind::OpenAI), "OpenAI GPT 5.2");
    }

    #[test]
    fn one_latest_checkpoint_per_family() {
        let host = Host::new(HostKind::Mistral, "Mistral");
        let mut models: Vec<ModelRef> = [
            "mistral-large-2512",
            "mistral-large-4",
            "mistral-large-latest",
            "zai-glm-5",
            "zai-glm-latest",
        ]
        .iter()
        .map(|id| ModelRef {
            family: family_of(id),
            key: format!("{}/{id}", host.id),
            host_id: host.id.clone(),
            upstream_id: (*id).to_string(),
            label: prettify(id, HostKind::Mistral),
            context: 100_000,
            max_output: 8_000,
            tools: true,
            vision: false,
            pdf: false,
            reasoning: false,
            structured_outputs: false,
            cache: CacheSupport::Automatic,
            free: false,
            pricing: Pricing::default(),
            capabilities_source: "heuristic".into(),
            last_seen: String::new(),
            latest: false,
            efforts: Vec::new(),
            canonical_id: String::new(),
        })
        .collect();
        mark_latest(&mut models);
        let latest: Vec<&str> = models
            .iter()
            .filter(|m| m.latest)
            .map(|m| m.upstream_id.as_str())
            .collect();
        // `mistral-large-latest` loses to the concrete `mistral-large-2512`;
        // `mistral-large-4` is a newer generation and keeps its own row.
        // An alias without a version (`zai-glm-latest`) cannot be matched to
        // `zai-glm-5`, so it stays its own family rather than guessing.
        assert_eq!(
            latest,
            vec![
                "mistral-large-2512",
                "mistral-large-4",
                "zai-glm-5",
                "zai-glm-latest"
            ]
        );
        // `mistral-large-2512` and `mistral-large-latest` share one family;
        // `mistral-large-4` is a distinct generation.
        assert_eq!(
            models
                .iter()
                .filter(|m| m.family == "mistral-large")
                .count(),
            2
        );
        assert_eq!(
            models
                .iter()
                .filter(|m| m.family == "mistral-large-4")
                .count(),
            1
        );
        // `zai-` is a vendor prefix, not part of the model name.
        assert_eq!(family_of("zai-glm-5"), family_of("glm-5"));
    }

    #[test]
    fn cache_migration_recomputes_latest_for_old_entries() {
        let host = Host::new(HostKind::Mistral, "Mistral");
        let mk = |id: &str| ModelRef {
            family: String::new(),
            latest: false,
            key: format!("{}/{id}", host.id),
            host_id: host.id.clone(),
            upstream_id: id.into(),
            label: id.into(),
            context: 100_000,
            max_output: 8_000,
            tools: true,
            vision: false,
            pdf: false,
            reasoning: false,
            structured_outputs: false,
            cache: CacheSupport::Automatic,
            free: false,
            pricing: Pricing::default(),
            capabilities_source: "old".into(),
            last_seen: String::new(),
            efforts: Vec::new(),
            canonical_id: String::new(),
        };
        let mut cache = CatalogCache::default();
        cache.hosts.insert(
            host.id.clone(),
            HostCatalog {
                fetched_at: String::new(),
                models: vec![
                    mk("mistral-large-2512"),
                    mk("mistral-large-latest"),
                    mk("mistral-medium-3-5"),
                ],
            },
        );
        cache.refresh_latest();
        let models = &cache.get(&host.id).expect("catalog").models;
        assert_eq!(models[0].family, "mistral-large");
        assert!(models[0].latest);
        assert!(!models[1].latest);
        assert!(models[2].latest);
    }

    #[test]
    fn normalizes_api_keys() {
        assert_eq!(normalize_api_key(Some("  sk-test\n")), Some("sk-test"));
        assert_eq!(normalize_api_key(Some("")), None);
        assert_eq!(normalize_api_key(Some(" \n\t")), None);
        assert_eq!(normalize_api_key(None), None);
    }

    /// Real `/api/v1/models` entries contain `null` for many optional fields
    /// (`top_provider`, `max_completion_tokens`, `context_length`, `name`,
    /// `pricing`, `supported_parameters`, `input_modalities`). None of them
    /// may reject the complete catalog.
    const OPENROUTER_BODY: &str = r#"{
      "data": [
        {
          "id": "vendor/free-model:free",
          "name": "Free Model",
          "context_length": 131072,
          "pricing": {"prompt": "0", "completion": "0"},
          "supported_parameters": ["tools", "reasoning", "structured_outputs"],
          "architecture": {"input_modalities": ["text", "image"]},
          "top_provider": {"context_length": 131072, "max_completion_tokens": null, "is_moderated": false}
        },
        {
          "id": "vendor/paid-model",
          "name": "Paid Model",
          "context_length": null,
          "pricing": {"prompt": "0.000003", "completion": "0.000015", "input_cache_read": "0.0000003"},
          "supported_parameters": null,
          "architecture": null,
          "top_provider": {"context_length": 200000, "max_completion_tokens": 64000, "is_moderated": true}
        },
        {
          "id": "vendor/bare-model",
          "name": null,
          "context_length": 32768,
          "pricing": null,
          "supported_parameters": null,
          "architecture": {"input_modalities": null},
          "top_provider": null
        }
      ]
    }"#;

    #[derive(Clone)]
    struct Seen {
        authorization: Arc<Mutex<Option<String>>>,
        path: Arc<Mutex<Option<String>>>,
        requests: Arc<Mutex<usize>>,
        body: &'static str,
    }

    impl Seen {
        fn new(body: &'static str) -> Self {
            Seen {
                authorization: Arc::new(Mutex::new(None)),
                path: Arc::new(Mutex::new(None)),
                requests: Arc::new(Mutex::new(0)),
                body,
            }
        }
    }

    async fn mock_openrouter_with(
        body: &'static str,
    ) -> (String, Seen, tokio::task::JoinHandle<()>) {
        async fn models(
            State(seen): State<Seen>,
            headers: HeaderMap,
            uri: Uri,
        ) -> (
            StatusCode,
            [(header::HeaderName, &'static str); 1],
            &'static str,
        ) {
            *seen.authorization.lock().unwrap() = headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string);
            *seen.path.lock().unwrap() = Some(uri.path().to_string());
            *seen.requests.lock().unwrap() += 1;
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                seen.body,
            )
        }

        let seen = Seen::new(body);
        let app = Router::new()
            .route("/api/v1/models", get(models))
            .with_state(seen.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock OpenRouter server");
        let address = listener.local_addr().expect("mock server address");
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("mock OpenRouter server");
        });
        (format!("http://{address}/api/v1"), seen, server)
    }

    async fn mock_openrouter() -> (String, Seen, tokio::task::JoinHandle<()>) {
        mock_openrouter_with(OPENROUTER_BODY).await
    }

    fn openrouter_host(base_url: String) -> Host {
        let mut host = Host::new(HostKind::OpenRouter, "OpenRouter test");
        host.base_url = Some(base_url);
        host
    }

    const MISTRAL_BODY: &str = r#"{
      "object": "list",
      "data": [
        {"id": "mistral-large-4", "type": "base", "max_context_length": 1048576},
        {"id": "mistral-large-4-0", "type": "base", "max_context_length": 1048576},
        {"id": "mistral-medium-3-5", "max_context_length": 262144},
        {"id": "mistral-medium-latest", "name": "mistral-medium-latest", "max_context_length": 262144},
        {"id": "mistral-medium-3.5", "name": "mistral-medium-latest", "max_context_length": 262144},
        {"id": "mistral-vibe-cli-with-tools", "name": "mistral-medium-latest", "max_context_length": 262144},
        {"id": "mistral-small-2603", "max_context_length": 262144},
        {"id": "glm-5-3", "max_context_length": 1048576},
        {"id": "deepseek-v4-1-flash-1017", "max_context_length": 1048576},
        {"id": "mistral-embed", "max_context_length": 128000},
        {"id": "mistral-ocr-4", "max_context_length": 16384},
        {"id": "voxtral-mini-tts-2603", "max_context_length": 4096},
        {"id": "mistral-code-fim-latest", "max_context_length": 256000},
        {"id": "mistral-moderation-2603", "max_context_length": 131072}
      ]
    }"#;

    async fn mock_mistral_with(body: &'static str) -> (String, Seen, tokio::task::JoinHandle<()>) {
        async fn models(
            State(seen): State<Seen>,
            headers: HeaderMap,
            uri: Uri,
        ) -> (
            StatusCode,
            [(header::HeaderName, &'static str); 1],
            &'static str,
        ) {
            *seen.authorization.lock().unwrap() = headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string);
            *seen.path.lock().unwrap() = Some(uri.path().to_string());
            *seen.requests.lock().unwrap() += 1;
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                seen.body,
            )
        }

        let seen = Seen::new(body);
        let app = Router::new()
            .route("/v1/models", get(models))
            .with_state(seen.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock Mistral server");
        let address = listener.local_addr().expect("mock server address");
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("mock Mistral server");
        });
        (format!("http://{address}/v1"), seen, server)
    }

    #[tokio::test]
    async fn sync_mistral_filters_non_chat_and_keeps_real_context() {
        let (base_url, seen, server) = mock_mistral_with(MISTRAL_BODY).await;
        let mut host = Host::new(HostKind::Mistral, "Mistral test");
        host.base_url = Some(base_url);
        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("test HTTP client");

        let catalog = sync_host(&client, &host, Some("test-key"))
            .await
            .expect("sync Mistral catalog");
        server.abort();

        assert_eq!(*seen.requests.lock().unwrap(), 1);
        assert_eq!(*seen.path.lock().unwrap(), Some("/v1/models".to_string()));
        assert_eq!(
            seen.authorization.lock().unwrap().as_deref(),
            Some("Bearer test-key")
        );

        let ids: Vec<&str> = catalog
            .models
            .iter()
            .map(|model| model.upstream_id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec![
                "mistral-large-4",
                "mistral-large-4-0",
                "mistral-medium-3-5",
                "mistral-medium-latest",
                "mistral-medium-3.5",
                "mistral-small-2603",
                "glm-5-3",
                "deepseek-v4-1-flash-1017",
            ]
        );
        assert_eq!(catalog.models[0].context, 1_048_576);
        assert_eq!(catalog.models[2].context, 262_144);
        assert!(catalog.models[0].reasoning);
        assert!(catalog.models[6].reasoning);
        assert!(catalog.models[7].reasoning);
        assert!(
            !ids.contains(&"mistral-vibe-cli-with-tools"),
            "product aliases are not models"
        );
        assert!(catalog.models.iter().all(|model| model.tools));
    }

    #[tokio::test]
    async fn sync_openrouter_tolerates_null_fields() {
        let (base_url, seen, server) = mock_openrouter().await;
        let host = openrouter_host(base_url);
        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("test HTTP client");

        let catalog = sync_host(&client, &host, Some("test-key"))
            .await
            .expect("sync OpenRouter catalog");
        server.abort();

        assert_eq!(*seen.requests.lock().unwrap(), 1);
        assert_eq!(
            *seen.path.lock().unwrap(),
            Some("/api/v1/models".to_string())
        );
        assert_eq!(
            seen.authorization.lock().unwrap().as_deref(),
            Some("Bearer test-key")
        );

        assert_eq!(catalog.models.len(), 3);
        assert_eq!(
            catalog.models[0].key,
            format!("{}/vendor/free-model:free", host.id)
        );
        assert_eq!(catalog.models[0].label, "Free Model");
        assert!(catalog.models[0].free, "zero pricing means free");
        assert_eq!(catalog.models[0].context, 131_072);
        assert_eq!(catalog.models[0].max_output, 32_768);
        assert!(catalog.models[0].tools);
        assert!(catalog.models[0].vision);
        assert!(catalog.models[0].reasoning);
        assert!(catalog.models[0].structured_outputs);

        assert_eq!(catalog.models[1].label, "Paid Model");
        assert!(!catalog.models[1].free);
        assert_eq!(catalog.models[1].context, 200_000);
        assert_eq!(catalog.models[1].max_output, 64_000);
        assert_eq!(catalog.models[1].pricing.input, Some(0.000003));
        assert_eq!(catalog.models[1].pricing.output, Some(0.000015));
        assert_eq!(catalog.models[1].pricing.cache_read, Some(0.0000003));
        assert!(!catalog.models[1].tools);

        assert_eq!(catalog.models[2].label, "vendor/bare-model");
        assert_eq!(catalog.models[2].context, 32_768);
        assert_eq!(catalog.models[2].max_output, 8_192);
        assert!(!catalog.models[2].free);
        assert!(!catalog.models[2].tools);
        assert!(!catalog.models[2].vision);
    }

    #[tokio::test]
    async fn sync_openrouter_parse_error_reports_the_payload() {
        let (base_url, _seen, server) = mock_openrouter_with(r#"{"data": [{"id": 42}]}"#).await;
        let host = openrouter_host(base_url);
        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("test HTTP client");

        let error = sync_host(&client, &host, None)
            .await
            .expect_err("invalid model payload must fail");
        server.abort();

        let error = format!("{error:#}");
        assert!(
            error.contains("parse OpenRouter /models response"),
            "unexpected error: {error}"
        );
        assert!(
            error.contains(r#""id": 42"#),
            "the response body should be included: {error}"
        );
    }

    #[tokio::test]
    async fn sync_all_reads_and_trims_the_vault_key() {
        let (base_url, seen, server) = mock_openrouter().await;
        let host = openrouter_host(base_url);

        let mut hosts = Hosts::default();
        hosts.upsert(host.clone());
        let mut vault = Vault::default();
        vault.set(host.secret_key(), " \n test-key \t");
        let mut cache = CatalogCache::default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("test HTTP client");

        let results = sync_all(&client, &hosts, &vault, &mut cache).await;
        server.abort();

        assert_eq!(results.len(), 1);
        assert!(results[0].ok, "sync error: {:?}", results[0].error);
        assert_eq!(results[0].count, 3);
        assert_eq!(cache.get(&host.id).map(|c| c.models.len()), Some(3));
        assert_eq!(
            seen.authorization.lock().unwrap().as_deref(),
            Some("Bearer test-key")
        );
    }

    #[test]
    fn a_free_x_plan_refusal_is_classified() {
        // xAI answers a free X plan with this on Grok Build's own proxy: the
        // account may use the app, not the Code CLI's API.
        assert_eq!(
            plan_refusal(
                reqwest::StatusCode::FORBIDDEN,
                r#"{"error":"User does not have Grok Code CLI permission"}"#
            ),
            Some("plan_no_api")
        );
        assert_eq!(
            plan_refusal(reqwest::StatusCode::UNAUTHORIZED, "bad key"),
            None
        );
        assert_eq!(plan_refusal(reqwest::StatusCode::FORBIDDEN, "other"), None);
    }
}
