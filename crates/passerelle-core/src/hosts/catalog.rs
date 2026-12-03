//! Built-in provider presets.
//!
//! Host kinds used to be a closed enum, so every new OpenAI-compatible
//! provider needed a code change. They are presets now: a kind, a base URL,
//! an optional credential header and a label. Adding one is a table entry.

use super::{Host, HostKind};

/// A provider the user can add without typing a base URL.
pub struct Preset {
    pub kind: HostKind,
    /// Stable key used in configuration and the CLI.
    pub key: &'static str,
    pub label: &'static str,
    /// Default base URL, when the provider has a public one.
    pub base_url: Option<&'static str>,
    /// Header carrying the credential, when it is not `Authorization: Bearer`.
    pub auth_header: Option<&'static str>,
}

/// Every preset Passerelle ships with, sorted by key.
pub const PRESETS: &[Preset] = &[
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "alibaba-qwen",
        label: "Alibaba Qwen",
        base_url: Some("https://dashscope-intl.aliyuncs.com/compatible-mode/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "baidu",
        label: "Baidu ERNIE",
        base_url: Some("https://qianfan.baidubce.com/v2"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "byteplus",
        label: "ByteDance Seed",
        base_url: Some("https://ark.ap-southeast.bytepluses.com/api/v3"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "cerebras",
        label: "Cerebras",
        base_url: Some("https://api.cerebras.ai/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "cohere",
        label: "Cohere",
        base_url: Some("https://api.cohere.ai/compatibility/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "deepseek",
        label: "DeepSeek",
        base_url: Some("https://api.deepseek.com/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "google",
        label: "Google Gemini",
        base_url: Some("https://generativelanguage.googleapis.com/v1beta/openai"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "groq",
        label: "Groq",
        base_url: Some("https://api.groq.com/openai/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "meta",
        label: "Meta Muse",
        base_url: Some("https://api.meta.ai/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "microsoft-foundry",
        label: "Microsoft Foundry",
        base_url: Some("https://models.inference.ai.azure.com"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "minimax",
        label: "MiniMax",
        base_url: Some("https://api.minimax.io/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "moonshot",
        label: "Moonshot Kimi",
        base_url: Some("https://api.moonshot.ai/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "nvidia",
        label: "NVIDIA NIM",
        base_url: Some("https://integrate.api.nvidia.com/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "reflection",
        label: "Reflection Beam",
        base_url: Some("https://api.reflection.ai/openai/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "stepfun",
        label: "StepFun",
        base_url: Some("https://api.stepfun.ai/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "tencent",
        label: "Tencent Hunyuan",
        base_url: Some("https://api.hunyuan.cloud.tencent.com/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "xai",
        label: "xAI Grok",
        base_url: Some("https://api.x.ai/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "xiaomi",
        label: "Xiaomi MiMo",
        base_url: Some("https://api.mimo.ai/v1"),
        auth_header: None,
    },
    Preset {
        kind: HostKind::CustomOpenAI,
        key: "zai",
        label: "Z.ai GLM",
        base_url: Some("https://api.z.ai/api/paas/v4"),
        auth_header: None,
    },
];

pub fn find(key: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|preset| preset.key == key)
}

/// Every preset, as a stable JSON shape for the UI.
pub fn all() -> Vec<(&'static str, &'static str, HostKind, Option<&'static str>)> {
    PRESETS
        .iter()
        .map(|p| (p.key, p.label, p.kind, p.base_url))
        .collect()
}

/// A host configured from a preset, ready to upsert.
pub fn host_for(preset: &Preset, label: &str) -> Host {
    let mut host = Host::new(preset.kind, label);
    host.base_url = preset.base_url.map(str::to_string);
    host.auth_header = preset.auth_header.map(str::to_string);
    host
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_unique_and_sorted() {
        let mut keys: Vec<&str> = PRESETS.iter().map(|p| p.key).collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted, "PRESETS must stay sorted by key");
        keys.dedup();
        assert_eq!(keys.len(), PRESETS.len(), "duplicate preset key");
    }

    #[test]
    fn every_preset_has_an_https_base_url() {
        for preset in PRESETS {
            assert!(
                preset
                    .base_url
                    .is_some_and(|url| url.starts_with("https://")),
                "preset {} has no https base URL",
                preset.key
            );
        }
    }

    #[test]
    fn host_for_copies_the_preset() {
        let preset = find("groq").expect("groq preset");
        let host = host_for(preset, "Groq perso");
        assert_eq!(host.label, "Groq perso");
        assert_eq!(
            host.base_url.as_deref(),
            Some("https://api.groq.com/openai/v1")
        );
        assert!(host.enabled);
    }
}
