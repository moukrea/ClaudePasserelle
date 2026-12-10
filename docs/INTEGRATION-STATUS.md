# Intégrations — statut

Document généré depuis `crates/passerelle-core/src/integrations/registry.rs`.
Dernière génération : 2026-12-10. Mis à jour à chaque tour de boucle. Une étape n'est `done` que si ses critères sont remplis.

## Légende

- **Verified** — testé en réel (auth + requête + cache).
- **Untested** — code écrit, non testable sans compte/abonnement.
- **Blocked** — pas d'endpoint HTTP, ou refus documenté.

## Providers API (25)

| Clé | Auth | Cache | Invalideurs | Statut | Note |
|---|---|---|---|---|---|
| `alibaba-qwen` | api_key | unknown | — | **untested** | OpenAI-compatible endpoint answers 401 without a key. |
| `anthropic` | cli_session | explicit | model | **verified** | Native passthrough; cache_control blocks survive byte for byte. |
| `baidu` | api_key | unknown | — | **untested** | Endpoint answers 403 without a key. |
| `byteplus` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |
| `cerebras` | api_key | unknown | — | **untested** | Endpoint answers 403; no public model list without a key. |
| `codebuddy` | device_code | unknown | — | **untested** | State handshake verified; token polling not testable without an account. |
| `cohere` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |
| `deepseek` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |
| `github-copilot` | device_code | unknown | — | **untested** | Catalog syncs; chat needs a plan with model access. |
| `google` | api_key | automatic | model | **untested** | OpenAI-compatible endpoint; implicit caching. |
| `groq` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |
| `meta` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |
| `microsoft-foundry` | api_key | unknown | — | **untested** | Base URL needs a per-deployment suffix; not reachable as-is. |
| `minimax` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |
| `mistral` | api_key | automatic | model | **verified** | Automatic caching measured; changing effort keeps the prefix warm. |
| `moonshot` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |
| `nvidia` | api_key | unknown | — | **verified** | Public model list, no key needed to browse. |
| `openai` | api_key | automatic | model | **verified** | prompt_cache_key sent from the Claude Code session id. |
| `opencode` | api_key | unknown | — | **verified** | Public catalog; free tier is a per-IP daily quota. |
| `reflection` | api_key | unknown | — | **untested** | OpenAI-compatible base is /openai/v1; answers 401 without a key. |
| `stepfun` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |
| `tencent` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |
| `xai` | api_key | unknown | — | **untested** | API key path; the CLI uses a separate subscription proxy. |
| `xiaomi` | api_key | unknown | — | **untested** | Address from MiMo's docs (2026-12); the Token Plan uses token-plan-<region>.xiaomimimo.com. |
| `zai` | api_key | unknown | — | **untested** | Endpoint answers 401 without a key. |

## CLI (17)

| Clé | Auth | Cache | Invalideurs | Statut | Note |
|---|---|---|---|---|---|
| `antigravity-cli` | cli_session | unknown | — | **verified** | Keyring (or exported file) session, refreshed with the CLI's OAuth client; generateContent verified end to end. |
| `claude-code` | cli_session | explicit | model, prompt_change | **verified** | This is the reference client. |
| `codex-cli` | browser_pkce | unknown | — | **verified** | `codex login` session import and PKCE both work; the Responses adapter is verified end to end. |
| `copilot-cli` | device_code | unknown | — | **untested** | Free 0x models need the CLI's own sign-in. |
| `gemini-cli` | cli_session | unknown | — | **untested** | Reads ~/.gemini/oauth_creds.json, refreshes it and discovers its Code Assist project; no local session to verify. |
| `grok-build` | device_code | unknown | — | **verified** | Responses API behind the subscription proxy; `grok login` session import and token refresh. |
| `kimi-code` | api_key | unknown | — | **untested** | Kimi Code plan: add the plan key from the Kimi console; the coding endpoint answers 401 without one. |
| `mimo-code` | api_key | unknown | — | **untested** | MiMo Token Plan: add the plan key; the endpoint answers 401 without one. |
| `minimax-code` | api_key | unknown | — | **untested** | MiniMax M Plan: add the plan key; the endpoint answers 401 without one. |
| `mirror` | api_key | unknown | — | **untested** | Reflection Beam key; the OpenAI-compatible base is /openai/v1. |
| `mistral-vibe` | cli_session | automatic | model | **verified** | Adopts the Vibe CLI's own sign-in: its API key (keyring, environment, ~/.vibe/.env), verified end to end on 2026-12-09; the OIDC session path is untested. Vibe keys bill Vibe only with metadata.call_source=vibe_code, which the adapter adds for hosts flagged vibe. |
| `muse-code` | api_key | unknown | — | **untested** | Meta Muse key; the endpoint answers 401 without one. |
| `opencode-cli` | cli_session | unknown | — | **verified** | Adopts the account the OpenCode CLI signed in with (its SQLite credential, or auth.json); the account token bills Zen and Go, verified on 2026-12-10 (37 Go models, chat 200). A plain API key stays its own way in. |
| `ori` | api_key | unknown | — | **untested** | OpenRouter key; the :free models need a free account key. |
| `qwen-code` | api_key | unknown | — | **untested** | Alibaba coding-plan key; Qwen Code's own Qwen OAuth is not adopted. |
| `step-code` | api_key | unknown | — | **untested** | Step Plan key; the plan endpoint answers 401 without one. |
| `zcode` | api_key | unknown | — | **untested** | Z.ai GLM Coding Plan key; the coding endpoint answers 401 without one. |
