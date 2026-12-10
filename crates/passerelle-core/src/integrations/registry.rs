//! The integration registry: one row per provider API and per coding CLI.

use crate::hosts::HostKind;
use serde::Serialize;

/// How a host authenticates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    /// No credential (local models).
    None,
    /// A static API key in the vault.
    ApiKey,
    /// OAuth 2.0 device code (RFC 8628).
    DeviceCode,
    /// Browser + PKCE with a loopback callback.
    BrowserPkce,
    /// The host adopts the session its own CLI stored.
    CliSession,
}

/// Whether a provider documents prompt caching, and how it is expressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheMode {
    /// The provider has no prompt cache.
    None,
    /// Automatic prefix caching, reported as `cached_tokens`.
    Automatic,
    /// Explicit breakpoints (`cache_control`).
    Explicit,
    /// Not documented — treated as absent until measured.
    Unknown,
}

/// What invalidates a cached prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Invalidator {
    /// Switching model inside the same provider.
    Model,
    /// Changing the reasoning effort.
    Effort,
    /// Editing the system prompt or the tool list.
    PromptChange,
}

/// Whether an integration has been exercised against the real provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Tested end to end (auth + request + cache).
    Verified,
    /// Code exists but no account was available to test it.
    Untested,
    /// No HTTP endpoint, or the provider refuses third-party clients.
    Blocked,
}

/// Which half of the table a row belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    /// A provider API reachable over HTTP.
    Provider,
    /// A coding CLI.
    Cli,
}

#[derive(Debug, Clone)]
pub struct Integration {
    pub key: &'static str,
    pub section: Section,
    pub label: &'static str,
    pub kind: HostKind,
    pub auth: AuthKind,
    pub base_url: Option<&'static str>,
    pub cache: CacheMode,
    pub invalidators: &'static [Invalidator],
    pub status: Status,
    /// Provider API key this CLI rides on, when it is a thin client.
    pub provider: Option<&'static str>,
    /// Why the status is what it is, shown in the UI and the status document.
    pub note: &'static str,
}

const MODEL_ONLY: &[Invalidator] = &[Invalidator::Model];
const MODEL_AND_PROMPT: &[Invalidator] = &[Invalidator::Model, Invalidator::PromptChange];
const NONE: &[Invalidator] = &[];

/// Every integration, sorted by key.
pub const INTEGRATIONS: &[Integration] = &[
    // ---- Provider APIs ----
    Integration {
        section: Section::Provider,
        key: "alibaba-qwen",
        label: "Alibaba Qwen",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://dashscope-intl.aliyuncs.com/compatible-mode/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "OpenAI-compatible endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "anthropic",
        label: "Anthropic (Claude)",
        kind: HostKind::AnthropicNative,
        auth: AuthKind::CliSession,
        base_url: None,
        cache: CacheMode::Explicit,
        invalidators: MODEL_ONLY,
        provider: None,
        status: Status::Verified,
        note: "Native passthrough; cache_control blocks survive byte for byte.",
    },
    Integration {
        section: Section::Provider,
        key: "baidu",
        label: "Baidu ERNIE",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://qianfan.baidubce.com/v2"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 403 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "byteplus",
        label: "ByteDance Seed",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://ark.ap-southeast.bytepluses.com/api/v3"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "cerebras",
        label: "Cerebras",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.cerebras.ai/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 403; no public model list without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "codebuddy",
        label: "CodeBuddy Code",
        kind: HostKind::CodeBuddy,
        auth: AuthKind::DeviceCode,
        base_url: Some("https://www.codebuddy.ai"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "State handshake verified; token polling not testable without an account.",
    },
    Integration {
        section: Section::Provider,
        key: "cohere",
        label: "Cohere",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.cohere.ai/compatibility/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "deepseek",
        label: "DeepSeek",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.deepseek.com/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "github-copilot",
        label: "GitHub Copilot",
        kind: HostKind::Copilot,
        auth: AuthKind::DeviceCode,
        base_url: Some("https://api.githubcopilot.com"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Catalog syncs; chat needs a plan with model access.",
    },
    Integration {
        section: Section::Provider,
        key: "google",
        label: "Google Gemini",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://generativelanguage.googleapis.com/v1beta/openai"),
        cache: CacheMode::Automatic,
        invalidators: MODEL_ONLY,
        provider: None,
        status: Status::Untested,
        note: "OpenAI-compatible endpoint; implicit caching.",
    },
    Integration {
        section: Section::Provider,
        key: "groq",
        label: "Groq",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.groq.com/openai/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "meta",
        label: "Meta Muse",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.meta.ai/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "microsoft-foundry",
        label: "Microsoft Foundry",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://models.inference.ai.azure.com"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Base URL needs a per-deployment suffix; not reachable as-is.",
    },
    Integration {
        section: Section::Provider,
        key: "minimax",
        label: "MiniMax",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.minimax.io/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "mistral",
        label: "Mistral",
        kind: HostKind::Mistral,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.mistral.ai/v1"),
        cache: CacheMode::Automatic,
        invalidators: MODEL_ONLY,
        provider: None,
        status: Status::Verified,
        note: "Automatic caching measured; changing effort keeps the prefix warm.",
    },
    Integration {
        section: Section::Provider,
        key: "moonshot",
        label: "Moonshot Kimi",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.moonshot.ai/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "nvidia",
        label: "NVIDIA NIM",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://integrate.api.nvidia.com/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Verified,
        note: "Public model list, no key needed to browse.",
    },
    Integration {
        section: Section::Provider,
        key: "openai",
        label: "OpenAI",
        kind: HostKind::OpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.openai.com/v1"),
        cache: CacheMode::Automatic,
        invalidators: MODEL_ONLY,
        provider: None,
        status: Status::Verified,
        note: "prompt_cache_key sent from the Claude Code session id.",
    },
    Integration {
        section: Section::Provider,
        key: "opencode",
        label: "OpenCode Zen",
        kind: HostKind::OpenCode,
        auth: AuthKind::ApiKey,
        base_url: Some("https://opencode.ai/zen/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Verified,
        note: "Public catalog; free tier is a per-IP daily quota.",
    },
    Integration {
        section: Section::Provider,
        key: "reflection",
        label: "Reflection Beam",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.reflection.ai/openai/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "OpenAI-compatible base is /openai/v1; answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "stepfun",
        label: "StepFun",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.stepfun.ai/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "tencent",
        label: "Tencent Hunyuan",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.hunyuan.cloud.tencent.com/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    Integration {
        section: Section::Provider,
        key: "xai",
        label: "xAI Grok",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.x.ai/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "API key path; the CLI uses a separate subscription proxy.",
    },
    Integration {
        section: Section::Provider,
        key: "xiaomi",
        label: "Xiaomi MiMo",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.xiaomimimo.com/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Address from MiMo's docs (2026-12); the Token Plan uses token-plan-<region>.xiaomimimo.com.",
    },
    Integration {
        section: Section::Provider,
        key: "zai",
        label: "Z.ai GLM",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.z.ai/api/paas/v4"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        provider: None,
        status: Status::Untested,
        note: "Endpoint answers 401 without a key.",
    },
    // ---- Coding CLIs ----
    Integration {
        section: Section::Cli,
        key: "antigravity-cli",
        provider: Some("google"),
        label: "Antigravity CLI",
        kind: HostKind::Antigravity,
        auth: AuthKind::CliSession,
        base_url: Some("https://daily-cloudcode-pa.googleapis.com"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Verified,
        note: "Keyring (or exported file) session, refreshed with the CLI's OAuth client; generateContent verified end to end.",
    },
    Integration {
        section: Section::Cli,
        key: "claude-code",
        provider: Some("anthropic"),
        label: "Claude Code",
        kind: HostKind::AnthropicNative,
        auth: AuthKind::CliSession,
        base_url: None,
        cache: CacheMode::Explicit,
        invalidators: MODEL_AND_PROMPT,
        status: Status::Verified,
        note: "This is the reference client.",
    },
    Integration {
        section: Section::Cli,
        key: "codex-cli",
        provider: Some("openai"),
        label: "Codex CLI",
        kind: HostKind::OpenAI,
        auth: AuthKind::BrowserPkce,
        base_url: Some("https://chatgpt.com/backend-api/codex"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Verified,
        note: "`codex login` session import and PKCE both work; the Responses adapter is verified end to end.",
    },
    Integration {
        section: Section::Cli,
        key: "copilot-cli",
        provider: Some("github-copilot"),
        label: "Copilot CLI",
        kind: HostKind::Copilot,
        auth: AuthKind::DeviceCode,
        base_url: Some("https://api.githubcopilot.com"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "Free 0x models need the CLI's own sign-in.",
    },
    Integration {
        section: Section::Cli,
        key: "gemini-cli",
        provider: Some("google"),
        label: "Gemini CLI",
        kind: HostKind::GeminiCli,
        auth: AuthKind::CliSession,
        base_url: Some("https://cloudcode-pa.googleapis.com"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "Reads ~/.gemini/oauth_creds.json, refreshes it and discovers its Code Assist project; no local session to verify.",
    },
    Integration {
        section: Section::Cli,
        key: "grok-build",
        provider: Some("xai"),
        label: "Grok Build",
        kind: HostKind::Grok,
        auth: AuthKind::DeviceCode,
        base_url: Some("https://cli-chat-proxy.grok.com/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Verified,
        note: "Responses API behind the subscription proxy; `grok login` session import and token refresh.",
    },
    Integration {
        section: Section::Cli,
        key: "kimi-code",
        provider: Some("moonshot"),
        label: "Kimi Code",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.kimi.ai/coding/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "Kimi Code plan: add the plan key from the Kimi console; the coding endpoint answers 401 without one.",
    },
    Integration {
        section: Section::Cli,
        key: "mimo-code",
        provider: Some("xiaomi"),
        label: "MiMo Code",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://token-plan-sgp.xiaomimimo.com/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "MiMo Token Plan: add the plan key; the endpoint answers 401 without one.",
    },
    Integration {
        section: Section::Cli,
        key: "minimax-code",
        provider: Some("minimax"),
        label: "MiniMax Code",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.minimax.io/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "MiniMax M Plan: add the plan key; the endpoint answers 401 without one.",
    },
    Integration {
        section: Section::Cli,
        key: "mirror",
        provider: Some("reflection"),
        label: "Mirror",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.reflection.ai/openai/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "Reflection Beam key; the OpenAI-compatible base is /openai/v1.",
    },
    Integration {
        section: Section::Cli,
        key: "mistral-vibe",
        provider: Some("mistral"),
        label: "Mistral Vibe",
        kind: HostKind::Mistral,
        auth: AuthKind::CliSession,
        base_url: Some("https://api.mistral.ai/v1"),
        cache: CacheMode::Automatic,
        invalidators: MODEL_ONLY,
        status: Status::Verified,
        note: "Adopts the Vibe CLI's own sign-in: its API key (keyring, environment, ~/.vibe/.env), verified end to end on 2026-12-09; the OIDC session path is untested. Vibe keys bill Vibe only with metadata.call_source=vibe_code, which the adapter adds for hosts flagged vibe.",
    },
    Integration {
        section: Section::Cli,
        key: "muse-code",
        provider: Some("meta"),
        label: "Muse Code",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.meta.ai/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "Meta Muse key; the endpoint answers 401 without one.",
    },
    Integration {
        section: Section::Cli,
        key: "opencode-cli",
        provider: Some("opencode"),
        label: "OpenCode",
        kind: HostKind::OpenCode,
        auth: AuthKind::CliSession,
        base_url: Some("https://opencode.ai/zen/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Verified,
        note: "Adopts the account the OpenCode CLI signed in with (its SQLite credential, or auth.json); the account token bills Zen and Go, verified on 2026-12-10 (37 Go models, chat 200). A plain API key stays its own way in.",
    },
    Integration {
        section: Section::Cli,
        key: "ori",
        provider: Some("openrouter"),
        label: "Ori",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://openrouter.ai/api/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "OpenRouter key; the :free models need a free account key.",
    },
    Integration {
        section: Section::Cli,
        key: "qwen-code",
        provider: Some("alibaba-qwen"),
        label: "Qwen Code",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://coding-intl.dashscope.aliyuncs.com/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "Alibaba coding-plan key; Qwen Code's own Qwen OAuth is not adopted.",
    },
    Integration {
        section: Section::Cli,
        key: "step-code",
        provider: Some("stepfun"),
        label: "Step Code",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.stepfun.ai/step_plan/v1"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "Step Plan key; the plan endpoint answers 401 without one.",
    },
    Integration {
        section: Section::Cli,
        key: "zcode",
        provider: Some("zai"),
        label: "ZCode",
        kind: HostKind::CustomOpenAI,
        auth: AuthKind::ApiKey,
        base_url: Some("https://api.z.ai/api/coding/paas/v4"),
        cache: CacheMode::Unknown,
        invalidators: NONE,
        status: Status::Untested,
        note: "Z.ai GLM Coding Plan key; the coding endpoint answers 401 without one.",
    },
];

pub fn find(key: &str) -> Option<&'static Integration> {
    INTEGRATIONS
        .iter()
        .find(|integration| integration.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_sorted_within_each_section() {
        let keys: Vec<&str> = INTEGRATIONS.iter().map(|i| i.key).collect();
        let unique = {
            let mut copy = keys.clone();
            copy.sort_unstable();
            copy.dedup();
            copy
        };
        assert_eq!(keys.len(), unique.len(), "duplicate key");

        // Providers first, then CLIs; each block sorted by key.
        let mut ordered: Vec<(&Section, &str)> =
            INTEGRATIONS.iter().map(|i| (&i.section, i.key)).collect();
        let mut sorted = ordered.clone();
        sorted.sort();
        assert_eq!(
            ordered, sorted,
            "INTEGRATIONS must be sorted by (section, key)"
        );
        ordered.clear();
    }

    #[test]
    fn every_row_has_a_note() {
        for integration in INTEGRATIONS {
            assert!(
                !integration.note.is_empty(),
                "{} has no note",
                integration.key
            );
        }
    }

    #[test]
    fn every_section_is_represented() {
        assert!(INTEGRATIONS.iter().any(|i| i.section == Section::Provider));
        assert!(INTEGRATIONS.iter().any(|i| i.section == Section::Cli));
    }

    #[test]
    fn apikey_rows_have_a_base_url() {
        for integration in INTEGRATIONS {
            if integration.auth == AuthKind::ApiKey {
                assert!(
                    integration.base_url.is_some(),
                    "{} uses an API key but has no base URL",
                    integration.key
                );
            }
        }
    }
}
