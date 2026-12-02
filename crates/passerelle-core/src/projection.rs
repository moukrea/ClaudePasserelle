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

/// Stable, safe alias. Claude Code keeps gateway IDs that contain `claude`
/// and rejects IDs that contain a foreign model token; hex avoids both.
/// True when an upstream model id denotes an Anthropic/Claude model, even when
/// it is served through a foreign host (OpenRouter, an aggregator, ...).
/// Used to keep the native default for Anthropic main models while foreign
/// main models follow themselves for internal tier requests.
pub fn is_anthropic_model(upstream_id: &str) -> bool {
    let lower = upstream_id.to_ascii_lowercase();
    lower.starts_with("anthropic/") || lower.starts_with("claude") || lower.contains("/claude")
}

pub fn alias_for(key: &str) -> String {
    let digest = Sha256::digest(key.as_bytes());
    let hex = hex::encode(digest);
    format!("passerelle/claude-{}", &hex[..8])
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
        let alias = alias_for(&model.key);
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
        assert_eq!(max_effort(&model("h", "plain", false, 200_000, true)), "high");
        let mut levels = model("a", "gemini-4-hydrogen", false, 1_000_000, true);
        levels.efforts = vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()];
        assert_eq!(max_effort(&levels), "xhigh");
    }

    #[test]
    fn alias_is_stable_and_claude_like() {
        let a = alias_for("or-1/deepseek/deepseek-v3.2:free");
        assert_eq!(a, alias_for("or-1/deepseek/deepseek-v3.2:free"));
        assert!(a.starts_with("passerelle/claude-"));
        assert!(!a.contains("deepseek"));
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
        let build = build(&hosts, &cache, &PickerProjection::default());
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
        let mut picker = PickerProjection::default();
        picker.max_rows = 20;
        picker
            .providers
            .insert(or.id.clone(), ProviderMode::Free);
        picker
            .providers
            .insert(mi.id.clone(), ProviderMode::All);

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
        picker
            .overrides
            .insert(format!("{}/mi-paid", mi.id), false);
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
        picker
            .providers
            .insert(mi.id.clone(), ProviderMode::Select);
        picker
            .overrides
            .insert(format!("{}/mi-b", mi.id), true);

        let build = build(&hosts, &cache, &picker);
        let labels: Vec<&str> = build
            .rows
            .iter()
            .filter_map(|row| row.label.as_deref())
            .collect();
        assert_eq!(labels, vec!["mi-b"]);
    }
}
