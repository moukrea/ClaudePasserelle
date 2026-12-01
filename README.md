# Passerelle

Use any model in Claude Code, without giving up native Claude.

Passerelle is a local Rust daemon + Tauri app that sits between Claude Code and its providers.
Anthropic traffic keeps Claude Code's own claude.ai OAuth login and is forwarded byte-for-byte; projected
foreign models (OpenRouter free, Mistral, OpenAI, Ollama, custom) are routed through the same
`ANTHROPIC_BASE_URL` endpoint.

> Independent tool, not affiliated with Anthropic. Anthropic does not officially support routing Claude
> Code to non-Claude models; this is an experimental, local-first tool.

## Status

This repository currently implements the first slices of the plan:

- native Anthropic passthrough (OAuth, SSE, cache markers, headers) and health endpoint;
- OpenRouter host with API-key auth;
- dynamic OpenRouter `/models` sync and free-model detection;
- Mistral/OpenAI-compatible catalogs: provider metadata (`name`, `aliases`, `capabilities`,
  `max_context_length`) is used instead of guessing, readable labels, model families, and a
  `/model` projection that keeps only the newest checkpoint of each family (dozens of Mistral ids
  collapse to 12 rows); `passerelle models --all` lists every checkpoint;
- per-model effort negotiation: OpenRouter's `supported_efforts` is carried into the catalog and
  the adapter picks a level the provider accepts (`max`/`xhigh` reach the upstream; Mistral has no
  `medium`, OpenAI stops at `high`), so `/effort` never turns into a 400; mid-conversation effort
  updates from Claude Code are folded into the request-level effort for foreign providers, which
  do not all support `configuration_update`;
- Claude Code `/model` projection (stable `passerelle/claude-*` aliases, `behavesAs`, `modelSettings`, per-host policy: all / free only / selection);
- stable aliases keep routing after a projection change (provider policy, `latest_only`, catalog
  refresh) as long as the model is still in the catalog, so a session pinned to an old `/model`
  row does not fail with "model may not exist";
- image input on text-only models: Claude Code replays earlier screenshots on every turn, so
  Passerelle replaces image blocks with a visible note when the routed model has no vision
  capability (vision models receive the image unchanged); upstream 404s are reported as gateway
  errors instead of being translated by Claude Code into "the selected model may not exist";
- Haiku/Sonnet/Opus/Fable tier routing, including forced full model IDs and virtual response model names;
- context guard for mapped models;
- per-main-model internal profiles: an explicit `/model` choice is never remapped; when the main model is a non-Anthropic model served by Passerelle, internal Haiku/Sonnet/Opus/Fable/Mythos requests follow that same model by default, and the GUI lets you override each tier; Anthropic main models keep the native fallback;
- safety toggle keeping the auto-mode classifier and permission checks on native Anthropic;
- OpenAI-compatible translation adapter (Chat Completions: OpenAI API key, Mistral, Ollama, custom);
- experimental OpenAI ChatGPT OAuth (Codex PKCE) with the Codex Responses adapter;
- model compatibility probes (small tool call) from the Models page;
- usage journal (native + foreign, metadata only) and Usage dashboard;
- Tauri 2 shell with a static UI (hosts, models, tiers, `/model`, usage, settings, doctor);
- CLI daemon/control socket, source installer and first `install`/`doctor` path;
- free CLI tiers as hosts: OpenCode Zen (`open_code`, public catalog, per-IP daily free quota),
  Grok Build (`grok`, device login or `auth grok-import` to adopt `~/.grok/auth.json`),
  GitHub Copilot and CodeBuddy Code (`copilot`, `codebuddy`) behind the same host shape;
- per-host credential header (`auth_header`), so a provider that wants a raw key in `X-Api-Key`
  (CodeBuddy) works alongside bearer hosts;
- generic OAuth device-code flow (`oauth/device.rs`) shared by Copilot and Grok, with per-host
  refresh in the proxy.

### Free-tier status (what is verified, what is not)

Verified end to end against the live providers:

- **OpenCode Zen** — catalog syncs without credentials; the free models are usable until the
  per-IP daily quota is reached (`429 FreeUsageLimitError`, `retry-after` ~15 h). The quota is
  shared with the OpenCode CLI on the same machine.
- **Grok Build** — device login and `auth grok-import` both work; the Responses adapter is
  verified with a real tool call (`200`). The official CLI sends
  `x-grok-client-version`, `x-grok-client-identifier`, `x-grok-client-mode` and
  `x-grok-model-override`; all four are required by the subscription proxy.
- **GitHub Copilot** — the catalog syncs (36-46 models) with a raw GitHub token and
  `copilot-integration-id: copilot-developer-cli`, but **no chat completion has been
  verified**: the account used for testing returns `model_not_supported` on every model. The
  device-code login (`auth copilot`) is implemented and starts correctly, but the token exchange
  has **not** been completed against a live account, so the free "0x" models are untested.

Not yet verified:

- **CodeBuddy Code** — the `state` handshake is verified against the live endpoint
  (`POST /v2/plugin/auth/state?platform=CLI`, payload wrapped in `data`). The token polling step
  (`CODEBUDDY_TOKEN_URL`) is **untested**: no account was available to finish a login. The
  endpoints are community-documented, not published by Tencent, and are overridable by
  environment variable.
- **Antigravity** — verified end to end (HTTP 200 with a real tool call). The
  endpoint is POST-only and wraps the public generateContent shape in the Code
  Assist envelope `{"model": <bare id>, "project": "aicode-consumers",
  "request": {…}}`, with `toolConfig` instead of `tool_choice`; `models/…` is a
  404 and any project other than `aicode-consumers` is a 403 "no valid
  license". The license gate also reads the `user-agent`, so the CLI's is sent
  verbatim. The OAuth token comes from the CLI's keyring bundle
  (`ANTIGRAVITY_TOKEN_FILE`) and is refreshed with the CLI's public OAuth
  client when it expires; that client is configured through
  `ANTIGRAVITY_CLIENT_ID` / `ANTIGRAVITY_CLIENT_SECRET` and is never committed.
  Capacity is best-effort: a 503 "No capacity" is transient and a retry
  succeeds.
  The credential is accepted (no 401), only the route is unknown.

Still to come:

- an updater tied to GitHub releases;
- macOS/Windows service packaging (the Windows loopback control API is in place);
- the Antigravity free-tier quota (weekly, capacity permitting);
- finishing the Copilot and CodeBuddy logins against real accounts;
- more end-to-end tests and a real OpenAI OAuth validation.

## Architecture

```
Claude Code ── ANTHROPIC_BASE_URL ──▶ passerelle daemon
                                        ├─ native passthrough ──▶ api.anthropic.com
                                        ├─ OpenRouter ──────────▶ openrouter.ai/api/v1/messages
                                        ├─ OpenAI-compatible ───▶ Chat Completions
                                        ├─ ChatGPT OAuth ───────▶ chatgpt.com/backend-api/codex/responses
                                        └─ control socket ◀────── passerelle CLI / Tauri app
```

- `crates/passerelle-core`: config, proxy, providers, catalog, projection, settings merge, control socket.
- `crates/passerelle`: CLI + daemon.
- `app`: Tauri thin client; UI is static HTML/CSS/JS (no npm), with a custom title bar and a daemon/control-socket split.

## Install from source

On Linux or macOS, with Rust and the Tauri WebKit dependencies installed:

```sh
./dist/install.sh
```

It builds the daemon and the GUI, installs both in `~/.local/bin`, creates the
systemd user service on Linux, and wires Claude Code with a backup of
`~/.claude/settings.json`. macOS service packaging is still on the list.

## Development

Prerequisites on Linux: Rust stable, `webkit2gtk-4.1`, `gtk+-3.0`, `libsoup-3.0`.

```sh
cargo build
cargo test
```

Run the daemon on a dedicated config (useful for spikes; never touches `~/.claude`):

```sh
export PASSERELLE_CONFIG=/tmp/passerelle/config
export PASSERELLE_STATE=/tmp/passerelle/state
export PASSERELLE_CLAUDE_DIR=/tmp/passerelle/claude
target/debug/passerelle serve
```

In another terminal, add an OpenRouter host (the key is stored in the local vault):

```sh
target/debug/passerelle hosts add openrouter "OpenRouter perso" --api-key sk-or-...
```

Then project the free models into Claude Code and apply:

```sh
target/debug/passerelle picker preview
target/debug/passerelle picker apply
```

Route a tier to a model (for example Haiku → the free model):

```sh
target/debug/passerelle tiers set haiku or-1/deepseek/deepseek-v3.2:free
```

ChatGPT OAuth (experimental, Codex Responses adapter):

```sh
target/debug/passerelle hosts add openai "ChatGPT"
target/debug/passerelle auth openai --host-id <host-id>
```

Launch the GUI (it connects to the same control socket):

```sh
target/debug/passerelle-app
```

## Important

- Do **not** set `ANTHROPIC_AUTH_TOKEN` or `ANTHROPIC_API_KEY` if you want Claude Code to keep using
  its claude.ai login. Passerelle only sets `ANTHROPIC_BASE_URL` and the first-party/hint flags.
- The API keys of foreign providers are stored locally in `~/.local/state/passerelle/vault.json`
  (0600). OS keyring integration is planned.
- The default proxy listens on `127.0.0.1:8790`. Do not expose it on a public interface.
- Free models can train on prompts and are rate-limited; check the provider's terms.

## License

MIT.

## Model ranking

The repo also carries the `update-model-ranking` Claude Code skill and its data: a bilingual
(French/English) ranking of the models that can drive a coding agent in a CLI — OpenRouter catalogue with
tool calling and direct providers, official prices, free offers, subscription plans (models covered, use
allowed in a third-party CLI), the providers' official CLIs (free use, free plan), Artificial Analysis
scores (per reasoning effort) and agentic benchmarks (Terminal-Bench, SWE-bench, DeepSWE), merged into one
score detailed on hover. It is meant to feed Passerelle's provider and free-tier choices.

- `.claude/skills/update-model-ranking/`: the skill (`SKILL.md`, `references/`, `tools/` in Python 3
  without dependencies and Node, `config/` with manual decisions and the English translation memory,
  `template/` for the page, `reports/`; `work/` is scratch, gitignored).
- `data/state.json`: the persisted state (published datasets, raw sources, artifact documents, history).
- `.env`: secrets (gitignored), template in `.env.example`; `ARTIFICIAL_ANALYSIS_API_KEY` enables the
  Artificial Analysis API (without it, AA scores come from archived pages).

View the dashboard (standalone page, independent of claude.ai, rebuilt from `data/state.json` on every
request):

```sh
python3 -I .claude/skills/update-model-ranking/tools/serve.py                      # http://localhost:8730/
python3 -I .claude/skills/update-model-ranking/tools/serve.py --host 0.0.0.0       # local network, no auth
python3 -I .claude/skills/update-model-ranking/tools/serve.py --export ~/ranking   # static copy to host anywhere
```

Update it: start Claude Code in this repo and ask « mets à jour le classement » or "update the model
ranking"; the skill answers in the language of the request and runs collection, compilation, report,
state save (and the claude.ai artifact on request).
