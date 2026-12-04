//! The model ranking: what `update-model-ranking` publishes, mapped onto the
//! catalog, then turned into the ordered candidate lists a tier row walks.
//!
//! The daemon owns every computation here; the GUI only displays what these
//! functions return (see `docs/TIERS-CONTRACT.md`). The export is a plain JSON
//! document (`data/passerelle.json`), fetched daily from the repository and
//! falling back to the copy this binary carries.

use crate::catalog::CatalogCache;
use crate::config::Tier;
use crate::hosts::{HostKind, Hosts};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

/// The copy bundled in the binary, so a first run works offline.
const BUNDLED: &str = include_str!("../../../data/passerelle.json");

const RAW_URL: &str =
    "https://raw.githubusercontent.com/moukrea/ClaudePasserelle/main/data/passerelle.json";

/// Fetch at most once a day; `ranking.refresh` ignores it.
const DAILY: i64 = 24 * 60 * 60;

/// Claude Code's ladder, most effort first. The export lists the same levels
/// in the same order; this is the fallback when a document omits them.
pub const EFFORTS: &[&str] = &["max", "xhigh", "high", "medium", "low", "minimal", "none"];

// ---------------------------------------------------------------------------
// The export
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Snapshot {
    /// Bumped on a breaking change; a document with a newer major version is
    /// ignored rather than half-read.
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub efforts: Vec<String>,
    /// Tier references: the model whose score anchors each band.
    #[serde(default)]
    pub tiers: BTreeMap<String, String>,
    /// The native model Claude Code knows for each tier.
    #[serde(default)]
    pub claude: BTreeMap<String, String>,
    #[serde(default)]
    pub models: Vec<RankedModel>,
    #[serde(default)]
    pub plans: Vec<Plan>,
    #[serde(default)]
    pub clis: Vec<Cli>,
    #[serde(default)]
    pub cache: Vec<CacheRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedModel {
    /// Ranking row id, unique in the document.
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Provider family the row was measured through (`or`, `copilot`, …).
    pub provider_key: String,
    /// Upstream ids this provider serves the model under, best first. Empty
    /// when the skill could not name one.
    #[serde(default)]
    pub upstream: Vec<String>,
    /// Score per effort level. `None` when the model was never measured.
    #[serde(default)]
    pub perf_e: Option<BTreeMap<String, f64>>,
    #[serde(default)]
    pub confidence: String,
    /// `free`, `free_quota` or `paid`, as the ranking publishes it.
    #[serde(default)]
    pub access: String,
    /// Blended $/M tokens: `(3 * input + output) / 4`.
    #[serde(default)]
    pub price_mixed: Option<f64>,
    #[serde(default)]
    pub price_in: Option<f64>,
    #[serde(default)]
    pub price_out: Option<f64>,
    #[serde(default)]
    pub context: Option<u32>,
    /// The one CLI that can use it, when the provider allows no other client.
    #[serde(default)]
    pub via_cli: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Plan {
    pub provider_key: String,
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub plan_en: String,
    #[serde(default)]
    pub price: String,
    #[serde(default)]
    pub price_en: String,
    /// `"all"` or a list of ranking row ids.
    #[serde(default)]
    pub covers: Covers,
    /// `yes`, `partial`, `no` or `unknown`: whether a third-party CLI may use
    /// the plan.
    #[serde(default)]
    pub cli_ok: String,
    #[serde(default)]
    pub cli: Option<String>,
}

/// `"all"` or a list of ids, in one field the skill can write either way.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(untagged)]
pub enum Covers {
    All(String),
    Ids(Vec<String>),
    #[default]
    Nothing,
}
impl Covers {
    /// Does this plan cover that ranking row?
    pub fn covers(&self, id: &str) -> bool {
        match self {
            Covers::All(word) => word.eq_ignore_ascii_case("all"),
            Covers::Ids(ids) => ids.iter().any(|i| i == id),
            Covers::Nothing => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cli {
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub provider_key: String,
    #[serde(default)]
    pub free_plan: Option<String>,
    #[serde(default)]
    pub free_cli_only: bool,
}

/// One row of the cache table: researched per provider, optionally per model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheRow {
    pub provider_key: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub mode: String,
    /// Idle lifetime of a cached prefix.
    #[serde(default)]
    pub ttl_s: Option<u64>,
    /// Longest lifetime the caller may ask for.
    #[serde(default)]
    pub ttl_max_s: Option<u64>,
    /// Does changing the effort level lose the cache? `null` means unknown,
    /// which is not the same as "no".
    #[serde(default)]
    pub effort_breaks: Option<bool>,
    /// `model` or `provider`.
    #[serde(default)]
    pub model_scope: String,
    #[serde(default)]
    pub min_tokens: Option<u32>,
    #[serde(default)]
    pub source: Option<String>,
}

/// Where a document came from, for `ranking.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Remote,
    Cache,
    Bundled,
}

/// The document plus what the daemon knows about it.
#[derive(Debug, Clone)]
pub struct Ranking {
    pub snapshot: Snapshot,
    pub source: Source,
    /// When this process read or fetched it, unix milliseconds.
    pub fetched_at: u64,
    pub last_error: Option<String>,
    /// Ranking rows that found a catalog model on an enabled host.
    pub matched: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub source: Source,
    pub updated_at: String,
    pub fetched_at: u64,
    pub models: usize,
    pub matched: usize,
    pub error: Option<String>,
}

impl Ranking {
    pub fn status(&self) -> Status {
        Status {
            source: self.source,
            updated_at: self.snapshot.updated_at.clone(),
            fetched_at: self.fetched_at,
            models: self.snapshot.models.len(),
            matched: self.matched,
            error: self.last_error.clone(),
        }
    }
}

impl Default for Ranking {
    fn default() -> Self {
        let snapshot = parse(BUNDLED).unwrap_or_default();
        Ranking {
            snapshot,
            source: Source::Bundled,
            fetched_at: now_ms(),
            last_error: None,
            matched: 0,
        }
    }
}

/// Parse a document, refusing a version this binary cannot read.
pub fn parse(text: &str) -> Result<Snapshot> {
    let snapshot: Snapshot = serde_json::from_str(text).context("parse the ranking export")?;
    if snapshot.version > 1 {
        anyhow::bail!(
            "the ranking export is version {} and this Claude Passerelle reads up to 1",
            snapshot.version
        );
    }
    Ok(snapshot)
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Load: the cached copy if it is fresh, else fetch, else the cached copy,
/// else the bundled one. Called when the daemon starts.
pub async fn load(
    client: &reqwest::Client,
    cache_file: &std::path::Path,
    etag_file: &std::path::Path,
) -> Ranking {
    let cached = crate::store::read_json::<Snapshot>(cache_file)
        .ok()
        .flatten();
    let age = std::fs::metadata(cache_file)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.elapsed().ok())
        .map(|d| d.as_secs() as i64);

    if let Some(snapshot) = cached.as_ref().filter(|_| age.is_some_and(|a| a < DAILY)) {
        return Ranking {
            snapshot: snapshot.clone(),
            source: Source::Cache,
            fetched_at: now_ms(),
            last_error: None,
            matched: 0,
        };
    }

    match fetch(client, etag_file, cache_file).await {
        Ok(fetched) => Ranking {
            snapshot: fetched,
            source: Source::Remote,
            fetched_at: now_ms(),
            last_error: None,
            matched: 0,
        },
        Err(e) => Ranking {
            snapshot: cached.unwrap_or_else(|| parse(BUNDLED).unwrap_or_default()),
            source: if cached_is_present(cache_file) {
                Source::Cache
            } else {
                Source::Bundled
            },
            fetched_at: now_ms(),
            last_error: Some(format!("{e:#}")),
            matched: 0,
        },
    }
}

fn cached_is_present(cache_file: &std::path::Path) -> bool {
    cache_file.exists()
}

/// Fetch now, whatever the daily schedule says. Writes the cache on success,
/// and on a 304 reuses it.
pub async fn fetch(
    client: &reqwest::Client,
    etag_file: &std::path::Path,
    cache_file: &std::path::Path,
) -> Result<Snapshot> {
    let etag = std::fs::read_to_string(etag_file)
        .ok()
        .map(|s| s.trim().to_string());
    let mut request = client
        .get(RAW_URL)
        .header("accept", "application/json")
        .timeout(Duration::from_secs(30));
    if let Some(etag) = etag.as_deref().filter(|e| !e.is_empty()) {
        request = request.header("if-none-match", etag);
    }
    let response = request.send().await.context("fetch the ranking export")?;
    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        if let Some(snapshot) = crate::store::read_json::<Snapshot>(cache_file)? {
            return Ok(snapshot);
        }
        anyhow::bail!("the ranking answered 304 but no cached copy is readable");
    }
    if !response.status().is_success() {
        anyhow::bail!("the ranking export answered HTTP {}", response.status());
    }
    let fresh_etag = response
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let text = response.text().await.context("read the ranking export")?;
    let snapshot = parse(&text)?;
    crate::store::write_json(cache_file, &snapshot)?;
    if let Some(etag) = fresh_etag {
        let _ = std::fs::write(etag_file, etag);
    }
    Ok(snapshot)
}

// ---------------------------------------------------------------------------
// Mapping the ranking onto the catalog
// ---------------------------------------------------------------------------

/// The host kind that serves a `provider_key`. `openai` splits into a ChatGPT
/// subscription and a plain API key; both are accepted.
pub fn host_kinds(provider_key: &str) -> &'static [HostKind] {
    match provider_key {
        "or" => &[HostKind::OpenRouter],
        "oc" => &[HostKind::OpenCode],
        "copilot" => &[HostKind::Copilot],
        "xai" => &[HostKind::Grok],
        "openai" => &[HostKind::OpenAI],
        "mistral" => &[HostKind::Mistral],
        "google" => &[HostKind::Antigravity],
        "anthropic" => &[HostKind::AnthropicNative, HostKind::CustomAnthropic],
        _ => &[],
    }
}

/// A ranking row placed on a catalog model.
#[derive(Debug, Clone)]
pub struct Matched {
    pub ranking_id: String,
    /// `(provider_key, plan)` when a plan the person owns covers this row.
    pub plan_id: Option<(String, String)>,
    /// Catalog key `host_id/upstream_id`.
    pub key: String,
    pub host_id: String,
    pub upstream_id: String,
    pub provider_key: String,
}

/// Providers kept out of the tier rows.
///
/// Antigravity is one: its adapter rewrites the markers that make Google
/// answer 429, which is a deliberate choice for individual models, but a tier
/// row that silently lands on a model reached that way would make the ranking
/// promise something it cannot stand behind. Excluded up front, with a reason
/// the GUI shows, rather than paused on every attempt.
pub fn blocks_claude_code(kind: HostKind) -> bool {
    matches!(kind, HostKind::Antigravity)
}

/// Compare two model identifiers the way a person reads them: case, dots,
/// dashes and underscores are noise, everything else counts.
fn normalise(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    for ch in id.chars().flat_map(char::to_lowercase) {
        let ch = if ch == ':' || ch == '/' || ch == '_' || ch == ' ' || ch == '.' {
            '-'
        } else {
            ch
        };
        if ch == '-' && out.ends_with('-') {
            continue;
        }
        out.push(ch);
    }
    out.trim_matches('-').to_string()
}

/// Every catalog model of an enabled host, with its host's provider key.
fn catalog_by_kind(
    hosts: &Hosts,
    catalog: &CatalogCache,
) -> BTreeMap<HostKind, Vec<(String, String, String)>> {
    let mut out: BTreeMap<HostKind, Vec<(String, String, String)>> = BTreeMap::new();
    for host in hosts.enabled() {
        let Some(entry) = catalog.get(&host.id) else {
            continue;
        };
        for model in &entry.models {
            out.entry(host.kind).or_default().push((
                model.key.clone(),
                model.upstream_id.clone(),
                model.label.clone(),
            ));
        }
    }
    out
}

impl Ranking {
    /// Place every ranking row on a catalog model. A row with no `upstream`
    /// id is matched by its name against the host's labels; that is how the
    /// 53 rows the skill could not name an upstream id for (Copilot and the
    /// Chinese providers) still line up.
    pub fn matches(&self, hosts: &Hosts, catalog: &CatalogCache) -> Vec<Matched> {
        let pools = catalog_by_kind(hosts, catalog);
        let mut out = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for row in &self.snapshot.models {
            let kinds = host_kinds(&row.provider_key);
            if kinds.is_empty() {
                continue;
            }
            let mut hit: Option<(String, String, String)> = None;
            'search: for kind in kinds {
                let Some(pool) = pools.get(kind) else {
                    continue;
                };
                // An exact upstream id wins over a normalised one, which wins
                // over a label match.
                for upstream in &row.upstream {
                    if let Some(found) = pool.iter().find(|(_, up, _)| up == upstream) {
                        hit = Some(found.clone());
                        break 'search;
                    }
                }
                for upstream in &row.upstream {
                    let wanted = normalise(upstream);
                    if let Some(found) = pool.iter().find(|(_, up, _)| normalise(up) == wanted) {
                        hit = Some(found.clone());
                        break 'search;
                    }
                }
                // A label often carries the provider in front (`Anthropic
                // Claude Opus 5.5`), so a name that is the label's tail
                // matches too.
                let wanted = normalise(&row.name);
                if let Some(found) = pool.iter().find(|(_, _, label)| {
                    let label = normalise(label);
                    label == wanted || label.ends_with(&format!("-{wanted}"))
                }) {
                    hit = Some(found.clone());
                    break 'search;
                }
            }
            let Some((key, upstream_id, _)) = hit else {
                continue;
            };
            // Two ranking rows on one catalog model: the first one wins, so
            // the same model is never offered twice.
            if !seen.insert(key.clone()) {
                continue;
            }
            out.push(Matched {
                ranking_id: row.id.clone(),
                plan_id: None,
                key: key.clone(),
                host_id: key
                    .split_once('/')
                    .map(|(h, _)| h.to_string())
                    .unwrap_or_default(),
                upstream_id,
                provider_key: row.provider_key.clone(),
            });
        }
        out
    }

    pub fn matched_count(&self, hosts: &Hosts, catalog: &CatalogCache) -> usize {
        self.matches(hosts, catalog).len()
    }

    pub fn model(&self, id: &str) -> Option<&RankedModel> {
        self.snapshot.models.iter().find(|m| m.id == id)
    }

    /// The score of a ranking row at an effort level, stepping up to the
    /// nearest measured level when the exact one is missing.
    pub fn score_at(&self, model: &RankedModel, effort: &str) -> Option<f64> {
        let perf = model.perf_e.as_ref()?;
        if let Some(score) = perf.get(effort) {
            return Some(*score);
        }
        let ladder: Vec<&str> = if self.snapshot.efforts.is_empty() {
            EFFORTS.to_vec()
        } else {
            self.snapshot.efforts.iter().map(String::as_str).collect()
        };
        let start = ladder.iter().position(|l| *l == effort)?;
        // Above the requested level first (a stronger model is closer), then
        // below: `minimal` is published nowhere, so `low` serves it.
        for level in ladder
            .iter()
            .skip(start)
            .chain(ladder.iter().take(start).rev())
        {
            if let Some(score) = perf.get(*level) {
                return Some(*score);
            }
        }
        None
    }

    /// The band edges for a tier at an effort level.
    ///
    /// The reference is the fixed Claude model the export names for that tier,
    /// never "the best one at this effort", so a low effort cannot promote a
    /// weaker generation. Each band reaches halfway to the neighbouring tiers'
    /// references, which is how the ranking page draws them; the top and
    /// bottom tiers stay open.
    pub fn band(&self, tier: Tier, effort: &str) -> Option<Band> {
        const ORDER: [Tier; 4] = [Tier::Fable, Tier::Opus, Tier::Sonnet, Tier::Haiku];
        let ref_id = self.snapshot.tiers.get(tier.as_str())?;
        let reference = self.model(ref_id)?;
        let ref_score = self.score_at(reference, effort)?;
        let mut scores: Vec<f64> = ORDER
            .iter()
            .filter_map(|t| {
                let id = self.snapshot.tiers.get(t.as_str())?;
                self.score_at(self.model(id)?, effort)
            })
            .collect();
        scores.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let above = scores
            .iter()
            .copied()
            .filter(|s| *s > ref_score + f64::EPSILON)
            .fold(None, |acc: Option<f64>, s| {
                Some(acc.map_or(s, |a| a.min(s)))
            });
        let below = scores
            .iter()
            .copied()
            .filter(|s| *s < ref_score - f64::EPSILON)
            .fold(None, |acc: Option<f64>, s| {
                Some(acc.map_or(s, |a| a.max(s)))
            });
        Some(Band {
            reference: ref_id.clone(),
            ref_score,
            high: above
                .map(|a| (a + ref_score) / 2.0)
                .unwrap_or(f64::INFINITY),
            low: below
                .map(|b| (b + ref_score) / 2.0)
                .unwrap_or(f64::NEG_INFINITY),
        })
    }

    /// The tier a score falls in at an effort: the highest whose band starts
    /// below it. Under Haiku's band, `None`: Haiku's band has no floor of its
    /// own, so it gets the half gap to Sonnet mirrored under Haiku.
    pub fn level(&self, score: f64, effort: &str) -> Option<Tier> {
        for tier in [Tier::Fable, Tier::Opus, Tier::Sonnet] {
            if let Some(band) = self.band(tier, effort) {
                if score > band.low {
                    return Some(tier);
                }
            }
        }
        let haiku = self.band(Tier::Haiku, effort)?;
        let floor = if haiku.low.is_finite() {
            haiku.low
        } else if haiku.high.is_finite() {
            haiku.ref_score - (haiku.high - haiku.ref_score)
        } else {
            f64::NEG_INFINITY
        };
        (score > floor).then_some(Tier::Haiku)
    }

    /// The cache rules for a provider and model, most specific first.
    pub fn cache_for(&self, provider_key: &str, upstream_id: &str) -> Option<&CacheRow> {
        self.snapshot
            .cache
            .iter()
            .find(|row| row.provider_key == provider_key && row.model == upstream_id)
            .or_else(|| {
                self.snapshot.cache.iter().find(|row| {
                    row.provider_key == provider_key && (row.model == "*" || row.model.is_empty())
                })
            })
    }
}

// ---------------------------------------------------------------------------
// From the ranking to the candidate lists
// ---------------------------------------------------------------------------

/// Why a catalog model cannot be offered on a row. The GUI shows it verbatim,
/// so two implementations never disagree on the wording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Exclusion {
    NoHost,
    Unmatched,
    NoTools,
    ContextTooSmall,
    PlanForbidsCli,
    PlanNotOwned,
    CliRequired,
    HostDisabled,
    /// The provider refuses Claude Code's traffic outright (Antigravity), so
    /// no request is ever sent: pausing it would only stall the row.
    HostBlocked,
    /// Switched off by the person in this tier's list.
    Disabled,
    /// Billed per token while the person keeps tiers off API credits.
    PaidApi,
}

impl Exclusion {
    pub fn as_str(self) -> &'static str {
        match self {
            Exclusion::NoHost => "no_host",
            Exclusion::Unmatched => "unmatched",
            Exclusion::NoTools => "no_tools",
            Exclusion::ContextTooSmall => "context_too_small",
            Exclusion::PlanForbidsCli => "plan_forbids_cli",
            Exclusion::PlanNotOwned => "plan_not_owned",
            Exclusion::CliRequired => "cli_required",
            Exclusion::HostDisabled => "host_disabled",
            Exclusion::HostBlocked => "host_blocked",
            Exclusion::Disabled => "disabled",
            Exclusion::PaidApi => "paid_api",
        }
    }
}

/// How a candidate is reached, which is what the free-first policy orders by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    /// Free with no plan at all: the ranking says `free`.
    Free,
    /// Free, but only through a provider's own client.
    FreeQuota,
    /// Included in a plan the person owns.
    Plan,
    /// Billed per token.
    Paid,
}

impl Access {
    /// The ranking's own words, refined by whether a plan covers it.
    pub fn from_row(row: &RankedModel, covered_by_plan: bool) -> Access {
        match row.access.as_str() {
            "free" => Access::Free,
            "free_quota" => Access::FreeQuota,
            _ if covered_by_plan => Access::Plan,
            _ => Access::Paid,
        }
    }
}

/// One offerable model on a row.
#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    /// Catalog key `host_id/upstream_id`: one key, one model, one host.
    pub key: String,
    pub host_id: String,
    pub host_label: String,
    /// The ranking's own name for the model, plain, unlike the catalog label
    /// which often carries a provider prefix.
    pub label: String,
    /// The catalog's label, prefix and all.
    pub catalog_label: String,
    pub ranking_id: String,
    /// The ranking's provider family (`or`, `copilot`, …).
    pub provider_key: String,
    pub score: Option<f64>,
    pub confidence: String,
    /// False when the band had to be filled from below.
    pub in_band: bool,
    pub access: Access,
    pub plan: Option<(String, String)>,
    pub price_mixed: Option<f64>,
    pub context: Option<u32>,
}

/// A model the row could not offer, with the reason in words.
#[derive(Debug, Clone, Serialize)]
pub struct Excluded {
    pub ranking_id: String,
    /// Catalog key, when the row had reached one.
    pub key: Option<String>,
    /// The ranking's own name, plain.
    pub label: String,
    pub provider_key: String,
    pub reason: Exclusion,
}

impl Excluded {
    fn new(matched: &Matched, row: &RankedModel, reason: Exclusion) -> Self {
        Excluded {
            ranking_id: matched.ranking_id.clone(),
            key: Some(matched.key.clone()),
            label: row.name.clone(),
            provider_key: row.provider_key.clone(),
            reason,
        }
    }
}

/// What a row needs to know about the world to build its list.
pub struct RowContext<'a> {
    pub hosts: &'a Hosts,
    pub catalog: &'a CatalogCache,
    /// Plans the person declared.
    pub owned: &'a [crate::config::OwnedPlan],
    /// Plans an OAuth host proves by itself.
    pub implied: &'a [crate::config::OwnedPlan],
    pub allow_partial_plans: bool,
    /// Keys switched off in this tier's `(auto)` list.
    pub disabled: &'a [String],
}

impl<'a> RowContext<'a> {
    fn owns(&self, provider_key: &str, plan: &str) -> bool {
        // An empty plan name means "signed in to that provider": the host
        // proves one of its plans is paid for, not which.
        self.owned
            .iter()
            .chain(self.implied.iter())
            .any(|p| p.provider_key == provider_key && (p.plan.is_empty() || p.plan == plan))
    }

    /// The plan of this provider that covers the row, if the person owns one.
    fn covering_plan<'r>(&self, ranking: &'r Ranking, row: &RankedModel) -> Option<&'r Plan> {
        ranking.snapshot.plans.iter().find(|plan| {
            plan.provider_key == row.provider_key
                && plan.covers.covers(&row.id)
                && (self.owns(&plan.provider_key, &plan.plan)
                    || self.owns(&plan.provider_key, &plan.plan_en))
        })
    }
}

/// Build the ordered candidates of a row at an effort level.
///
/// `handpicked` is the person's own set, sorted by score; empty means the
/// `(auto)` policy decides. The band has to hold at least three reachable
/// keys, otherwise the closest scores below fill it, so a person with one or
/// two hosts still gets a usable list.
pub fn candidates(
    ranking: &Ranking,
    tier: Tier,
    effort: &str,
    order: impl Into<crate::config::TierOrder>,
    handpicked: &[String],
    ctx: &RowContext<'_>,
) -> (Option<Band>, Vec<Candidate>, Vec<Excluded>) {
    let order = order.into();
    let band = ranking.band(tier, effort);
    // Every ranking row that reached a catalog model, with its score.
    let matches = ranking.matches(ctx.hosts, ctx.catalog);
    let mut excluded: Vec<Excluded> = Vec::new();
    let mut pool: Vec<(Matched, f64)> = Vec::new();

    for matched in matches {
        let Some(row) = ranking.model(&matched.ranking_id) else {
            continue;
        };
        let Some(score) = ranking.score_at(row, effort) else {
            continue;
        };
        let Some(model) = ctx.catalog.find(&matched.key) else {
            continue;
        };
        let kind = ctx
            .hosts
            .get(&matched.host_id)
            .map(|h| h.kind)
            .unwrap_or(HostKind::CustomOpenAI);
        if blocks_claude_code(kind) {
            excluded.push(Excluded::new(&matched, row, Exclusion::HostBlocked));
            continue;
        }
        if handpicked.is_empty() && ctx.disabled.iter().any(|k| k == &matched.key) {
            excluded.push(Excluded::new(&matched, row, Exclusion::Disabled));
            continue;
        }
        // Every model a tier row offers has to answer tool calls: that is
        // what an agent does with it all day.
        if !model.tools {
            excluded.push(Excluded::new(&matched, row, Exclusion::NoTools));
            continue;
        }
        if let Some(via) = row.via_cli.as_deref() {
            // A model its provider only serves through its own CLI is out:
            // Passerelle speaks the HTTP APIs.
            let unusable = !ranking.snapshot.clis.iter().any(|c| c.key == via);
            if unusable {
                excluded.push(Excluded::new(&matched, row, Exclusion::CliRequired));
                continue;
            }
        }
        let plan = ctx.covering_plan(ranking, row);
        if let Some(plan) = plan {
            match plan.cli_ok.as_str() {
                "no" => {
                    excluded.push(Excluded::new(&matched, row, Exclusion::PlanForbidsCli));
                    continue;
                }
                "partial" if !ctx.allow_partial_plans && handpicked.is_empty() => {
                    excluded.push(Excluded::new(&matched, row, Exclusion::PlanForbidsCli));
                    continue;
                }
                _ => {}
            }
        }
        if matches!(kind, HostKind::AnthropicNative) {
            // The native Claude models are served by the Claude entry of a
            // row, never as a foreign candidate.
            continue;
        }
        if order.skip_paid && Access::from_row(row, plan.is_some()) == Access::Paid {
            excluded.push(Excluded::new(&matched, row, Exclusion::PaidApi));
            continue;
        }
        pool.push((
            Matched {
                plan_id: plan.map(|p| (p.provider_key.clone(), p.plan.clone())),
                ..matched
            },
            score,
        ));
    }

    // Handpicked: the person's own set, ordered by score.
    let handpicked_set: HashSet<&str> = handpicked.iter().map(String::as_str).collect();
    let filtered: Vec<(Matched, f64)> = if handpicked_set.is_empty() {
        let in_band: Vec<(Matched, f64)> = match &band {
            Some(band) => pool
                .iter()
                .filter(|(_, score)| band.contains(*score))
                .cloned()
                .collect(),
            None => Vec::new(),
        };
        if in_band.len() >= 3 {
            in_band
        } else {
            // Fill from below: the closest scores under the band, so a person
            // with one or two hosts still gets a list.
            let mut below: Vec<(Matched, f64)> = pool
                .iter()
                .filter(|(_, score)| band.as_ref().map(|b| *score <= b.low).unwrap_or(true))
                .cloned()
                .collect();
            below.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let mut out = in_band;
            out.extend(below);
            out
        }
    } else {
        pool.iter()
            .filter(|(matched, _)| handpicked_set.contains(matched.key.as_str()))
            .cloned()
            .collect()
    };

    // Score per dollar, computed once: a free model (no price at all) is
    // worth more than any paid one, which matches the ranking page.
    let per_dollar = |matched: &Matched, score: f64, access: Access| -> f64 {
        // Anything the person does not pay per token is worth more than any
        // model that is; the score then orders those among themselves.
        if matches!(access, Access::Free | Access::FreeQuota | Access::Plan) {
            return f64::INFINITY;
        }
        match ranking
            .model(&matched.ranking_id)
            .and_then(|m| m.price_mixed)
            .filter(|p| *p > 0.0)
        {
            Some(price) => score / price,
            None => score,
        }
    };
    let mut out: Vec<Entry> = filtered
        .into_iter()
        .map(|(matched, score)| {
            let row = ranking.model(&matched.ranking_id);
            let access = row
                .map(|row| Access::from_row(row, matched.plan_id.is_some()))
                .unwrap_or(Access::Paid);
            let plan = matched.plan_id.clone();
            let value = per_dollar(&matched, score, access);
            let price = row.and_then(|r| r.price_mixed);
            let confidence = row.map(|r| r.confidence.clone()).unwrap_or_default();
            (matched, score, access, plan, value, price, confidence)
        })
        .collect::<Vec<Entry>>();

    // Ordering. Handpicked keeps score order; auto applies its policy.
    if handpicked_set.is_empty() {
        // Two models scored alike are not the same buy: the cheaper one wins,
        // then the one measured more confidently. A same-model variant that
        // costs more (GPT-6 Astra Pro is Astra with `reasoning.mode: pro`)
        // therefore never jumps ahead of the plain one. The key ends every
        // comparison, so two hosts serving one model never swap places.
        let tie = |a: &Entry, b: &Entry| {
            cheaper(a.5, b.5)
                .then_with(|| confidence_rank(&a.6).cmp(&confidence_rank(&b.6)))
                .then_with(|| a.0.key.cmp(&b.0.key))
        };
        use crate::config::{AccessGroup, SortDir, TierPolicy};
        // The kinds of access asked first come first, in their order; the
        // others share the last place.
        let group = |access: Access| match access {
            Access::Plan => AccessGroup::Plan,
            Access::Paid => AccessGroup::Api,
            Access::Free | Access::FreeQuota => AccessGroup::Free,
        };
        let rank = |access: Access| {
            order
                .priority
                .iter()
                .position(|g| *g == group(access))
                .unwrap_or(order.priority.len())
        };
        let measure = |a: &Entry, b: &Entry| {
            let best_first = match order.policy {
                TierPolicy::BestScore => desc(a.1, b.1),
                // Equal value means either two priceless models or none
                // priced: the better score then decides.
                TierPolicy::Value => desc(a.4, b.4).then_with(|| desc(a.1, b.1)),
            };
            match order.dir {
                SortDir::Desc => best_first,
                SortDir::Asc => best_first.reverse(),
            }
        };
        out.sort_by(|a, b| {
            rank(a.2)
                .cmp(&rank(b.2))
                .then_with(|| measure(a, b))
                .then_with(|| tie(a, b))
        });
    } else {
        out.sort_by(|a, b| {
            desc(a.1, b.1)
                .then_with(|| cheaper(a.5, b.5))
                .then_with(|| a.0.key.cmp(&b.0.key))
        });
    }

    let list: Vec<Candidate> = out
        .into_iter()
        .map(|(matched, score, access, plan, _, _, _)| {
            let model = ctx.catalog.find(&matched.key);
            let row = ranking.model(&matched.ranking_id);
            Candidate {
                key: matched.key.clone(),
                host_id: matched.host_id.clone(),
                host_label: ctx
                    .hosts
                    .get(&matched.host_id)
                    .map(|h| h.label.clone())
                    .unwrap_or_else(|| matched.host_id.clone()),
                // The ranking's name is plain by design; the catalog label
                // often carries the provider in front.
                label: row
                    .map(|r| r.name.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| matched.upstream_id.clone()),
                catalog_label: model
                    .map(|m| m.label.clone())
                    .unwrap_or_else(|| matched.upstream_id.clone()),
                ranking_id: matched.ranking_id.clone(),
                provider_key: matched.provider_key.clone(),
                score: Some(score),
                confidence: ranking
                    .model(&matched.ranking_id)
                    .map(|m| m.confidence.clone())
                    .unwrap_or_default(),
                in_band: band.as_ref().map(|b| b.contains(score)).unwrap_or(false),
                access,
                plan,
                price_mixed: ranking
                    .model(&matched.ranking_id)
                    .and_then(|m| m.price_mixed),
                context: model.map(|m| m.context),
            }
        })
        .collect();

    (band, list, excluded)
}

/// A candidate under construction: the match, its score, how it is reached,
/// its plan, its score per dollar, its price and its measurement confidence.
type Entry = (
    Matched,
    f64,
    Access,
    Option<(String, String)>,
    f64,
    Option<f64>,
    String,
);

/// Sort a score descending, never returning an inconsistent ordering: a NaN
/// score would otherwise make `sort_by` panic.
fn desc(a: f64, b: f64) -> std::cmp::Ordering {
    b.partial_cmp(&a).unwrap_or(std::cmp::Ordering::Equal)
}

/// Cheaper first. A row with no published price is not treated as free: it
/// goes after the priced ones, since nothing says it costs nothing.
fn cheaper(a: Option<f64>, b: Option<f64>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// A better-measured score comes first when two models otherwise tie.
fn confidence_rank(confidence: &str) -> u8 {
    match confidence {
        "high" => 0,
        "medium" => 1,
        _ => 2,
    }
}

/// A band of the ranking: the scores that fall in one tier at one effort.
#[derive(Debug, Clone, Serialize)]
pub struct Band {
    pub reference: String,
    pub ref_score: f64,
    /// Exclusive upper edge; infinite when nothing scores higher.
    pub high: f64,
    /// Inclusive lower edge; infinite when nothing scores lower.
    pub low: f64,
}

impl Band {
    pub fn contains(&self, score: f64) -> bool {
        score > self.low && score <= self.high
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> Snapshot {
        parse(BUNDLED).expect("the bundled export parses")
    }

    #[test]
    fn the_bundled_export_reads() {
        let s = snapshot();
        assert_eq!(s.version, 1);
        assert!(!s.models.is_empty(), "the export carries models");
        assert_eq!(s.tiers.len(), 4, "four tier references");
        assert_eq!(
            s.claude.get("opus").map(String::as_str),
            Some("claude-opus-5-5")
        );
        // Every tier reference must exist in the model list.
        for id in s.tiers.values() {
            assert!(s.models.iter().any(|m| &m.id == id), "{id} is not a model");
        }
    }

    #[test]
    fn a_newer_version_is_refused() {
        let text = r#"{"version": 2, "models": []}"#;
        assert!(parse(text).is_err());
        assert!(parse(r#"{"version": 1}"#).is_ok());
    }

    #[test]
    fn covers_reads_both_shapes() {
        let all: Covers = serde_json::from_str(r#""all""#).unwrap();
        assert!(all.covers("anything"));
        let ids: Covers = serde_json::from_str(r#"["a", "b"]"#).unwrap();
        assert!(ids.covers("a"));
        assert!(!ids.covers("c"));
    }

    #[test]
    fn an_unmeasured_effort_steps_to_a_measured_one() {
        let text = r#"{"version":1,"efforts":["max","xhigh","high","medium","low","minimal","none"],
            "models":[{"id":"m","provider_key":"or","name":"M",
            "perf_e":{"high":50.0,"low":40.0}}]}"#;
        let ranking = Ranking {
            snapshot: parse(text).unwrap(),
            source: Source::Bundled,
            fetched_at: 0,
            last_error: None,
            matched: 0,
        };
        let model = ranking.model("m").unwrap();
        assert_eq!(ranking.score_at(model, "high"), Some(50.0));
        // `minimal` is published nowhere: `low` is the closest below.
        assert_eq!(ranking.score_at(model, "minimal"), Some(40.0));
        // `max` is closer to `high` than to `low`.
        assert_eq!(ranking.score_at(model, "max"), Some(50.0));
    }

    #[test]
    fn a_band_sits_between_its_neighbours() {
        let text = r#"{"version":1,"efforts":["high"],
            "tiers":{"fable":"f","opus":"ref","sonnet":"s","haiku":"h"},
            "models":[
              {"id":"f","provider_key":"or","name":"F","perf_e":{"high":60.0}},
              {"id":"ref","provider_key":"or","name":"Ref","perf_e":{"high":50.0}},
              {"id":"s","provider_key":"or","name":"S","perf_e":{"high":40.0}},
              {"id":"h","provider_key":"or","name":"H","perf_e":{"high":30.0}}]}"#;
        let ranking = Ranking {
            snapshot: parse(text).unwrap(),
            source: Source::Bundled,
            fetched_at: 0,
            last_error: None,
            matched: 0,
        };
        // Halfway to the neighbouring tiers: (60 + 50) / 2 and (50 + 40) / 2.
        let band = ranking.band(Tier::Opus, "high").unwrap();
        assert_eq!(band.ref_score, 50.0);
        assert_eq!(band.high, 55.0);
        assert_eq!(band.low, 45.0);
        assert!(band.contains(50.0));
        assert!(band.contains(55.0));
        assert!(!band.contains(45.0));
        assert!(!band.contains(60.0));
        // The top and bottom tiers stay open.
        let fable = ranking.band(Tier::Fable, "high").unwrap();
        assert_eq!(fable.high, f64::INFINITY);
        assert_eq!(fable.low, 55.0);
        let haiku = ranking.band(Tier::Haiku, "high").unwrap();
        assert_eq!(haiku.low, f64::NEG_INFINITY);
        assert_eq!(haiku.high, 35.0);
    }

    #[test]
    fn identifiers_compare_the_way_a_person_reads_them() {
        assert_eq!(normalise("claude-opus-5.5"), "claude-opus-5-5");
        assert_eq!(normalise("z-ai/glm-5.2:free"), "z-ai-glm-5-2-free");
        assert_eq!(normalise("GPT___6__Astra"), "gpt-6-astra");
        assert_eq!(normalise("claude-fable-5-1"), normalise("claude.fable.5.1"));
    }

    #[test]
    fn a_row_without_an_upstream_id_still_finds_its_model() {
        let mut hosts = Hosts::default();
        hosts.hosts.push(crate::hosts::Host {
            id: "github-copilot-1".into(),
            kind: HostKind::Copilot,
            enabled: true,
            ..Default::default()
        });
        let mut catalog = CatalogCache::default();
        catalog.put(
            "github-copilot-1",
            crate::catalog::HostCatalog {
                fetched_at: String::new(),
                models: vec![model_ref(
                    "github-copilot-1",
                    "claude-opus-5.5",
                    "Anthropic Claude Opus 5.5",
                )],
            },
        );
        let text = r#"{"version":1,"models":[
            {"id":"claude-opus-55-copilot","name":"Claude Opus 5.5","provider_key":"copilot","upstream":[]}]}"#;
        let ranking = Ranking {
            snapshot: parse(text).unwrap(),
            source: Source::Bundled,
            fetched_at: 0,
            last_error: None,
            matched: 0,
        };
        let matched = ranking.matches(&hosts, &catalog);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].key, "github-copilot-1/claude-opus-5.5");
        assert_eq!(matched[0].upstream_id, "claude-opus-5.5");
    }

    #[test]
    fn an_exact_upstream_id_wins_over_a_label_match() {
        let mut hosts = Hosts::default();
        hosts.hosts.push(crate::hosts::Host {
            id: "openrouter-1".into(),
            kind: HostKind::OpenRouter,
            enabled: true,
            ..Default::default()
        });
        let mut catalog = CatalogCache::default();
        catalog.put(
            "openrouter-1",
            crate::catalog::HostCatalog {
                fetched_at: String::new(),
                models: vec![
                    model_ref("openrouter-1", "other/exact", "GLM 5.2"),
                    model_ref("openrouter-1", "z-ai/glm-5.2", "Something Else"),
                ],
            },
        );
        let text = r#"{"version":1,"models":[
            {"id":"glm","name":"GLM 5.2","provider_key":"or","upstream":["z-ai/glm-5.2"]}]}"#;
        let ranking = Ranking {
            snapshot: parse(text).unwrap(),
            source: Source::Bundled,
            fetched_at: 0,
            last_error: None,
            matched: 0,
        };
        let matched = ranking.matches(&hosts, &catalog);
        assert_eq!(matched[0].upstream_id, "z-ai/glm-5.2");
    }

    #[test]
    fn a_disabled_host_matches_nothing() {
        let mut hosts = Hosts::default();
        hosts.hosts.push(crate::hosts::Host {
            id: "openrouter-1".into(),
            kind: HostKind::OpenRouter,
            enabled: false,
            ..Default::default()
        });
        let mut catalog = CatalogCache::default();
        catalog.put(
            "openrouter-1",
            crate::catalog::HostCatalog {
                fetched_at: String::new(),
                models: vec![model_ref("openrouter-1", "z-ai/glm-5.2", "GLM 5.2")],
            },
        );
        let ranking = Ranking {
            snapshot: snapshot(),
            source: Source::Bundled,
            fetched_at: 0,
            last_error: None,
            matched: 0,
        };
        assert!(ranking.matches(&hosts, &catalog).is_empty());
    }

    // --- candidate lists ------------------------------------------------

    fn world() -> (Hosts, CatalogCache) {
        let mut hosts = Hosts::default();
        for (id, kind, label) in [
            ("openrouter-1", HostKind::OpenRouter, "OpenRouter"),
            ("opencode-1", HostKind::OpenCode, "OpenCode Zen"),
        ] {
            hosts.hosts.push(crate::hosts::Host {
                id: id.into(),
                kind,
                label: label.into(),
                enabled: true,
                ..Default::default()
            });
        }
        let mut catalog = CatalogCache::default();
        catalog.put(
            "openrouter-1",
            crate::catalog::HostCatalog {
                fetched_at: String::new(),
                models: vec![
                    model_ref("openrouter-1", "z-ai/glm-5.2:free", "GLM 5.2"),
                    model_ref("openrouter-1", "qwen/cheap", "Qwen Cheap"),
                ],
            },
        );
        catalog.put(
            "opencode-1",
            crate::catalog::HostCatalog {
                fetched_at: String::new(),
                models: vec![model_ref("opencode-1", "kimi-k3", "Kimi K3")],
            },
        );
        (hosts, catalog)
    }

    fn tiers_ranking() -> Ranking {
        let text = r#"{"version":1,"efforts":["max","xhigh","high","medium","low","minimal","none"],
          "tiers":{"fable":"fable","opus":"ref","sonnet":"sonnet","haiku":"haiku"},
          "models":[
            {"id":"fable","provider_key":"or","name":"Fable","perf_e":{"high":60.0},"access":"paid"},
            {"id":"ref","provider_key":"or","name":"Ref","perf_e":{"high":50.0},"access":"paid"},
            {"id":"sonnet","provider_key":"or","name":"Sonnet","perf_e":{"high":40.0},"access":"paid"},
            {"id":"haiku","provider_key":"or","name":"Haiku","perf_e":{"high":30.0},"access":"paid"},
            {"id":"glm","provider_key":"or","name":"GLM 5.2","upstream":["z-ai/glm-5.2:free"],
             "perf_e":{"high":50.0},"access":"free","confidence":"high"},
            {"id":"kimi","provider_key":"oc","name":"Kimi K3","upstream":["kimi-k3"],
             "perf_e":{"high":48.0},"access":"free_quota","confidence":"medium"},
            {"id":"qwen","provider_key":"or","name":"Qwen Cheap","upstream":["qwen/cheap"],
             "perf_e":{"high":52.0},"access":"paid","price_mixed":1.0,"confidence":"low"}]}"#;
        Ranking {
            snapshot: parse(text).unwrap(),
            source: Source::Bundled,
            fetched_at: 0,
            last_error: None,
            matched: 0,
        }
    }

    fn row_context<'a>(hosts: &'a Hosts, catalog: &'a CatalogCache) -> RowContext<'a> {
        RowContext {
            hosts,
            catalog,
            owned: &[],
            implied: &[],
            allow_partial_plans: false,
            disabled: &[],
        }
    }

    #[test]
    fn a_list_starts_with_the_band_and_orders_free_first() {
        let ranking = tiers_ranking();
        let (hosts, catalog) = world();
        let ctx = row_context(&hosts, &catalog);
        let (band, list, _) = candidates(&ranking, Tier::Opus, "high", free_first(), &[], &ctx);
        let band = band.unwrap();
        assert_eq!(band.low, 45.0);
        assert_eq!(band.high, 55.0);
        // Free first, then free-through-a-client, then paid: the score only
        // orders models of the same access kind.
        assert_eq!(list[0].key, "openrouter-1/z-ai/glm-5.2:free");
        assert_eq!(list[0].access, Access::Free);
        assert!(list[0].in_band);
        assert_eq!(list[1].key, "opencode-1/kimi-k3");
        assert_eq!(list[1].access, Access::FreeQuota);
        assert_eq!(list[2].key, "openrouter-1/qwen/cheap");
        assert_eq!(list[2].access, Access::Paid);
    }

    #[test]
    fn a_score_has_the_level_of_the_band_it_falls_in_and_none_under_haiku() {
        use crate::config::Fit;
        let ranking = tiers_ranking();
        // References 60, 50, 40, 30: bands start at 55, 45, 35; Haiku's floor
        // mirrors its half gap to Sonnet, at 25.
        assert_eq!(ranking.level(58.0, "high"), Some(Tier::Fable));
        assert_eq!(ranking.level(50.0, "high"), Some(Tier::Opus));
        assert_eq!(ranking.level(44.0, "high"), Some(Tier::Sonnet));
        assert_eq!(ranking.level(26.0, "high"), Some(Tier::Haiku));
        assert_eq!(ranking.level(24.0, "high"), None);
        assert_eq!(Fit::of(Tier::Opus, Some(Tier::Fable)), Fit::Equivalent);
        assert_eq!(Fit::of(Tier::Opus, Some(Tier::Opus)), Fit::Equivalent);
        assert_eq!(Fit::of(Tier::Fable, Some(Tier::Opus)), Fit::Below);
        assert_eq!(Fit::of(Tier::Haiku, None), Fit::Out);
    }

    #[test]
    fn without_api_credits_paid_models_are_excluded_with_their_reason() {
        use crate::config::TierOrder;
        let ranking = tiers_ranking();
        let (hosts, catalog) = world();
        let ctx = row_context(&hosts, &catalog);
        let no_paid = TierOrder {
            skip_paid: true,
            ..Default::default()
        };
        let (_, list, excluded) = candidates(&ranking, Tier::Opus, "high", no_paid, &[], &ctx);
        assert!(!list.is_empty());
        assert!(list.iter().all(|c| c.access != Access::Paid));
        assert!(excluded
            .iter()
            .any(|x| x.reason == Exclusion::PaidApi && x.key.as_deref() == Some("openrouter-1/qwen/cheap")));
    }

    #[test]
    fn a_priority_puts_its_kind_of_access_first_and_asc_reverses() {
        use crate::config::{AccessGroup, SortDir, TierOrder, TierPolicy};
        let ranking = tiers_ranking();
        let (hosts, catalog) = world();
        let ctx = row_context(&hosts, &catalog);
        let api_first = TierOrder {
            priority: vec![AccessGroup::Api],
            ..Default::default()
        };
        let (_, list, _) = candidates(&ranking, Tier::Opus, "high", api_first, &[], &ctx);
        assert_eq!(list[0].access, Access::Paid);
        let (_, best, _) = candidates(
            &ranking,
            Tier::Opus,
            "high",
            TierPolicy::BestScore,
            &[],
            &ctx,
        );
        let asc = TierOrder {
            dir: SortDir::Asc,
            ..Default::default()
        };
        let (_, worst, _) = candidates(&ranking, Tier::Opus, "high", asc, &[], &ctx);
        assert_eq!(worst.first().unwrap().key, best.last().unwrap().key);
    }

    #[test]
    fn best_score_ignores_the_access_kind() {
        let ranking = tiers_ranking();
        let (hosts, catalog) = world();
        let ctx = row_context(&hosts, &catalog);
        let (_, list, _) = candidates(
            &ranking,
            Tier::Opus,
            "high",
            crate::config::TierPolicy::BestScore,
            &[],
            &ctx,
        );
        assert_eq!(list[0].key, "openrouter-1/qwen/cheap");
        assert_eq!(list[1].key, "openrouter-1/z-ai/glm-5.2:free");
    }

    #[test]
    fn value_puts_a_free_model_first_whatever_its_score() {
        let ranking = tiers_ranking();
        let (hosts, catalog) = world();
        let ctx = row_context(&hosts, &catalog);
        let (_, list, _) = candidates(
            &ranking,
            Tier::Opus,
            "high",
            crate::config::TierPolicy::Value,
            &[],
            &ctx,
        );
        // GLM is free, so its value is infinite even at 50 against Qwen's 52.
        assert_eq!(list[0].key, "openrouter-1/z-ai/glm-5.2:free");
    }

    #[test]
    fn a_thin_band_fills_from_below() {
        let ranking = tiers_ranking();
        let (hosts, catalog) = world();
        let ctx = row_context(&hosts, &catalog);
        // Fable's band at high is (55, +inf): only nothing is in it.
        let (band, list, _) = candidates(
            &ranking,
            Tier::Fable,
            "high",
            crate::config::TierPolicy::BestScore,
            &[],
            &ctx,
        );
        assert_eq!(band.unwrap().low, 55.0);
        // Nothing scores above 55, so the list fills with the closest below,
        // in descending order.
        assert_eq!(list[0].key, "openrouter-1/qwen/cheap");
        assert_eq!(list[0].score, Some(52.0));
        assert!(!list[0].in_band);
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn handpicked_keeps_only_the_persons_keys_in_score_order() {
        let ranking = tiers_ranking();
        let (hosts, catalog) = world();
        let ctx = row_context(&hosts, &catalog);
        let picked = vec![
            "openrouter-1/z-ai/glm-5.2:free".to_string(),
            "opencode-1/kimi-k3".to_string(),
        ];
        let (_, list, _) = candidates(
            &ranking,
            Tier::Opus,
            "high",
            crate::config::TierPolicy::Value,
            &picked,
            &ctx,
        );
        // The policy is ignored: the person's set is ordered by score, and
        // Qwen is not in it even though it scores highest.
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].key, "openrouter-1/z-ai/glm-5.2:free");
        assert_eq!(list[1].key, "opencode-1/kimi-k3");
    }

    #[test]
    fn a_plan_the_person_owns_turns_a_model_into_plan_access() {
        let ranking = Ranking {
            snapshot: parse(
                r#"{"version":1,"efforts":["high"],
                "tiers":{"opus":"ref","fable":"fable","sonnet":"sonnet","haiku":"haiku"},
                "models":[
                  {"id":"ref","provider_key":"or","name":"Ref","perf_e":{"high":50.0}},
                  {"id":"fable","provider_key":"or","name":"F","perf_e":{"high":60.0}},
                  {"id":"sonnet","provider_key":"or","name":"S","perf_e":{"high":40.0}},
                  {"id":"haiku","provider_key":"or","name":"H","perf_e":{"high":30.0}},
                  {"id":"kimi","provider_key":"oc","name":"Kimi K3","upstream":["kimi-k3"],
                   "perf_e":{"high":49.0},"access":"paid"}],
                "plans":[{"provider_key":"oc","plan":"Zen","covers":["kimi"],"cli_ok":"yes"}]}"#,
            )
            .unwrap(),
            source: Source::Bundled,
            fetched_at: 0,
            last_error: None,
            matched: 0,
        };
        let (hosts, catalog) = world();
        let owned = vec![crate::config::OwnedPlan {
            provider_key: "oc".into(),
            plan: "Zen".into(),
        }];
        let ctx = RowContext {
            hosts: &hosts,
            catalog: &catalog,
            owned: &owned,
            implied: &[],
            allow_partial_plans: false,
            disabled: &[],
        };
        let (_, list, _) = candidates(&ranking, Tier::Opus, "high", free_first(), &[], &ctx);
        let kimi = list.iter().find(|c| c.key == "opencode-1/kimi-k3").unwrap();
        assert_eq!(kimi.access, Access::Plan);
        assert_eq!(kimi.plan, Some(("oc".to_string(), "Zen".to_string())));
    }

    #[test]
    fn a_model_without_tool_support_is_excluded_with_its_reason() {
        let ranking = tiers_ranking();
        let mut hosts = Hosts::default();
        hosts.hosts.push(crate::hosts::Host {
            id: "openrouter-1".into(),
            kind: HostKind::OpenRouter,
            enabled: true,
            ..Default::default()
        });
        let mut catalog = CatalogCache::default();
        let mut no_tools = model_ref("openrouter-1", "z-ai/glm-5.2:free", "GLM 5.2");
        no_tools.tools = false;
        catalog.put(
            "openrouter-1",
            crate::catalog::HostCatalog {
                fetched_at: String::new(),
                models: vec![no_tools],
            },
        );
        let ctx = row_context(&hosts, &catalog);
        let (_, list, excluded) = candidates(
            &ranking,
            Tier::Opus,
            "high",
            crate::config::TierPolicy::BestScore,
            &[],
            &ctx,
        );
        assert!(list.is_empty());
        assert_eq!(excluded[0].reason, Exclusion::NoTools);
        assert_eq!(excluded[0].reason.as_str(), "no_tools");
        assert_eq!(excluded[0].provider_key, "or");
    }

    #[test]
    fn a_model_switched_off_leaves_the_auto_list_but_stays_listed() {
        let ranking = tiers_ranking();
        let mut hosts = Hosts::default();
        hosts.hosts.push(crate::hosts::Host {
            id: "openrouter-1".into(),
            kind: HostKind::OpenRouter,
            enabled: true,
            ..Default::default()
        });
        let mut catalog = CatalogCache::default();
        catalog.put(
            "openrouter-1",
            crate::catalog::HostCatalog {
                fetched_at: String::new(),
                models: vec![model_ref("openrouter-1", "z-ai/glm-5.2:free", "GLM 5.2")],
            },
        );
        let off = vec!["openrouter-1/z-ai/glm-5.2:free".to_string()];
        let ctx = RowContext {
            disabled: &off,
            ..row_context(&hosts, &catalog)
        };
        let (_, list, excluded) = candidates(
            &ranking,
            Tier::Opus,
            "high",
            crate::config::TierPolicy::BestScore,
            &[],
            &ctx,
        );
        assert!(list.is_empty());
        assert_eq!(excluded[0].reason.as_str(), "disabled");
        // A handpicked list is the person's own: switching off does not apply.
        let (_, list, _) = candidates(
            &ranking,
            Tier::Opus,
            "high",
            crate::config::TierPolicy::BestScore,
            &off,
            &ctx,
        );
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn a_blocked_provider_is_excluded_not_paused() {
        let mut hosts = Hosts::default();
        hosts.hosts.push(crate::hosts::Host {
            id: "antigravity-1".into(),
            kind: HostKind::Antigravity,
            enabled: true,
            ..Default::default()
        });
        let mut catalog = CatalogCache::default();
        catalog.put(
            "antigravity-1",
            crate::catalog::HostCatalog {
                fetched_at: String::new(),
                models: vec![model_ref(
                    "antigravity-1",
                    "gemini-4-hydrogen",
                    "Gemini 4 Hydrogen",
                )],
            },
        );
        let ranking = Ranking {
            snapshot: parse(
                r#"{"version":1,"efforts":["high"],
                "tiers":{"opus":"ref","fable":"fable","sonnet":"sonnet","haiku":"haiku"},
                "models":[
                  {"id":"ref","provider_key":"or","name":"Ref","perf_e":{"high":50.0}},
                  {"id":"fable","provider_key":"or","name":"F","perf_e":{"high":60.0}},
                  {"id":"sonnet","provider_key":"or","name":"S","perf_e":{"high":40.0}},
                  {"id":"haiku","provider_key":"or","name":"H","perf_e":{"high":30.0}},
                  {"id":"gem","provider_key":"google","name":"Gemini 4 Hydrogen",
                   "upstream":["gemini-4-hydrogen"],"perf_e":{"high":51.0}}]}"#,
            )
            .unwrap(),
            source: Source::Bundled,
            fetched_at: 0,
            last_error: None,
            matched: 0,
        };
        let ctx = row_context(&hosts, &catalog);
        let (_, list, excluded) = candidates(
            &ranking,
            Tier::Opus,
            "high",
            crate::config::TierPolicy::BestScore,
            &[],
            &ctx,
        );
        assert!(list.is_empty(), "{list:?}");
        assert_eq!(excluded[0].reason, Exclusion::HostBlocked);
        assert_eq!(excluded[0].reason.as_str(), "host_blocked");
        assert_eq!(
            excluded[0].key.as_deref(),
            Some("antigravity-1/gemini-4-hydrogen")
        );
        assert_eq!(excluded[0].provider_key, "google");
    }

    #[test]
    fn a_pricier_twin_never_leads_its_plain_model() {
        // Astra and Astra Pro score alike; the plain one is cheaper.
        let ranking = Ranking {
            snapshot: parse(
                r#"{"version":1,"efforts":["high"],
                "tiers":{"opus":"ref","fable":"fable","sonnet":"sonnet","haiku":"haiku"},
                "models":[
                  {"id":"ref","provider_key":"or","name":"Ref","perf_e":{"high":50.0}},
                  {"id":"fable","provider_key":"or","name":"F","perf_e":{"high":60.0}},
                  {"id":"sonnet","provider_key":"or","name":"S","perf_e":{"high":40.0}},
                  {"id":"haiku","provider_key":"or","name":"H","perf_e":{"high":30.0}},
                  {"id":"pro","provider_key":"oc","name":"Astra Pro","upstream":["astra-pro"],
                   "perf_e":{"high":54.9},"price_mixed":30.0,"confidence":"high"},
                  {"id":"plain","provider_key":"oc","name":"Astra","upstream":["astra"],
                   "perf_e":{"high":54.9},"price_mixed":10.0,"confidence":"high"}]}"#,
            )
            .unwrap(),
            source: Source::Bundled,
            fetched_at: 0,
            last_error: None,
            matched: 0,
        };
        let mut hosts = Hosts::default();
        hosts.hosts.push(crate::hosts::Host {
            id: "opencode-1".into(),
            kind: HostKind::OpenCode,
            enabled: true,
            ..Default::default()
        });
        let mut catalog = CatalogCache::default();
        catalog.put(
            "opencode-1",
            crate::catalog::HostCatalog {
                fetched_at: String::new(),
                models: vec![
                    model_ref("opencode-1", "astra-pro", "Astra Pro"),
                    model_ref("opencode-1", "astra", "Astra"),
                ],
            },
        );
        let ctx = row_context(&hosts, &catalog);
        for policy in [
            crate::config::TierOrder::from(crate::config::TierPolicy::BestScore),
            free_first(),
        ] {
            let (_, list, _) = candidates(&ranking, Tier::Opus, "high", policy.clone(), &[], &ctx);
            assert_eq!(list[0].key, "opencode-1/astra", "{policy:?}");
            assert_eq!(list[1].key, "opencode-1/astra-pro");
        }
    }

    #[test]
    fn a_candidate_carries_the_rankings_own_name_and_its_host_label() {
        let ranking = tiers_ranking();
        let (hosts, catalog) = world();
        let ctx = row_context(&hosts, &catalog);
        let (_, list, _) = candidates(&ranking, Tier::Opus, "high", free_first(), &[], &ctx);
        let first = &list[0];
        // `label` is the ranking's name, `catalog_label` the provider-prefixed
        // one: the GUI can show either without trimming strings itself.
        assert_eq!(first.label, "GLM 5.2");
        assert_eq!(first.catalog_label, "GLM 5.2");
        assert_eq!(first.provider_key, "or");
        // A host always has a label in practice; the id is the fallback.
        assert_eq!(first.host_label, "OpenRouter");
    }

    /// Free first, then plans, then paid per token: what `free_first` was.
    fn free_first() -> crate::config::TierOrder {
        use crate::config::AccessGroup;
        crate::config::TierOrder {
            priority: vec![AccessGroup::Free, AccessGroup::Plan, AccessGroup::Api],
            ..Default::default()
        }
    }

    fn model_ref(host_id: &str, upstream_id: &str, label: &str) -> crate::catalog::ModelRef {
        crate::catalog::ModelRef {
            key: format!("{host_id}/{upstream_id}"),
            host_id: host_id.into(),
            upstream_id: upstream_id.into(),
            label: label.into(),
            context: 200_000,
            max_output: 8192,
            tools: true,
            vision: false,
            pdf: false,
            reasoning: true,
            structured_outputs: false,
            cache: crate::catalog::CacheSupport::Automatic,
            free: false,
            pricing: Default::default(),
            capabilities_source: String::new(),
            last_seen: String::new(),
            family: String::new(),
            latest: true,
            efforts: Vec::new(),
            canonical_id: String::new(),
        }
    }
}
