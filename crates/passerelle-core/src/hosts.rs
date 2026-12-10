//! `~/.config/passerelle/hosts.toml`: provider connections. Several hosts of
//! the same kind are allowed (two OpenRouter keys, two OpenAI accounts, etc.).

use anyhow::{bail, Context, Result};

pub mod catalog;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HostKind {
    AnthropicNative,
    #[serde(rename = "openrouter")]
    OpenRouter,
    #[serde(rename = "openai")]
    OpenAI,
    Mistral,
    Ollama,
    #[serde(rename = "custom_openai")]
    CustomOpenAI,
    CustomAnthropic,
    /// OpenCode Zen (https://opencode.ai/zen/v1): OpenAI-compatible, with a
    /// public catalog and a free tier that only the OpenCode client may use.
    OpenCode,
    /// GitHub Copilot (https://api.githubcopilot.com): OpenAI-compatible, but
    /// the model list depends on a `Copilot-Integration-Id` header.
    Copilot,
    /// Tencent CodeBuddy Code: OpenAI-compatible, authenticated with a raw
    /// `X-Api-Key` rather than a bearer token.
    CodeBuddy,
    /// x.ai Grok Build: a Responses API behind a subscription proxy that
    /// requires an `x-grok-client-version` header.
    Grok,
    /// Google Antigravity: the public `generateContent` shape on the
    /// cloudcode endpoint, with a weekly free agent quota.
    Antigravity,
    /// Google Gemini CLI: the same Code Assist envelope on the production
    /// endpoint, signed in through the Gemini CLI's own Google account.
    GeminiCli,
}

impl HostKind {
    pub fn label(self) -> &'static str {
        match self {
            HostKind::AnthropicNative => "Anthropic (Claude Code login)",
            HostKind::OpenRouter => "OpenRouter",
            HostKind::OpenAI => "OpenAI",
            HostKind::Mistral => "Mistral",
            HostKind::Ollama => "Ollama",
            HostKind::CustomOpenAI => "Custom OpenAI-compatible",
            HostKind::CustomAnthropic => "Custom Anthropic-compatible",
            HostKind::OpenCode => "OpenCode Zen",
            HostKind::Copilot => "GitHub Copilot",
            HostKind::CodeBuddy => "CodeBuddy Code",
            HostKind::Grok => "Grok Build",
            HostKind::Antigravity => "Antigravity",
            HostKind::GeminiCli => "Gemini CLI",
        }
    }

    pub fn default_base_url(self) -> Option<&'static str> {
        match self {
            HostKind::AnthropicNative => None,
            HostKind::OpenRouter => Some("https://openrouter.ai/api/v1"),
            HostKind::OpenAI => Some("https://api.openai.com/v1"),
            HostKind::Mistral => Some("https://api.mistral.ai/v1"),
            HostKind::Ollama => Some("http://127.0.0.1:11434/v1"),
            HostKind::CustomOpenAI | HostKind::CustomAnthropic => None,
            HostKind::OpenCode => Some("https://opencode.ai/zen/v1"),
            HostKind::Copilot => Some("https://api.githubcopilot.com"),
            // CodeBuddy publishes the base URL per edition; the user supplies
            // it with --base-url (international edition: codebuddy.ai).
            HostKind::CodeBuddy => None,
            HostKind::Grok => Some("https://cli-chat-proxy.grok.com/v1"),
            HostKind::Antigravity => Some("https://daily-cloudcode-pa.googleapis.com"),
            HostKind::GeminiCli => Some("https://cloudcode-pa.googleapis.com"),
        }
    }

    pub fn default_auth(self) -> &'static str {
        match self {
            HostKind::AnthropicNative => "native",
            HostKind::Ollama => "none",
            _ => "vault",
        }
    }

    /// Headers a provider requires on every request but cannot be expressed as
    /// a bearer token. Copilot, for one, returns a shorter model list without
    /// its integration id.
    pub fn default_headers(self) -> Vec<(&'static str, &'static str)> {
        match self {
            HostKind::Copilot => vec![
                (
                    "copilot-integration-id",
                    crate::oauth::copilot::INTEGRATION_ID,
                ),
                ("editor-version", "vscode/1.96.0"),
                ("editor-plugin-version", "copilot-chat/0.26.7"),
                ("user-agent", "GitHubCopilotChat/0.26.7"),
                ("openai-intent", "conversation-panel"),
                ("x-initiator", "user"),
            ],
            // The license gate reads the client identity.
            HostKind::Antigravity => vec![(
                "user-agent",
                "antigravity/cli/1.5.21 (aidev_client; os_type=linux)",
            )],
            HostKind::GeminiCli => vec![("user-agent", "gemini-cli/0.1.0 (linux; x86_64)")],
            // The subscription proxy answers HTTP 426 without these headers.
            HostKind::Grok => vec![
                ("x-grok-client-version", crate::oauth::grok::CLIENT_VERSION),
                (
                    "x-grok-client-identifier",
                    crate::oauth::grok::CLIENT_IDENTIFIER,
                ),
                ("x-grok-client-mode", crate::oauth::grok::CLIENT_MODE),
                (
                    "user-agent",
                    concat!("grok-shell/", "1.0.97", " (linux; x86_64)"),
                ),
            ],
            _ => Vec::new(),
        }
    }

    pub fn is_anthropic_compatible(self) -> bool {
        matches!(self, HostKind::OpenRouter | HostKind::CustomAnthropic)
    }

    pub fn is_openai_compatible(self) -> bool {
        matches!(
            self,
            HostKind::OpenAI
                | HostKind::Mistral
                | HostKind::Ollama
                | HostKind::CustomOpenAI
                | HostKind::OpenCode
                | HostKind::Copilot
                | HostKind::CodeBuddy
                | HostKind::Grok
        )
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ModelFilter {
    pub free_only: bool,
    pub min_context: Option<u32>,
    pub require_tools: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Host {
    pub id: String,
    pub kind: HostKind,
    pub label: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub base_url: Option<String>,
    /// `vault`, `native` or `none`.
    pub auth: String,
    pub model_filter: ModelFilter,
    /// Extra HTTP headers sent on every upstream request, merged after the
    /// provider defaults. Used for header-gated APIs (Copilot) and for
    /// overriding the User-Agent a provider checks.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Header carrying the credential. Defaults to `authorization` with a
    /// `Bearer` scheme; providers that want a raw key in another header
    /// (CodeBuddy uses `X-Api-Key`) set this.
    #[serde(default)]
    pub auth_header: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_sync: Option<String>,
    /// The subscription this account has, as the ranking export names it
    /// (`OpenCode Go`, `Copilot Pro`, …); none = free and paid per token.
    #[serde(default)]
    pub plan: Option<String>,
    /// The last sync refusal the provider classified itself, kept after the
    /// toast is gone so the provider row can still explain it. Cleared by a
    /// successful sync.
    #[serde(default)]
    pub sync_failure: Option<SyncFailure>,
    /// The account was adopted from Mistral Vibe's own CLI. Its key bills the
    /// Vibe subscription only when requests say they come from Vibe.
    #[serde(default)]
    pub vibe: bool,
}

/// A sync refusal with a stable code the GUI translates, plus the provider's
/// own words for the tooltip.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncFailure {
    pub code: String,
    pub message: String,
}

impl Default for Host {
    fn default() -> Self {
        Host {
            id: String::new(),
            kind: HostKind::OpenRouter,
            label: String::new(),
            enabled: true,
            base_url: None,
            auth: "vault".into(),
            model_filter: ModelFilter::default(),
            headers: BTreeMap::new(),
            auth_header: None,
            created_at: String::new(),
            updated_at: String::new(),
            last_sync: None,
            plan: None,
            sync_failure: None,
            vibe: false,
        }
    }
}

fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "host".into()
    } else {
        out
    }
}

impl Host {
    pub fn new(kind: HostKind, label: impl Into<String>) -> Self {
        let label = label.into();
        let now = crate::store::now_rfc3339();
        let id = format!(
            "{}-{}",
            slugify(&label),
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        );
        Host {
            id,
            kind,
            label,
            enabled: true,
            base_url: kind.default_base_url().map(str::to_string),
            auth: kind.default_auth().into(),
            model_filter: ModelFilter::default(),
            headers: BTreeMap::new(),
            auth_header: None,
            created_at: now.clone(),
            updated_at: now,
            last_sync: None,
            plan: None,
            sync_failure: None,
            vibe: false,
        }
    }

    /// The ranking's provider key for this account (`oc`, `copilot`, …),
    /// read from its kind or, for a preset, its address.
    pub fn provider_key(&self) -> Option<&'static str> {
        Some(match self.kind {
            HostKind::OpenRouter => "or",
            HostKind::OpenCode => "oc",
            HostKind::Copilot => "copilot",
            HostKind::Grok => "xai",
            HostKind::OpenAI => "openai",
            HostKind::Mistral => "mistral",
            HostKind::Antigravity | HostKind::GeminiCli => "google",
            HostKind::CodeBuddy => "tencent",
            _ => {
                let base = self.base_url.as_deref()?.trim_end_matches('/');
                if let Some(key) = catalog::provider_of_plan_url(base) {
                    return Some(key);
                }
                let preset = catalog::PRESETS
                    .iter()
                    .find(|p| p.base_url.is_some_and(|u| u.trim_end_matches('/') == base))?;
                match preset.key {
                    "alibaba-qwen" => "alibaba",
                    "microsoft-foundry" => "microsoft",
                    key => key,
                }
            }
        })
    }

    /// Move the account to its plan's address, or back to the provider's
    /// plain one. An address the person typed (neither of those) is kept.
    pub fn follow_plan(&mut self) {
        // Code Assist hosts are not billed per token through a plan endpoint;
        // their address is the CLI's own and must never be replaced.
        if matches!(self.kind, HostKind::Antigravity | HostKind::GeminiCli) {
            return;
        }
        let Some(key) = self.provider_key() else {
            return;
        };
        let plain = match self.kind {
            HostKind::OpenCode => self.kind.default_base_url(),
            _ => catalog::preset_for_provider(key).and_then(|p| p.base_url),
        };
        let current = self.base_url.as_deref().map(|u| u.trim_end_matches('/'));
        let ours = current.is_none()
            || current == plain.map(|u| u.trim_end_matches('/'))
            || current.is_some_and(|u| catalog::provider_of_plan_url(u).is_some());
        if !ours {
            return;
        }
        let target = self
            .plan
            .as_deref()
            .and_then(|plan| catalog::plan_endpoint(key, plan))
            .map(|e| e.base_url)
            .or(plain);
        self.base_url = target.map(str::to_string);
    }

    pub fn base_url(&self) -> Result<String> {
        self.base_url
            .clone()
            .or_else(|| self.kind.default_base_url().map(str::to_string))
            .with_context(|| format!("host {} has no base_url", self.id))
    }

    pub fn secret_key(&self) -> String {
        crate::vault::Vault::host_key(&self.id)
    }

    pub fn requires_key(&self) -> bool {
        self.auth == "vault"
    }

    /// Name of the header that carries the credential.
    pub fn credential_header(&self) -> &str {
        self.auth_header.as_deref().unwrap_or(match self.kind {
            HostKind::CodeBuddy => "x-api-key",
            _ => "authorization",
        })
    }

    /// Whether the credential is sent as a bearer token. A custom header
    /// carries the raw value instead.
    pub fn credential_is_bearer(&self) -> bool {
        self.credential_header()
            .eq_ignore_ascii_case("authorization")
    }

    /// Apply the credential to a request builder, honouring the host's
    /// configured header name and scheme.
    pub fn apply_credential(
        &self,
        builder: reqwest::RequestBuilder,
        key: &str,
    ) -> reqwest::RequestBuilder {
        if self.credential_is_bearer() {
            builder.bearer_auth(key)
        } else {
            builder.header(self.credential_header(), key)
        }
    }

    pub fn model_list_url(&self) -> Result<String> {
        let base = self.base_url()?;
        let base = base.trim_end_matches('/');
        match self.kind {
            HostKind::OpenRouter | HostKind::OpenAI | HostKind::Mistral => {
                Ok(format!("{base}/models"))
            }
            HostKind::Ollama => {
                let root = base.strip_suffix("/v1").unwrap_or(base);
                Ok(format!("{root}/api/tags"))
            }
            HostKind::CustomOpenAI => Ok(format!("{base}/models")),
            HostKind::CustomAnthropic => Ok(format!("{base}/models")),
            HostKind::OpenCode => Ok(format!("{base}/models")),
            HostKind::Copilot => Ok(format!("{base}/models")),
            HostKind::CodeBuddy => Ok(format!("{base}/models")),
            HostKind::Grok => Ok(format!("{base}/models")),
            HostKind::Antigravity | HostKind::GeminiCli => {
                Ok(format!("{base}/v1internal:fetchAvailableModels"))
            }
            HostKind::AnthropicNative => bail!("the native Anthropic host has no model-list URL"),
        }
    }

    pub fn messages_url(&self) -> Result<String> {
        let base = self.base_url()?;
        let base = base.trim_end_matches('/');
        match self.kind {
            HostKind::OpenRouter | HostKind::CustomAnthropic => Ok(format!("{base}/messages")),
            HostKind::OpenAI
            | HostKind::Mistral
            | HostKind::Ollama
            | HostKind::CustomOpenAI
            | HostKind::OpenCode
            | HostKind::Copilot
            | HostKind::CodeBuddy => Ok(format!("{base}/chat/completions")),
            HostKind::Grok => Ok(format!("{base}/responses")),
            HostKind::Antigravity | HostKind::GeminiCli => {
                Ok(format!("{base}/v1internal:generateContent"))
            }
            HostKind::AnthropicNative => bail!("the native Anthropic host is not a foreign route"),
        }
    }

    /// Provider defaults merged with the per-host overrides, case-insensitively.
    pub fn request_headers(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .kind
            .default_headers()
            .into_iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        for (name, value) in &self.headers {
            if let Some(slot) = out
                .iter_mut()
                .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
            {
                slot.1 = value.clone();
            } else {
                out.push((name.clone(), value.clone()));
            }
        }
        out
    }

    /// Per-conversation headers. OpenCode's gateway (Zen and Go) routes and
    /// caches a conversation by `x-opencode-session`, and Go refuses a
    /// request without one.
    pub fn session_headers(&self, session: Option<&str>) -> Vec<(String, String)> {
        let opencode = self
            .base_url()
            .ok()
            .and_then(|base| reqwest::Url::parse(&base).ok())
            .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
            .is_some_and(|host| host == "opencode.ai" || host.ends_with(".opencode.ai"));
        if !opencode {
            return Vec::new();
        }
        let id: String = session
            .unwrap_or_default()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(64)
            .collect();
        let id = if id.is_empty() {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default();
            format!("passerelle{nanos}")
        } else {
            id
        };
        vec![("x-opencode-session".into(), format!("ses_{id}"))]
    }

    pub fn touch_sync(&mut self) {
        let now = crate::store::now_rfc3339();
        self.last_sync = Some(now.clone());
        self.updated_at = now;
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hosts {
    #[serde(rename = "host")]
    pub hosts: Vec<Host>,
    /// Native only (`routing.native_only`): no host serves, whatever its
    /// own switch says. Not saved: the setting is the source.
    #[serde(skip)]
    pub suspended: bool,
}

impl Hosts {
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let hosts: Hosts =
                    toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
                Ok(hosts)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Hosts::default()),
            Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = toml::to_string_pretty(self).context("serialize hosts")?;
        crate::store::atomic_write(path, text.as_bytes(), 0o600)
    }

    pub fn get(&self, id: &str) -> Option<&Host> {
        self.hosts.iter().find(|h| h.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Host> {
        self.hosts.iter_mut().find(|h| h.id == id)
    }

    pub fn upsert(&mut self, host: Host) {
        if let Some(existing) = self.get_mut(&host.id) {
            *existing = host;
        } else {
            self.hosts.push(host);
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<Host> {
        let index = self.hosts.iter().position(|h| h.id == id)?;
        Some(self.hosts.remove(index))
    }

    pub fn len(&self) -> usize {
        self.hosts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty()
    }

    pub fn enabled(&self) -> impl Iterator<Item = &Host> {
        let suspended = self.suspended;
        self.hosts.iter().filter(move |h| h.enabled && !suspended)
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn native_only_sets_every_host_aside() {
        let mut hosts = super::Hosts::default();
        hosts.hosts.push(super::Host {
            id: "a".into(),
            enabled: true,
            ..Default::default()
        });
        assert_eq!(hosts.enabled().count(), 1);
        hosts.suspended = true;
        assert_eq!(hosts.enabled().count(), 0);
        assert!(hosts.hosts[0].enabled, "each host keeps its own switch");
    }

    #[test]
    fn an_account_follows_its_plan_address_and_back() {
        let preset = catalog::find("zai").unwrap();
        let mut host = catalog::host_for(preset, "Z.ai");
        host.plan = Some("GLM Coding Plan Pro".into());
        host.follow_plan();
        assert_eq!(
            host.base_url.as_deref(),
            Some("https://api.z.ai/api/coding/paas/v4")
        );
        assert_eq!(host.provider_key(), Some("zai"));
        host.plan = None;
        host.follow_plan();
        assert_eq!(host.base_url.as_deref(), preset.base_url);
        // An address the person typed stays.
        host.base_url = Some("https://my.proxy/v1".into());
        host.plan = Some("GLM Coding Plan Pro".into());
        host.follow_plan();
        assert_eq!(host.base_url.as_deref(), Some("https://my.proxy/v1"));
    }
    use super::*;

    #[test]
    fn opencode_requests_carry_the_conversation_as_their_session() {
        let mut go = Host::new(HostKind::CustomOpenAI, "OpenCode Go");
        go.base_url = Some("https://opencode.ai/inference/go/openai/v1".into());
        assert_eq!(
            go.session_headers(Some("6f1c-2a9e")),
            vec![("x-opencode-session".to_string(), "ses_6f1c2a9e".to_string())]
        );
        let probe = go.session_headers(None);
        assert!(probe[0].1.starts_with("ses_passerelle"), "{probe:?}");
        assert_eq!(
            Host::new(HostKind::OpenCode, "Zen")
                .session_headers(Some("s"))
                .len(),
            1
        );
        assert!(Host::new(HostKind::OpenAI, "OpenAI")
            .session_headers(Some("s"))
            .is_empty());
    }

    #[test]
    fn bearer_by_default_and_raw_key_for_codebuddy() {
        let host = Host::new(HostKind::OpenAI, "OpenAI");
        assert_eq!(host.credential_header(), "authorization");
        assert!(host.credential_is_bearer());

        let mut buddy = Host::new(HostKind::CodeBuddy, "CodeBuddy");
        assert_eq!(buddy.credential_header(), "x-api-key");
        assert!(!buddy.credential_is_bearer());

        // An explicit override wins over the kind default.
        buddy.auth_header = Some("x-custom-key".into());
        assert_eq!(buddy.credential_header(), "x-custom-key");
    }
}
