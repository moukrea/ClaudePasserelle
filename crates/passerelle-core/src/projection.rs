//! Projection of the Passerelle catalog into Claude Code's `/model` picker.
//!
//! The catalog is the source of truth; this module chooses which rows Claude
//! Code sees, generates stable opaque aliases (they must contain `claude` and
//! no foreign model token), and prepares the matching `modelSettings`.

use crate::catalog::{CatalogCache, ModelRef};
use crate::config::{PickerProjection, ProjectionMode, ProviderMode};
use crate::hosts::Hosts;
use crate::settings::claude::ModelPickerRow;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AliasTarget {
    pub alias: String,
    pub key: String,
    pub host_id: String,
    pub upstream_id: String,
    /// The model name Claude Code sees in responses.
    pub virtual_model: String,
    pub label: String,
    pub context: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PickerBuild {
    pub rows: Vec<ModelPickerRow>,
    pub model_settings: BTreeMap<String, Value>,
    pub aliases: BTreeMap<String, AliasTarget>,
}

/// True when an upstream model id denotes an Anthropic/Claude model, even when
/// it is served through a foreign host (OpenRouter, an aggregator, ...).
/// Used to keep the native default for Anthropic main models while foreign
/// main models follow themselves for internal tier requests.
pub fn is_anthropic_model(upstream_id: &str) -> bool {
    let lower = upstream_id.to_ascii_lowercase();
    lower.starts_with("anthropic/") || lower.starts_with("claude") || lower.contains("/claude")
}

/// The provider part of an alias: the host id without the random suffix
/// Passerelle gives it (`openrouter-26c6d6ad` → `openrouter`).
pub fn host_slug(host_id: &str) -> &str {
    match host_id.rsplit_once('-') {
        Some((head, tail))
            if !head.is_empty()
                && tail.len() == 8
                && tail.chars().all(|c| c.is_ascii_hexdigit()) =>
        {
            head
        }
        _ => host_id,
    }
}

/// The name a catalog model has in `/model`: `passerelle/<provider>/<model id>`,
/// readable and faithful to the provider's own id. Claude Code (2.1.335)
/// sends such an id with thinking, effort and its betas like any other; only
/// the Anthropic server tool `advisor` is left out, which no foreign host
/// could run anyway.
pub fn alias_for(key: &str) -> String {
    let (host_id, upstream) = key.split_once('/').unwrap_or((key, ""));
    format!(
        "{}{}/{}",
        crate::settings::claude::ALIAS_PREFIX,
        host_slug(host_id),
        upstream
    )
}

/// The same with the full host id, for a second host of the same provider.
pub fn alias_with_host_id(key: &str) -> String {
    format!("{}{}", crate::settings::claude::ALIAS_PREFIX, key)
}

/// The hashed alias of Passerelle before 0.2 (`passerelle/claude-1a2b3c4d`),
/// still accepted so sessions and settings that name one keep working.
pub fn legacy_alias_for(key: &str) -> String {
    let digest = Sha256::digest(key.as_bytes());
    let hex = hex::encode(digest);
    format!("passerelle/claude-{}", &hex[..8])
}

/// Does this alias name this catalog key, in any of its forms?
pub fn alias_matches(alias: &str, key: &str) -> bool {
    alias == alias_for(key) || alias == alias_with_host_id(key) || alias == legacy_alias_for(key)
}

pub fn behaves_as(model: &ModelRef) -> &'static str {
    // The window is the part that matters: every 5.x model Claude Code knows
    // declares 1M, so naming one for a 200K model hands it a window twice its
    // size and it only compacts once the provider has refused the prompt.
    // `4-6` is the newest 200K model, and the widest of that generation.
    //
    // Output limit and effort are not copied from the target the same way:
    // `dAd`/`hNa` read them from a served model entry (`runtime.*`), which
    // modelPicker rows do not create, and `maxEffortLevel` stays the lever for
    // the effort range.
    if model.context >= 1_000_000 {
        "claude-opus-5-5"
    } else if model.context >= 200_000 {
        "claude-opus-4-6"
    } else {
        "claude-haiku-4-5"
    }
}

/// Claude Code caps `/effort` per model row. A model that declares its levels
/// gets the highest of them Claude Code knows; otherwise a reasoning model
/// gets `max` and a non-reasoning one `high`, so the picker still offers a
/// usable range without advertising effort it ignores.
fn max_effort(model: &ModelRef) -> &'static str {
    const CLAUDE_LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
    if let Some(top) = CLAUDE_LEVELS
        .iter()
        .rev()
        .find(|level| model.efforts.iter().any(|e| e == *level))
    {
        return top;
    }
    if model.reasoning {
        "max"
    } else {
        "high"
    }
}

fn description(model: &ModelRef, host_label: &str) -> String {
    let mut parts = vec![host_label.to_string(), model.display_context()];
    if model.tools {
        parts.push("tools".into());
    }
    if model.vision {
        parts.push("vision".into());
    }
    if model.reasoning {
        parts.push("reasoning".into());
    }
    if model.free {
        parts.push("free".into());
    }
    parts.join(" · ")
}

/// The `/model` rows of the tier mode: eight lines at most, one `(auto)` and
/// one `(handpicked)` per tier that has a list. They replace the per-model
/// rows unless the person keeps individual ones.
fn tier_rows_inner(
    hosts: &Hosts,
    cache: &CatalogCache,
    tier_rows: &crate::config::TierRowsSettings,
    picker: &PickerProjection,
    ranking: Option<&crate::ranking::Ranking>,
) -> PickerBuild {
    let mut out = PickerBuild::default();
    for (tier, mode) in tier_rows.rows() {
        let alias = crate::config::TierRowsSettings::alias(tier, mode);
        let label = format!(
            "Passerelle: {} tier ({})",
            title_case(tier.as_str()),
            mode.as_str()
        );
        let widest = row_window(hosts, cache, picker, ranking, tier, mode, tier_rows);
        out.rows.push(ModelPickerRow {
            model: alias.clone(),
            label: Some(label.clone()),
            description: Some(match mode {
                crate::config::TierRowMode::Auto => {
                    "Claude first, then the ranked list".to_string()
                }
                crate::config::TierRowMode::Handpicked => "Your own picks, ranked".to_string(),
            }),
            behaves_as: Some(widest.0.to_string()),
        });
        out.model_settings.insert(
            alias.clone(),
            json!({
                "autoCompactWindow": widest.1,
                // The list follows the request's effort, so no cap is honest.
                "maxEffortLevel": "max",
            }),
        );
        out.aliases.insert(
            alias.clone(),
            AliasTarget {
                alias: alias.clone(),
                key: alias.clone(),
                host_id: String::new(),
                upstream_id: String::new(),
                virtual_model: alias,
                label,
                context: widest.1,
            },
        );
    }
    out
}

/// `fable` -> `Fable`, for the row label.
fn title_case(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// The `behavesAs` target and the window to advertise for a row.
///
/// Taken from the models the row may actually serve, in ranking order, not
/// from every model in every catalog: a catalog still lists 4K models, and a
/// row must not announce 4K because of one. The five first candidates decide;
/// when no ranking is available yet, every tool-capable model past
/// `min_context` stands in.
fn row_window(
    hosts: &Hosts,
    cache: &CatalogCache,
    picker: &PickerProjection,
    ranking: Option<&crate::ranking::Ranking>,
    tier: crate::config::Tier,
    mode: crate::config::TierRowMode,
    tier_rows: &crate::config::TierRowsSettings,
) -> (&'static str, u32) {
    let mut contexts: Vec<u32> = Vec::new();
    if let Some(ranking) = ranking {
        let (owned, implied) = (Vec::new(), Vec::new());
        let handpicked = if mode == crate::config::TierRowMode::Handpicked {
            tier_rows.handpicked.get(tier).cloned().unwrap_or_default()
        } else {
            Vec::new()
        };
        let policy = tier_rows.policy.get(tier).copied().unwrap_or_default();
        let ctx = crate::ranking::RowContext {
            hosts,
            catalog: cache,
            owned: &owned,
            implied: &implied,
            allow_partial_plans: tier_rows.allow_partial_plans,
            disabled: tier_rows
                .disabled
                .get(tier)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
        };
        let (_, candidates, _) = crate::ranking::candidates(
            ranking,
            tier,
            &tier_rows.default_effort,
            policy,
            &handpicked,
            &ctx,
        );
        contexts = candidates
            .iter()
            .filter_map(|candidate| candidate.context)
            .take(5)
            .collect();
    }
    if contexts.is_empty() {
        contexts = hosts
            .enabled()
            .filter_map(|host| cache.get(&host.id))
            .flat_map(|catalog| catalog.models.iter())
            .filter(|model| model.tools && model.context >= picker.min_context)
            .map(|model| model.context)
            .collect();
    }
    let smallest = contexts.into_iter().min().unwrap_or(1_000_000);
    match smallest {
        context if context < 200_000 => ("claude-haiku-4-5", context),
        context if context < 1_000_000 => ("claude-opus-4-6", context),
        _ => ("claude-opus-5-5", 1_000_000),
    }
}

/// The whole `/model` projection: the tier rows when they are enabled, plus
/// the individual models the person explicitly kept.
pub fn build_with_tiers(
    hosts: &Hosts,
    cache: &CatalogCache,
    picker: &PickerProjection,
    tier_rows: &crate::config::TierRowsSettings,
    ranking: Option<&crate::ranking::Ranking>,
) -> PickerBuild {
    let mut out = build(hosts, cache, picker);
    if tier_rows.enabled {
        let mut tiers = tier_rows_inner(hosts, cache, tier_rows, picker, ranking);
        // The tier rows come first: they are the way in.
        tiers.rows.append(&mut out.rows);
        tiers.model_settings.extend(out.model_settings);
        tiers.aliases.extend(out.aliases);
        return tiers;
    }
    out
}

pub fn build(hosts: &Hosts, cache: &CatalogCache, picker: &PickerProjection) -> PickerBuild {
    let mut candidates: Vec<(&crate::hosts::Host, &ModelRef)> = Vec::new();
    for host in hosts.enabled() {
        if let Some(catalog) = cache.get(&host.id) {
            let provider_mode = picker.providers.get(&host.id).copied();
            for model in &catalog.models {
                let override_value = picker.overrides.get(&model.key).copied();
                if override_value == Some(false) {
                    continue;
                }
                let in_order = picker.order.iter().any(|k| k == &model.key);
                let include = if override_value == Some(true) {
                    true
                } else if let Some(provider_mode) = provider_mode {
                    match provider_mode {
                        ProviderMode::All => true,
                        ProviderMode::Free => model.free,
                        ProviderMode::Select => in_order,
                    }
                } else if picker.mode == ProjectionMode::Manual {
                    in_order
                } else if model.free {
                    picker.include_free
                } else {
                    picker.include_paid
                };
                if !include {
                    continue;
                }
                if picker.latest_only && !model.latest && override_value != Some(true) {
                    continue;
                }
                if override_value != Some(true) {
                    if picker.require_tools && !model.tools {
                        continue;
                    }
                    if model.context < picker.min_context {
                        continue;
                    }
                }
                candidates.push((host, model));
            }
        }
    }

    candidates.sort_by(|(ha, a), (hb, b)| {
        let oa = picker
            .order
            .iter()
            .position(|k| k == &a.key)
            .unwrap_or(usize::MAX);
        let ob = picker
            .order
            .iter()
            .position(|k| k == &b.key)
            .unwrap_or(usize::MAX);
        oa.cmp(&ob)
            .then_with(|| b.free.cmp(&a.free))
            .then_with(|| b.context.cmp(&a.context))
            .then_with(|| ha.id.cmp(&hb.id))
            .then_with(|| a.label.cmp(&b.label))
    });

    let mut out = PickerBuild::default();
    for (host, model) in candidates.into_iter().take(picker.max_rows) {
        // Two hosts of the same provider serving the same model: the second
        // one is named with its full host id.
        let mut alias = alias_for(&model.key);
        if out.aliases.get(&alias).is_some_and(|t| t.key != model.key) {
            alias = alias_with_host_id(&model.key);
        }
        out.rows.push(ModelPickerRow {
            model: alias.clone(),
            label: Some(model.label.clone()),
            description: Some(description(model, &host.label)),
            behaves_as: Some(behaves_as(model).to_string()),
        });
        out.model_settings.insert(
            alias.clone(),
            json!({
                // Only `autoCompactWindow` and `effortLevel` are read from
                // `modelSettings`; the unknown-model 1M window is handled by
                // the installer's CLAUDE_CODE_DISABLE_UNKNOWN_MODEL_WINDOW_ENFORCEMENT.
                "autoCompactWindow": model.context.max(100_000),
                "maxEffortLevel": max_effort(model),
            }),
        );
        out.aliases.insert(
            alias.clone(),
            AliasTarget {
                alias: alias.clone(),
                key: model.key.clone(),
                host_id: host.id.clone(),
                upstream_id: model.upstream_id.clone(),
                virtual_model: alias.clone(),
                label: model.label.clone(),
                context: model.context,
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{CacheSupport, HostCatalog, Pricing};
    use crate::config::{PickerProjection, ProviderMode};
    use crate::hosts::{Host, HostKind, Hosts};

    fn model(host: &str, id: &str, free: bool, context: u32, tools: bool) -> ModelRef {
        ModelRef {
            key: format!("{host}/{id}"),
            host_id: host.into(),
            upstream_id: id.into(),
            label: id.into(),
            context,
            max_output: 8192,
            tools,
            vision: false,
            pdf: false,
            reasoning: false,
            structured_outputs: false,
            cache: CacheSupport::Explicit,
            free,
            pricing: Pricing::default(),
            capabilities_source: "test".into(),
            last_seen: String::new(),
            family: id.into(),
            latest: true,
            efforts: Vec::new(),
            canonical_id: String::new(),
        }
    }

    #[test]
    fn reasoning_models_allow_max_effort() {
        let mut reasoning = model("h", "reasoner", false, 200_000, true);
        reasoning.reasoning = true;
        assert_eq!(max_effort(&reasoning), "max");
        assert_eq!(
            max_effort(&model("h", "plain", false, 200_000, true)),
            "high"
        );
        let mut levels = model("a", "gemini-4-hydrogen", false, 1_000_000, true);
        levels.efforts = vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()];
        assert_eq!(max_effort(&levels), "xhigh");
    }

    #[test]
    fn alias_is_stable_and_readable() {
        let a = alias_for("or-1/deepseek/deepseek-v3.2:free");
        assert_eq!(a, alias_for("or-1/deepseek/deepseek-v3.2:free"));
        assert_eq!(a, "passerelle/or-1/deepseek/deepseek-v3.2:free");
        assert_eq!(
            alias_for("openrouter-26c6d6ad/openai/gpt-6-astra"),
            "passerelle/openrouter/openai/gpt-6-astra"
        );
        assert_eq!(
            alias_for("opencode-zen-aaad0c82/claude-fable-5-2"),
            "passerelle/opencode-zen/claude-fable-5-2"
        );
        assert!(alias_matches(&legacy_alias_for("or-1/x"), "or-1/x"));
    }

    #[test]
    fn free_auto_selects_tool_models_with_context() {
        let host = Host::new(HostKind::OpenRouter, "OpenRouter");
        let mut hosts = Hosts::default();
        hosts.upsert(host.clone());
        let mut cache = CatalogCache::default();
        cache.put(
            host.id.clone(),
            HostCatalog {
                fetched_at: String::new(),
                models: vec![
                    model(&host.id, "small:free", true, 32_000, true),
                    model(&host.id, "big:free", true, 200_000, true),
                    model(&host.id, "no-tools:free", true, 200_000, false),
                    model(&host.id, "paid", false, 1_000_000, true),
                ],
            },
        );
        // The default is Manual now (the tier rows are the way in), so a
        // free-auto projection has to be asked for.
        let picker = PickerProjection {
            mode: ProjectionMode::FreeAuto,
            include_free: true,
            ..PickerProjection::default()
        };
        let build = build(&hosts, &cache, &picker);
        assert_eq!(build.rows.len(), 1);
        assert_eq!(build.rows[0].label.as_deref(), Some("big:free"));
        assert_eq!(build.aliases.len(), 1);
    }

    #[test]
    fn provider_policies_apply_per_host() {
        let or = Host::new(HostKind::OpenRouter, "OpenRouter");
        let mi = Host::new(HostKind::Mistral, "Mistral");
        let mut hosts = Hosts::default();
        hosts.upsert(or.clone());
        hosts.upsert(mi.clone());
        let mut cache = CatalogCache::default();
        cache.put(
            or.id.clone(),
            HostCatalog {
                fetched_at: String::new(),
                models: vec![
                    model(&or.id, "or-free", true, 200_000, true),
                    model(&or.id, "or-paid", false, 200_000, true),
                ],
            },
        );
        cache.put(
            mi.id.clone(),
            HostCatalog {
                fetched_at: String::new(),
                models: vec![
                    model(&mi.id, "mi-free", true, 200_000, true),
                    model(&mi.id, "mi-paid", false, 200_000, true),
                    model(&mi.id, "mi-no-tools", false, 200_000, false),
                ],
            },
        );
        let mut picker = PickerProjection {
            include_free: true,
            ..PickerProjection::default()
        };
        picker.max_rows = 20;
        picker.providers.insert(or.id.clone(), ProviderMode::Free);
        picker.providers.insert(mi.id.clone(), ProviderMode::All);

        let first = build(&hosts, &cache, &picker);
        let labels: Vec<&str> = first
            .rows
            .iter()
            .filter_map(|row| row.label.as_deref())
            .collect();
        assert!(labels.contains(&"or-free"));
        assert!(!labels.contains(&"or-paid"));
        assert!(labels.contains(&"mi-free"));
        assert!(labels.contains(&"mi-paid"));
        assert!(!labels.contains(&"mi-no-tools"));

        // An explicit exclusion wins over the host policy.
        picker.overrides.insert(format!("{}/mi-paid", mi.id), false);
        let build = build(&hosts, &cache, &picker);
        assert!(!build
            .rows
            .iter()
            .any(|row| row.label.as_deref() == Some("mi-paid")));
    }

    #[test]
    fn provider_select_only_projects_explicit_choices() {
        let mi = Host::new(HostKind::Mistral, "Mistral");
        let mut hosts = Hosts::default();
        hosts.upsert(mi.clone());
        let mut cache = CatalogCache::default();
        cache.put(
            mi.id.clone(),
            HostCatalog {
                fetched_at: String::new(),
                models: vec![
                    model(&mi.id, "mi-a", false, 200_000, true),
                    model(&mi.id, "mi-b", false, 200_000, true),
                ],
            },
        );
        let mut picker = PickerProjection::default();
        picker.providers.insert(mi.id.clone(), ProviderMode::Select);
        picker.overrides.insert(format!("{}/mi-b", mi.id), true);

        let build = build(&hosts, &cache, &picker);
        let labels: Vec<&str> = build
            .rows
            .iter()
            .filter_map(|row| row.label.as_deref())
            .collect();
        assert_eq!(labels, vec!["mi-b"]);
    }
}
