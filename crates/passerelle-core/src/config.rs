//! `~/.config/passerelle/config.toml`.
//!
//! Every value has a default; a missing file or key means the default. The
//! GUI and the CLI write this file through the daemon, never directly.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub app: AppSettings,
    pub proxy: ProxySettings,
    pub picker: PickerProjection,
    /// Default internal-model profile, keys `haiku`, `sonnet`, `opus`, `fable`, `mythos`.
    /// Used for a main model that has no specific profile when `profile_prompt` is off.
    pub tiers: BTreeMap<String, TierRule>,
    /// Per-main-model internal profiles. Keys are the model Claude Code selected
    /// in `/model` (alias or native ID). Each value maps a tier to its rule.
    pub profiles: BTreeMap<String, BTreeMap<String, TierRule>>,
    /// Ask the GUI to configure a profile when a new main model appears.
    pub profile_prompt: bool,
    /// The tier rows of `/model` (see `TierRowsSettings`).
    pub tier_rows: TierRowsSettings,
    /// Plans the person declared; OAuth hosts imply theirs.
    pub plans: Vec<OwnedPlan>,
    pub safety: SafetySettings,
    pub routing: RoutingSettings,
    /// Tell Claude Bascule when Claude Code's own quota is reached.
    pub bascule: BasculeSettings,
    pub usage: UsageSettings,
    /// The passerelle mod for Claude Code (crate::claude_mod).
    pub claude_mod: ClaudeModSettings,
}

/// `[claude_mod]`: whether the GUI offers to install the mod.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ClaudeModSettings {
    /// Offer the mod in the GUI while it is not installed; false after
    /// "Ne plus demander".
    pub prompt: bool,
}

impl Default for ClaudeModSettings {
    fn default() -> Self {
        ClaudeModSettings { prompt: true }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            app: AppSettings::default(),
            proxy: ProxySettings::default(),
            picker: PickerProjection::default(),
            tiers: BTreeMap::new(),
            profiles: BTreeMap::new(),
            profile_prompt: true,
            tier_rows: TierRowsSettings::default(),
            plans: Vec::new(),
            safety: SafetySettings::default(),
            routing: RoutingSettings::default(),
            bascule: BasculeSettings::default(),
            usage: UsageSettings::default(),
            claude_mod: ClaudeModSettings::default(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let mut settings: Settings =
                    toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
                settings.normalize();
                // A config written before tier rows existed moves its picker
                // over once, and the rewrite records `[tier_rows]` so it never
                // happens again: a person who later picks `free_auto` keeps it.
                let predates_rows = toml::from_str::<toml::Table>(&text)
                    .map(|table| !table.contains_key("tier_rows"))
                    .unwrap_or(false);
                if predates_rows {
                    settings.adopt_tier_rows();
                    settings.save(path)?;
                }
                Ok(settings)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut settings = Settings::default();
                settings.normalize();
                settings.adopt_tier_rows();
                Ok(settings)
            }
            Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = toml::to_string_pretty(self).context("serialize config")?;
        crate::store::atomic_write(path, text.as_bytes(), 0o600)
    }

    /// The tier rows replace the per-model projection, so a config from before
    /// them that is still on `free_auto` (every row of the old picker) moves to
    /// `manual`, once, at load. Explicit overrides survive: a model the person
    /// forced in stays in `/model`.
    pub fn adopt_tier_rows(&mut self) {
        if !self.tier_rows.enabled {
            return;
        }
        if self.picker.mode == ProjectionMode::FreeAuto {
            self.picker.mode = ProjectionMode::Manual;
            self.picker.include_free = false;
            self.picker.include_paid = false;
            self.picker.providers.clear();
        }
    }

    pub fn normalize(&mut self) {
        if self.proxy.listen.trim().is_empty() {
            self.proxy.listen = ProxySettings::default().listen;
        }
        if self.proxy.native_upstream.trim().is_empty() {
            self.proxy.native_upstream = ProxySettings::default().native_upstream;
        }
        if self.picker.max_rows == 0 {
            self.picker.max_rows = PickerProjection::default().max_rows;
        }
        if self.picker.min_context < 100_000 {
            self.picker.min_context = 100_000;
        }
        for tier in Tier::ALL {
            self.tiers.entry(tier.as_str().to_string()).or_default();
        }
        for profile in self.profiles.values_mut() {
            for tier in Tier::ALL {
                profile.entry(tier.as_str().to_string()).or_default();
            }
        }
    }

    pub fn base_url(&self) -> String {
        format!("http://{}", self.proxy.listen)
    }

    pub fn tier(&self, tier: Tier) -> TierRule {
        self.tiers.get(tier.as_str()).cloned().unwrap_or_default()
    }

    pub fn tier_mut(&mut self, tier: Tier) -> &mut TierRule {
        self.tiers.entry(tier.as_str().to_string()).or_default()
    }

    /// The specific profile for a main model, if the user configured one.
    pub fn profile(&self, main_model: &str) -> Option<&BTreeMap<String, TierRule>> {
        self.profiles.get(main_model)
    }

    /// The effective rule for a tier under a main model.
    ///
    /// A specific profile always wins, even when it says "native". Without a
    /// specific profile the caller can ask for the foreign-main default: all
    /// internal tiers follow the model selected in `/model`. Otherwise the
    /// global default applies when prompting is off, or the request stays
    /// native and the GUI asks for a profile.
    pub fn tier_for(&self, main_model: Option<&str>, tier: Tier) -> Option<TierRule> {
        self.tier_for_with_default(main_model, tier, false)
    }

    /// Like [`Settings::tier_for`], but when `follow_main_default` is set and
    /// the main model has no profile yet, return a `FollowMain` rule instead
    /// of falling back to native. This is the default for non-Anthropic main
    /// models served through Passerelle.
    pub fn tier_for_with_default(
        &self,
        main_model: Option<&str>,
        tier: Tier,
        follow_main_default: bool,
    ) -> Option<TierRule> {
        if let Some(main) = main_model {
            if let Some(profile) = self.profiles.get(main) {
                return Some(profile.get(tier.as_str()).cloned().unwrap_or_else(|| {
                    if follow_main_default {
                        TierRule::follow_main()
                    } else {
                        TierRule::default()
                    }
                }));
            }
            if follow_main_default {
                return Some(TierRule::follow_main());
            }
        }
        if !self.profile_prompt {
            return Some(self.tiers.get(tier.as_str()).cloned().unwrap_or_default());
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Empty means the system language, falling back to English.
    pub language: String,
    /// `system`, `light` or `dark`.
    pub theme: String,
    pub check_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            language: String::new(),
            theme: "system".into(),
            check_updates: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProxySettings {
    pub listen: String,
    pub native_upstream: String,
    /// Keep Claude Code's first-party behavior for native traffic.
    pub first_party_flag: bool,
    /// Ask Claude Code for request-class hint headers.
    pub hint_headers: bool,
    /// Read native SSE usage without changing the bytes.
    pub usage_tap_native: bool,
    /// Strip anthropic-beta on foreign routes when a provider rejects it.
    pub strip_betas_foreign: bool,
}

impl Default for ProxySettings {
    fn default() -> Self {
        ProxySettings {
            listen: "127.0.0.1:8790".into(),
            native_upstream: "https://api.anthropic.com".into(),
            first_party_flag: true,
            hint_headers: true,
            usage_tap_native: true,
            strip_betas_foreign: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Haiku,
    Sonnet,
    Opus,
    Fable,
    Mythos,
}

impl Tier {
    pub const ALL: [Tier; 5] = [
        Tier::Haiku,
        Tier::Sonnet,
        Tier::Opus,
        Tier::Fable,
        Tier::Mythos,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Haiku => "haiku",
            Tier::Sonnet => "sonnet",
            Tier::Opus => "opus",
            Tier::Fable => "fable",
            Tier::Mythos => "mythos",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tier::Haiku => "Haiku",
            Tier::Sonnet => "Sonnet",
            Tier::Opus => "Opus",
            Tier::Fable => "Fable",
            Tier::Mythos => "Mythos",
        }
    }

    pub fn parse(value: &str) -> Option<Tier> {
        match value.trim().to_ascii_lowercase().as_str() {
            "haiku" => Some(Tier::Haiku),
            "sonnet" => Some(Tier::Sonnet),
            "opus" => Some(Tier::Opus),
            "fable" => Some(Tier::Fable),
            "mythos" => Some(Tier::Mythos),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TierMode {
    #[default]
    Native,
    Model,
    FollowMain,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum RequestClass {
    Main,
    Subagent,
    Workflow,
    Compaction,
    Auxiliary,
}

impl RequestClass {
    pub const ALL: [RequestClass; 5] = [
        RequestClass::Main,
        RequestClass::Subagent,
        RequestClass::Workflow,
        RequestClass::Compaction,
        RequestClass::Auxiliary,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RequestClass::Main => "main",
            RequestClass::Subagent => "subagent",
            RequestClass::Workflow => "workflow",
            RequestClass::Compaction => "compaction",
            RequestClass::Auxiliary => "auxiliary",
        }
    }

    pub fn parse(value: &str) -> Option<RequestClass> {
        match value.trim().to_ascii_lowercase().as_str() {
            "main" => Some(RequestClass::Main),
            "subagent" => Some(RequestClass::Subagent),
            "workflow" => Some(RequestClass::Workflow),
            "compaction" => Some(RequestClass::Compaction),
            "auxiliary" => Some(RequestClass::Auxiliary),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TierRule {
    pub enabled: bool,
    pub mode: TierMode,
    /// `ModelRef.key`, e.g. `or-1/deepseek/deepseek-v3.2:free`.
    pub target: Option<String>,
    pub classes: BTreeSet<RequestClass>,
    /// Apply the mapping when the user explicitly selected that native tier.
    pub apply_to_explicit: bool,
    /// Preflight token count and trigger a Claude-recognized too-long error.
    pub context_guard: bool,
    pub max_input_tokens: Option<u32>,
    pub fallback: Vec<String>,
}

impl Default for TierRule {
    fn default() -> Self {
        TierRule {
            enabled: false,
            mode: TierMode::Native,
            target: None,
            classes: RequestClass::ALL.into_iter().collect(),
            apply_to_explicit: false,
            context_guard: true,
            max_input_tokens: None,
            fallback: Vec::new(),
        }
    }
}

impl TierRule {
    /// The default for a foreign main model: internal tier requests follow the
    /// same model the user selected in `/model`. Callers can still override
    /// any tier with an explicit rule.
    pub fn follow_main() -> Self {
        TierRule {
            enabled: true,
            mode: TierMode::FollowMain,
            ..Default::default()
        }
    }
}

/// How an `(auto)` tier row orders its candidates.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TierPolicy {
    /// The score at the request's effort. `free_first` was a policy of its
    /// own before 0.2; it reads as this one now (priorities replace it).
    #[default]
    #[serde(alias = "free_first")]
    BestScore,
    /// Score per dollar; free and plan-covered models count as priceless.
    Value,
}

/// Which way a tier's list runs.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortDir {
    /// The best first.
    #[default]
    Desc,
    Asc,
}

/// How a model is paid for, for a tier's priorities.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AccessGroup {
    /// Included in a subscription the person has.
    Plan,
    /// Paid per token.
    Api,
    /// Free, with or without a quota.
    Free,
}

/// A tier's order: the measure, its direction, and the kinds of access that
/// come first, in that order; the others follow, mixed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TierOrder {
    pub policy: TierPolicy,
    pub dir: SortDir,
    pub priority: Vec<AccessGroup>,
    /// Leave out every model billed per token (API credits).
    pub skip_paid: bool,
}

impl From<TierPolicy> for TierOrder {
    fn from(policy: TierPolicy) -> Self {
        TierOrder {
            policy,
            ..Default::default()
        }
    }
}

/// One value per reachable tier: Fable, Opus, Sonnet, Haiku. The other
/// families have no band of their own in the ranking.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TierSet<T> {
    pub fable: T,
    pub opus: T,
    pub sonnet: T,
    pub haiku: T,
}

impl<T: Clone> TierSet<T> {
    pub fn all(value: T) -> Self {
        TierSet {
            fable: value.clone(),
            opus: value.clone(),
            sonnet: value.clone(),
            haiku: value,
        }
    }

    pub fn get(&self, tier: Tier) -> Option<&T> {
        match tier {
            Tier::Fable => Some(&self.fable),
            Tier::Opus => Some(&self.opus),
            Tier::Sonnet => Some(&self.sonnet),
            Tier::Haiku => Some(&self.haiku),
            Tier::Mythos => None,
        }
    }

    pub fn get_mut(&mut self, tier: Tier) -> Option<&mut T> {
        match tier {
            Tier::Fable => Some(&mut self.fable),
            Tier::Opus => Some(&mut self.opus),
            Tier::Sonnet => Some(&mut self.sonnet),
            Tier::Haiku => Some(&mut self.haiku),
            Tier::Mythos => None,
        }
    }
}

impl Default for TierSet<bool> {
    fn default() -> Self {
        TierSet::all(true)
    }
}

impl Default for TierSet<Vec<String>> {
    fn default() -> Self {
        TierSet::all(Vec::new())
    }
}

impl Default for TierSet<TierPolicy> {
    fn default() -> Self {
        TierSet::all(TierPolicy::BestScore)
    }
}

impl Default for TierSet<SortDir> {
    fn default() -> Self {
        TierSet::all(SortDir::Desc)
    }
}

impl Default for TierSet<Vec<AccessGroup>> {
    fn default() -> Self {
        TierSet::all(Vec::new())
    }
}

/// Which fallbacks wait for the person's OK, asked by the Claude Code mod
/// (without the mod nothing waits). Each is how the model that would answer
/// compares with the tier asked for.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ConfirmSettings {
    /// A third-party model at the tier's level or above.
    pub equivalent: bool,
    /// A model of a lower tier.
    pub below: bool,
    /// A model under every tier.
    pub out: bool,
}

/// How the model that answers compares with the tier asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    Equivalent,
    Below,
    Out,
}

impl Fit {
    /// `level` is the tier the model's score falls in, `None` under them all.
    pub fn of(row: Tier, level: Option<Tier>) -> Fit {
        match level {
            None => Fit::Out,
            Some(level) if level >= row => Fit::Equivalent,
            Some(_) => Fit::Below,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Fit::Equivalent => "equivalent",
            Fit::Below => "below",
            Fit::Out => "out",
        }
    }
}

impl ConfirmSettings {
    pub fn asks(&self, fit: Fit) -> bool {
        match fit {
            Fit::Equivalent => self.equivalent,
            Fit::Below => self.below,
            Fit::Out => self.out,
        }
    }
}

/// The tier rows of `/model`: eight lines at most, replacing the per-model
/// projection unless the person keeps individual rows.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TierRowsSettings {
    pub enabled: bool,
    /// Serve the native tier model while the Claude Code quota lasts.
    pub claude_first: bool,
    /// Which `(auto)` rows exist.
    pub auto: TierSet<bool>,
    /// How each `(auto)` row orders its candidates.
    pub policy: TierSet<TierPolicy>,
    /// Best first (`desc`) or the other way round.
    pub dir: TierSet<SortDir>,
    /// Kinds of access served first, in that order.
    pub priority: TierSet<Vec<AccessGroup>>,
    /// Catalog keys (`host_id/upstream_id`) per tier; empty = no row.
    pub handpicked: TierSet<Vec<String>>,
    /// Catalog keys the person switched off in a tier's `(auto)` list.
    pub disabled: TierSet<Vec<String>>,
    /// Let `cli_ok = partial` plans into the auto lists.
    pub allow_partial_plans: bool,
    /// Tiers may use models billed per token (API credits); off, they keep to
    /// Claude, plans and free models.
    pub paid_api: bool,
    /// Fallbacks that wait for the person's OK (through the mod).
    pub confirm: ConfirmSettings,
    /// The effort assumed when a request names none.
    pub default_effort: String,
}

impl Default for TierRowsSettings {
    fn default() -> Self {
        TierRowsSettings {
            enabled: true,
            claude_first: true,
            auto: TierSet::default(),
            policy: TierSet::default(),
            dir: TierSet::default(),
            priority: TierSet::default(),
            handpicked: TierSet::default(),
            disabled: TierSet::default(),
            allow_partial_plans: false,
            paid_api: true,
            confirm: ConfirmSettings::default(),
            default_effort: "high".into(),
        }
    }
}

impl TierRowsSettings {
    /// How a tier's `(auto)` row orders its candidates.
    pub fn order(&self, tier: Tier) -> TierOrder {
        TierOrder {
            policy: self.policy.get(tier).copied().unwrap_or_default(),
            dir: self.dir.get(tier).copied().unwrap_or_default(),
            priority: self.priority.get(tier).cloned().unwrap_or_default(),
            skip_paid: !self.paid_api,
        }
    }

    /// The alias a row is known by in `/model`.
    pub fn alias(tier: Tier, mode: TierRowMode) -> String {
        format!("passerelle/tier/{}-{}", tier.as_str(), mode.as_str())
    }

    /// The row an alias designates, when the tier rows are enabled.
    pub fn row_for(&self, alias: &str) -> Option<(Tier, TierRowMode)> {
        Self::parse_alias(alias)
    }

    /// The row an alias names, in the current form or the one before 0.2
    /// (`passerelle/claude-tier-opus-auto`).
    pub fn parse_alias(alias: &str) -> Option<(Tier, TierRowMode)> {
        let rest = alias
            .strip_prefix("passerelle/tier/")
            .or_else(|| alias.strip_prefix("passerelle/claude-tier-"))?;
        for tier in [Tier::Fable, Tier::Opus, Tier::Sonnet, Tier::Haiku] {
            for mode in [TierRowMode::Auto, TierRowMode::Handpicked] {
                if rest == format!("{}-{}", tier.as_str(), mode.as_str()) {
                    return Some((tier, mode));
                }
            }
        }
        None
    }

    /// Which rows `/model` should show.
    pub fn rows(&self) -> Vec<(Tier, TierRowMode)> {
        let mut out = Vec::new();
        if !self.enabled {
            return out;
        }
        for tier in [Tier::Fable, Tier::Opus, Tier::Sonnet, Tier::Haiku] {
            if self.auto.get(tier).copied().unwrap_or(false) {
                out.push((tier, TierRowMode::Auto));
            }
            if self
                .handpicked
                .get(tier)
                .is_some_and(|keys| !keys.is_empty())
            {
                out.push((tier, TierRowMode::Handpicked));
            }
        }
        out
    }
}

/// The two kinds of row a tier offers.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum TierRowMode {
    Auto,
    Handpicked,
}

impl TierRowMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TierRowMode::Auto => "auto",
            TierRowMode::Handpicked => "handpicked",
        }
    }
}

/// A plan the person owns, as the ranking names it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OwnedPlan {
    pub provider_key: String,
    pub plan: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionMode {
    #[default]
    FreeAuto,
    Manual,
}

/// Per-host policy for the `/model` projection. Absent means "use the legacy
/// global ProjectionMode/include_free/include_paid settings".
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderMode {
    /// Every compatible model from this host, free or paid.
    All,
    /// Free models only.
    Free,
    /// Only models explicitly selected in the catalogue.
    Select,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PickerProjection {
    pub mode: ProjectionMode,
    pub include_free: bool,
    pub require_tools: bool,
    pub min_context: u32,
    pub max_rows: usize,
    pub include_paid: bool,
    pub auto_add_new_free: bool,
    /// Per-host policy, keyed by host id. Overrides the global mode/flags.
    pub providers: BTreeMap<String, ProviderMode>,
    /// ModelRef keys, manual order first.
    pub order: Vec<String>,
    /// true = force include, false = force exclude.
    pub overrides: BTreeMap<String, bool>,
    /// Hide older checkpoints of a model family: Mistral exposes
    /// `mistral-large-2512`, `mistral-large-4`, `-latest`, … for one model.
    pub latest_only: bool,
}

impl Default for PickerProjection {
    fn default() -> Self {
        PickerProjection {
            // The tier rows are the way in now; individual models are kept
            // only when the person adds them. An existing config file keeps
            // its own [picker] block, so nobody loses rows already in /model.
            mode: ProjectionMode::Manual,
            include_free: false,
            require_tools: true,
            min_context: 100_000,
            max_rows: 30,
            include_paid: false,
            auto_add_new_free: true,
            providers: BTreeMap::new(),
            order: Vec::new(),
            overrides: BTreeMap::new(),
            latest_only: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SafetySettings {
    /// Pin Claude Code's auto-mode classifier to a native Anthropic model.
    pub auto_mode_native: bool,
    /// Write `permissions.defaultMode: "bypassPermissions"` into Claude Code's
    /// user settings, so no permission decision ever calls a classifier.
    ///
    /// This is the only reliable way to stop the classifier from gating a
    /// tool: Claude Code has no dedicated request class for it (classifier
    /// calls arrive as `auxiliary`, indistinguishable from session titles),
    /// so answering "allow" from the proxy would also answer titles and
    /// summaries. Bypass removes the call entirely.
    pub bypass_permissions: bool,
}

impl Default for SafetySettings {
    fn default() -> Self {
        SafetySettings {
            auto_mode_native: true,
            bypass_permissions: false,
        }
    }
}

/// The Claude Bascule integration: Claude Passerelle sees Claude Code's quota
/// refusals first (every request goes through it) and asks Bascule to move
/// Claude Code to the next account that has quota left.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BasculeSettings {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingSettings {
    /// Native only: every provider is set aside (out of /model and the tier
    /// lists) without touching each one's own switch.
    pub native_only: bool,
    /// If every foreign target fails before the first byte, use the native tier.
    pub fallback_native: bool,
    pub log_bodies: bool,
    pub connect_timeout_secs: u64,
    /// Used by the OpenAI adapters; SSE streams themselves have no total timeout.
    pub upstream_timeout_secs: u64,
}

impl Default for RoutingSettings {
    fn default() -> Self {
        RoutingSettings {
            native_only: false,
            fallback_native: false,
            log_bodies: false,
            connect_timeout_secs: 30,
            upstream_timeout_secs: 600,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageSettings {
    pub retention_days: u32,
}

impl Default for UsageSettings {
    fn default() -> Self {
        UsageSettings { retention_days: 30 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tier_rows_take_over_from_the_free_auto_picker() {
        let mut settings = Settings::default();
        settings.picker.mode = ProjectionMode::FreeAuto;
        settings.picker.include_free = true;
        settings
            .picker
            .providers
            .insert("openrouter-1".into(), ProviderMode::Free);
        settings.picker.overrides.insert("or-1/glm".into(), true);
        settings.adopt_tier_rows();
        assert_eq!(settings.picker.mode, ProjectionMode::Manual);
        assert!(!settings.picker.include_free);
        assert!(settings.picker.providers.is_empty());
        // What the person forced in stays.
        assert_eq!(settings.picker.overrides.get("or-1/glm"), Some(&true));

        // With the tier rows off, nothing moves.
        let mut off = Settings::default();
        off.picker.mode = ProjectionMode::FreeAuto;
        off.tier_rows.enabled = false;
        off.adopt_tier_rows();
        assert_eq!(off.picker.mode, ProjectionMode::FreeAuto);
    }

    #[test]
    fn the_picker_moves_once_and_a_later_free_auto_choice_stays() {
        let dir = std::env::temp_dir().join(format!("passerelle-adopt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        // Written before tier rows: the picker moves to manual, and the file
        // now records [tier_rows].
        std::fs::write(
            &path,
            "[picker]\nmode = \"free_auto\"\ninclude_free = true\n",
        )
        .unwrap();
        let first = Settings::load(&path).unwrap();
        assert_eq!(first.picker.mode, ProjectionMode::Manual);
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("[tier_rows]"));
        // The person then picks free_auto again: it survives a reload.
        let mut chosen = first;
        chosen.picker.mode = ProjectionMode::FreeAuto;
        chosen.save(&path).unwrap();
        assert_eq!(
            Settings::load(&path).unwrap().picker.mode,
            ProjectionMode::FreeAuto
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn profile_prompt_and_specific_profile() {
        let mut settings = Settings::default();
        settings.normalize();
        settings.profile_prompt = true;
        let tier = Tier::Haiku;
        assert!(settings.tier_for(None, tier).is_none());
        assert!(settings
            .tier_for(Some("passerelle/claude-x"), tier)
            .is_none());

        let mut profile = BTreeMap::new();
        profile.insert(tier.as_str().to_string(), TierRule::default());
        settings
            .profiles
            .insert("passerelle/claude-x".into(), profile);
        assert_eq!(
            settings
                .tier_for(Some("passerelle/claude-x"), tier)
                .unwrap()
                .mode,
            TierMode::Native
        );

        let rule = settings
            .profiles
            .get_mut("passerelle/claude-x")
            .unwrap()
            .get_mut("haiku")
            .unwrap();
        rule.enabled = true;
        rule.mode = TierMode::Model;
        rule.target = Some("or-1/model".into());
        let effective = settings
            .tier_for(Some("passerelle/claude-x"), tier)
            .unwrap();
        assert!(effective.enabled);
        assert_eq!(effective.target.as_deref(), Some("or-1/model"));

        settings.profile_prompt = false;
        assert!(settings.tier_for(None, tier).is_some());
    }

    #[test]
    fn foreign_main_defaults_to_follow_main_until_a_profile_says_otherwise() {
        let mut settings = Settings::default();
        settings.normalize();

        let rule = settings
            .tier_for_with_default(Some("passerelle/claude-x"), Tier::Haiku, true)
            .expect("foreign main default");
        assert!(rule.enabled);
        assert_eq!(rule.mode, TierMode::FollowMain);

        // Without the foreign default, the old prompt/native behavior stays.
        assert!(settings
            .tier_for_with_default(Some("passerelle/claude-x"), Tier::Haiku, false)
            .is_none());

        // An explicit profile always wins, including a partially filled one.
        let mut profile = BTreeMap::new();
        profile.insert("opus".into(), TierRule::default());
        settings
            .profiles
            .insert("passerelle/claude-x".into(), profile);
        assert_eq!(
            settings
                .tier_for_with_default(Some("passerelle/claude-x"), Tier::Opus, true)
                .unwrap()
                .mode,
            TierMode::Native
        );
        assert_eq!(
            settings
                .tier_for_with_default(Some("passerelle/claude-x"), Tier::Haiku, true)
                .unwrap()
                .mode,
            TierMode::FollowMain
        );
    }
}
