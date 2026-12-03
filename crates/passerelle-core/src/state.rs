use crate::catalog::CatalogCache;
use crate::config::Settings;
use crate::hosts::Hosts;
use crate::paths::Paths;
use crate::projection::{AliasTarget, PickerBuild};
use crate::ranking::Ranking;
use crate::tiers::{ClaudeQuota, Pause, TierState};
use crate::vault::Vault;
use anyhow::Result;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Serialize, Default)]
pub struct ProxyStatus {
    pub running: bool,
    pub listen: String,
    pub base_url: String,
    pub upstream: String,
    pub started_at: Option<String>,
}

pub struct AppState {
    pub paths: Paths,
    pub config: Settings,
    pub proxy: ProxyStatus,
    pub started_at: String,
    pub version: String,
    pub hosts: Hosts,
    pub vault: Vault,
    pub catalog: CatalogCache,
    pub aliases: BTreeMap<String, AliasTarget>,
    /// Session id -> main model selected in `/model`.
    pub main_models: BTreeMap<String, String>,
    pub last_main_model: Option<String>,
    /// The model ranking, with the catalog match recomputed from it.
    pub ranking: Ranking,
    /// Quota, pauses and pins of the tier router.
    pub tiers: TierState,
    /// The last look for a newer release.
    pub update: crate::update::UpdateState,
    /// The last report to Claude Bascule.
    pub bascule: crate::bascule::BasculeState,
}

pub type SharedState = Arc<RwLock<AppState>>;

impl AppState {
    pub fn load(paths: Paths, config: Settings) -> Result<Self> {
        let mut hosts = Hosts::load(&paths.hosts_file())?;
        hosts.suspended = config.routing.native_only;
        let vault = Vault::load(&paths.vault_file())?;
        let catalog = CatalogCache::load(&paths.models_cache())?;
        let mut state = AppState {
            paths,
            config,
            proxy: ProxyStatus::default(),
            started_at: crate::store::now_rfc3339(),
            version: crate::VERSION.to_string(),
            hosts,
            vault,
            catalog,
            aliases: BTreeMap::new(),
            main_models: BTreeMap::new(),
            last_main_model: None,
            ranking: Ranking::default(),
            tiers: TierState::default(),
            update: crate::update::UpdateState {
                current: crate::VERSION.to_string(),
                ..Default::default()
            },
            bascule: Default::default(),
        };
        state.refresh_ranking_match();
        state.rebuild_aliases();
        state.load_tier_state();
        Ok(state)
    }

    /// Used by tests that do not need real host/catalog files.
    pub fn new(paths: Paths, config: Settings) -> Self {
        AppState {
            paths,
            config,
            proxy: ProxyStatus::default(),
            started_at: crate::store::now_rfc3339(),
            version: crate::VERSION.to_string(),
            hosts: Hosts::default(),
            vault: Vault::default(),
            catalog: CatalogCache::default(),
            aliases: BTreeMap::new(),
            main_models: BTreeMap::new(),
            last_main_model: None,
            ranking: Ranking::default(),
            tiers: TierState::default(),
            update: crate::update::UpdateState {
                current: crate::VERSION.to_string(),
                ..Default::default()
            },
            bascule: Default::default(),
        }
    }

    /// Restore the quota picture and the pauses: both describe the outside
    /// world, so a restart must not forget them. A pause that expired while
    /// the daemon was down is simply dropped.
    pub fn load_tier_state(&mut self) {
        let now = crate::ranking::now_ms();
        if let Ok(Some(quota)) = crate::store::read_json::<ClaudeQuota>(&self.paths.quota_file()) {
            self.tiers.quota = quota;
        }
        if let Ok(Some(pauses)) = crate::store::read_json::<Vec<Pause>>(&self.paths.pauses_file()) {
            for pause in pauses.into_iter().filter(|p| p.active(now)) {
                self.tiers.pause(pause);
            }
        }
    }

    /// Write the pauses out, so a restart keeps them.
    pub fn save_pauses(&self) {
        let _ = crate::store::write_json(&self.paths.pauses_file(), &self.tiers.pauses());
    }

    /// Write the session pins out. The mod reads this file: it must know
    /// whether a tier row is being served by Claude or by another host.
    pub fn save_pins(&self) {
        let _ = crate::store::write_json(&self.paths.pins_file(), &self.tiers.pins());
    }

    /// How many ranking rows land on a catalog model of an enabled host.
    /// Recomputed whenever the catalog or the hosts change.
    pub fn refresh_ranking_match(&mut self) {
        self.ranking.matched = self.ranking.matched_count(&self.hosts, &self.catalog);
    }

    /// Remember the model Claude Code selected for this session. Internal
    /// requests use the profile attached to this main model.
    pub fn note_main_model(&mut self, session: Option<&str>, model: &str) {
        self.last_main_model = Some(model.to_string());
        if let Some(session) = session.filter(|s| !s.is_empty()) {
            self.main_models
                .insert(session.to_string(), model.to_string());
        }
    }

    pub fn main_model_for(&self, session: Option<&str>) -> Option<String> {
        match session {
            Some(session) => self.main_models.get(session).cloned(),
            None => self.last_main_model.clone(),
        }
    }

    /// A main model served by Passerelle for a non-Anthropic upstream. Those
    /// follow themselves for internal tier requests by default; Anthropic
    /// models keep the native fallback.
    pub fn main_is_foreign_non_anthropic(&self, model: &str) -> bool {
        self.resolve_alias(model)
            .map(|target| !crate::projection::is_anthropic_model(&target.upstream_id))
            .unwrap_or(false)
    }

    /// Resolve a stable alias. Aliases can leave the `/model` projection when
    /// the catalog changes, a provider policy changes, or `latest_only`
    /// recomputes families. A session may still be pinned to one of them, so
    /// keep routing it while the model remains in the catalog instead of
    /// answering "model may not exist".
    pub fn resolve_alias(&self, alias: &str) -> Option<AliasTarget> {
        if let Some(target) = self.aliases.get(alias) {
            return Some(target.clone());
        }
        for host in self.hosts.enabled() {
            let Some(catalog) = self.catalog.get(&host.id) else {
                continue;
            };
            if let Some(model) = catalog
                .models
                .iter()
                .find(|model| crate::projection::alias_matches(alias, &model.key))
            {
                return Some(AliasTarget {
                    alias: alias.to_string(),
                    key: model.key.clone(),
                    host_id: host.id.clone(),
                    upstream_id: model.upstream_id.clone(),
                    virtual_model: alias.to_string(),
                    label: model.label.clone(),
                    context: model.context,
                });
            }
        }
        None
    }

    /// Main models that need a profile decision. Native main models are not
    /// prompted: their internal models already stay native.
    pub fn pending_profiles(&self) -> Vec<String> {
        if !self.config.profile_prompt {
            return Vec::new();
        }
        let mut out = BTreeSet::new();
        for model in self.main_models.values().chain(self.last_main_model.iter()) {
            if model.starts_with(crate::settings::claude::ALIAS_PREFIX)
                && self.resolve_alias(model).is_some()
                && !self.config.profiles.contains_key(model)
            {
                out.insert(model.clone());
            }
        }
        out.into_iter().collect()
    }

    pub fn rebuild_aliases(&mut self) {
        let build = crate::projection::build_with_tiers(
            &self.hosts,
            &self.catalog,
            &self.config.picker,
            &self.config.tier_rows,
            Some(&self.ranking),
        );
        self.aliases = build.aliases;
        self.migrate_legacy_profiles();
        self.save_names();
    }

    /// The current name of a model id from before 0.2 (`passerelle/claude-<hex>`
    /// or `passerelle/claude-tier-…`), or None when it is not one.
    pub fn renamed_alias(&self, old: &str) -> Option<String> {
        if !old.starts_with("passerelle/claude-") {
            return None;
        }
        if let Some((tier, mode)) = crate::config::TierRowsSettings::parse_alias(old) {
            return Some(crate::config::TierRowsSettings::alias(tier, mode));
        }
        for host in &self.hosts.hosts {
            let Some(catalog) = self.catalog.get(&host.id) else {
                continue;
            };
            if let Some(model) = catalog
                .models
                .iter()
                .find(|m| crate::projection::legacy_alias_for(&m.key) == old)
            {
                return Some(
                    self.aliases
                        .values()
                        .find(|t| t.key == model.key)
                        .map(|t| t.alias.clone())
                        .unwrap_or_else(|| crate::projection::alias_for(&model.key)),
                );
            }
        }
        None
    }

    /// Profiles are keyed by the main model's id: move the ones still named
    /// the old way, once, and save.
    fn migrate_legacy_profiles(&mut self) {
        let old: Vec<String> = self
            .config
            .profiles
            .keys()
            .filter(|k| k.starts_with("passerelle/claude-"))
            .cloned()
            .collect();
        let mut moved = false;
        for key in old {
            if let Some(new) = self.renamed_alias(&key) {
                if let Some(profile) = self.config.profiles.remove(&key) {
                    self.config.profiles.entry(new).or_insert(profile);
                    moved = true;
                }
            }
        }
        if moved {
            let _ = self.config.save(&self.paths.config_file());
        }
    }

    /// `names.json`, for the Claude Code mod: host labels, the official Claude
    /// model of each tier, and which catalog key each `/model` id serves, so
    /// it can say in words which model really answers.
    pub fn save_names(&self) {
        let hosts: BTreeMap<String, String> = self
            .hosts
            .hosts
            .iter()
            .map(|h| (h.id.clone(), h.label.clone()))
            .collect();
        let aliases: BTreeMap<String, String> = self
            .aliases
            .iter()
            .map(|(alias, t)| (alias.clone(), t.key.clone()))
            .collect();
        let names = serde_json::json!({
            "hosts": hosts,
            "native": self.ranking.snapshot.claude,
            "aliases": aliases,
        });
        let _ = crate::store::write_json(&self.paths.state.join("names.json"), &names);
    }

    pub fn build_picker(&self) -> PickerBuild {
        crate::projection::build_with_tiers(
            &self.hosts,
            &self.catalog,
            &self.config.picker,
            &self.config.tier_rows,
            Some(&self.ranking),
        )
    }

    pub fn snapshot(&self) -> serde_json::Value {
        let host_rows: Vec<serde_json::Value> = self
            .hosts
            .hosts
            .iter()
            .map(|h| {
                let models = self.catalog.get(&h.id).map(|c| c.models.len()).unwrap_or(0);
                serde_json::json!({
                    "id": h.id,
                    "kind": h.kind,
                    "label": h.label,
                    "enabled": h.enabled,
                    "auth": h.auth,
                    "base_url": h.base_url,
                    "models": models,
                    "last_sync": h.last_sync,
                })
            })
            .collect();

        serde_json::json!({
            "version": self.version,
            "update": self.update,
            "native_only": self.config.routing.native_only,
            "bascule": crate::bascule::status(self),
            "started_at": self.started_at,
            "proxy": self.proxy,
            "config": self.config,
            "hosts": host_rows,
            "catalog_models": self.catalog.model_count(),
            "aliases": self.aliases.len(),
            "main_models": self.main_models,
            "last_main_model": self.last_main_model,
            "pending_profiles": self.pending_profiles(),
            "profiles": self.config.profiles.keys().cloned().collect::<Vec<_>>(),
            "profile_prompt": self.config.profile_prompt,
            "claude_mod": crate::claude_mod::status(&self.paths, &self.config).ok(),
            "paths": {
                "config": self.paths.config.display().to_string(),
                "state": self.paths.state.display().to_string(),
                "claude_config": self.paths.claude_config.display().to_string(),
                "claude_settings": self.paths.claude_settings_file().display().to_string(),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_profiles_only_cover_foreign_main_models() {
        let paths = crate::paths::Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-state-test-{}", uuid::Uuid::new_v4())),
        );
        let mut st = AppState::new(paths, Settings::default());
        st.aliases.insert(
            "passerelle/claude-x".into(),
            crate::projection::AliasTarget {
                alias: "passerelle/claude-x".into(),
                key: "h/m".into(),
                host_id: "h".into(),
                upstream_id: "m".into(),
                virtual_model: "passerelle/claude-x".into(),
                label: "X".into(),
                context: 200_000,
            },
        );
        st.note_main_model(Some("s1"), "passerelle/claude-x");
        assert_eq!(st.pending_profiles(), vec!["passerelle/claude-x"]);
        st.note_main_model(Some("s1"), "claude-sonnet-5-5");
        assert!(st.pending_profiles().is_empty());
        assert_eq!(
            st.main_model_for(Some("s1")).as_deref(),
            Some("claude-sonnet-5-5")
        );
    }

    #[test]
    fn deprojected_alias_still_routes_while_catalog_has_the_model() {
        let paths = crate::paths::Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-state-test-{}", uuid::Uuid::new_v4())),
        );
        let mut st = AppState::new(paths, Settings::default());
        let host = crate::hosts::Host::new(crate::hosts::HostKind::OpenRouter, "Router");
        let upstream = "acme/model:free";
        let key = format!("{}/{upstream}", host.id);
        let alias = crate::projection::alias_for(&key);
        let mut catalog = crate::catalog::HostCatalog::default();
        catalog.models.push(crate::catalog::ModelRef {
            key: key.clone(),
            host_id: host.id.clone(),
            upstream_id: upstream.into(),
            label: "Model".into(),
            context: 200_000,
            max_output: 8_000,
            tools: true,
            vision: false,
            pdf: false,
            reasoning: false,
            structured_outputs: false,
            cache: crate::catalog::CacheSupport::Explicit,
            free: true,
            pricing: crate::catalog::Pricing::default(),
            capabilities_source: "test".into(),
            last_seen: String::new(),
            family: String::new(),
            latest: true,
            efforts: Vec::new(),
            canonical_id: String::new(),
        });
        st.hosts.hosts.push(host.clone());
        st.catalog.put(host.id.clone(), catalog);
        // The projection never ran (or dropped this row); the session still
        // holds the stable alias from an earlier `/model` application.
        assert!(st.aliases.is_empty());
        let target = st.resolve_alias(&alias).expect("catalog fallback");
        assert_eq!(target.host_id, host.id);
        assert_eq!(target.upstream_id, upstream);
        assert_eq!(target.key, key);
        assert!(st.main_is_foreign_non_anthropic(&alias));
        // The id from before 0.2 still routes, and is renamed to the new one.
        let legacy = crate::projection::legacy_alias_for(&key);
        assert_eq!(st.resolve_alias(&legacy).map(|t| t.key), Some(key.clone()));
        assert_eq!(
            st.renamed_alias(&legacy),
            Some(crate::projection::alias_for(&key))
        );
        assert_eq!(
            st.renamed_alias("passerelle/claude-tier-opus-auto")
                .as_deref(),
            Some("passerelle/tier/opus-auto")
        );
        assert_eq!(st.renamed_alias(&alias), None);
    }

    #[test]
    fn unknown_alias_is_not_resolved() {
        let paths = crate::paths::Paths::for_root(
            std::env::temp_dir().join(format!("passerelle-state-test-{}", uuid::Uuid::new_v4())),
        );
        let st = AppState::new(paths, Settings::default());
        assert!(st.resolve_alias("passerelle/claude-00000000").is_none());
    }
}
