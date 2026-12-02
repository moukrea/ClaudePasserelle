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
    "https://raw.githubusercontent.com/moukrea/passerelle/main/data/passerelle.json";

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub provider_key: String,
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub plan_en: String,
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
    let snapshot: Snapshot =
        serde_json::from_str(text).context("parse the ranking export")?;
    if snapshot.version > 1 {
        anyhow::bail!(
            "the ranking export is version {} and this Passerelle reads up to 1",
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
    let cached = crate::store::read_json::<Snapshot>(cache_file).ok().flatten();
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
    let etag = std::fs::read_to_string(etag_file).ok().map(|s| s.trim().to_string());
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
        "anthropic" => &[HostKind::AnthropicNative],
        _ => &[],
    }
}

/// A ranking row placed on a catalog model.
#[derive(Debug, Clone)]
pub struct Matched {
    pub ranking_id: String,
    /// Catalog key `host_id/upstream_id`.
    pub key: String,
    pub host_id: String,
    pub upstream_id: String,
    pub provider_key: String,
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
                let Some(pool) = pools.get(kind) else { continue };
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
                key: key.clone(),
                host_id: key.split_once('/').map(|(h, _)| h.to_string()).unwrap_or_default(),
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
        for level in ladder.iter().skip(start).chain(ladder.iter().take(start).rev()) {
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
            .fold(None, |acc: Option<f64>, s| Some(acc.map_or(s, |a| a.min(s))));
        let below = scores
            .iter()
            .copied()
            .filter(|s| *s < ref_score - f64::EPSILON)
            .fold(None, |acc: Option<f64>, s| Some(acc.map_or(s, |a| a.max(s))));
        Some(Band {
            reference: ref_id.clone(),
            ref_score,
            high: above.map(|a| (a + ref_score) / 2.0).unwrap_or(f64::INFINITY),
            low: below.map(|b| (b + ref_score) / 2.0).unwrap_or(f64::NEG_INFINITY),
        })
    }

    /// The cache rules for a provider and model, most specific first.
    pub fn cache_for(&self, provider_key: &str, upstream_id: &str) -> Option<&CacheRow> {
        self.snapshot
            .cache
            .iter()
            .find(|row| row.provider_key == provider_key && row.model == upstream_id)
            .or_else(|| {
                self.snapshot
                    .cache
                    .iter()
                    .find(|row| row.provider_key == provider_key && (row.model == "*" || row.model.is_empty()))
            })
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
        assert_eq!(s.claude.get("opus").map(String::as_str), Some("claude-opus-5-5"));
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
                models: vec![model_ref("github-copilot-1", "claude-opus-5.5", "Anthropic Claude Opus 5.5")],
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
#[test]
fn a_first_run_against_the_real_catalog() {
    let dir = std::env::temp_dir().join(format!("rank-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let real = std::path::Path::new("/home/emeric/.local/state/passerelle/models.json");
    let real_hosts = std::path::Path::new("/home/emeric/.config/passerelle/hosts.toml");
    if !real.exists() || !real_hosts.exists() { return; }
    let mut catalog = crate::catalog::CatalogCache::load(real).unwrap();
    catalog.refresh_latest();
    let hosts = crate::hosts::Hosts::load(real_hosts).unwrap();
    let ranking = Ranking::default();
    let matched = ranking.matches(&hosts, &catalog);
    eprintln!("RANKING rows={} matched={}", ranking.snapshot.models.len(), matched.len());
    let mut by_host: std::collections::BTreeMap<String, usize> = Default::default();
    for m in &matched { *by_host.entry(m.host_id.clone()).or_default() += 1; }
    for (h, n) in by_host { eprintln!("  {h}: {n}"); }
    let b = ranking.band(crate::config::Tier::Opus, "high").unwrap();
    eprintln!("OPUS HIGH band: ref={} score={} low={} high={}", b.reference, b.ref_score, b.low, b.high);
}

}
