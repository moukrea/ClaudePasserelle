# How Claude Passerelle works

For contributors. Facts about Claude Code and the providers come from observation and change with
their updates; [INTEGRATION-STATUS.md](INTEGRATION-STATUS.md) is the per-provider status table and
[TIERS-CONTRACT.md](TIERS-CONTRACT.md) the contract between the daemon and the GUI for tier rows.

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
- `app`: Tauri thin client; UI is static HTML/CSS/JS (no npm), with a custom title bar and a
  daemon/control-socket split.

Anthropic traffic keeps Claude Code's own claude.ai OAuth login and is forwarded byte for byte;
projected foreign models are routed through the same `ANTHROPIC_BASE_URL` endpoint. Claude Passerelle only
sets `ANTHROPIC_BASE_URL` and the first-party/hint flags in Claude Code's settings.

## Folders

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Config (`config.toml`, `hosts.toml`) | `~/.config/passerelle` | `~/Library/Application Support/ClaudePasserelle` | `%APPDATA%\ClaudePasserelle` |
| State (socket, usage, catalog cache, `vault.json`) | `~/.local/state/passerelle` | `~/Library/Application Support/ClaudePasserelle` | `%LOCALAPPDATA%\ClaudePasserelle` |
| Programs | `~/.local/bin` | `~/Applications/Claude Passerelle.app` (command linked from `~/.local/bin`) | `%LOCALAPPDATA%\Programs\ClaudePasserelle` |
| Service | systemd user unit `claude-passerelle.service` | LaunchAgent `io.github.moukrea.claudepasserelle` | `Run` entry starting `passerelle-app --service` |

- The API keys of foreign providers are stored in `vault.json` (0600). A CLI's own OAuth session
  stays where that CLI keeps it: Passerelle reads it (the platform store for Antigravity, a file
  for Codex, Grok and the Gemini CLI) when you ask it to adopt the sign-in, then refreshes and
  stores the resulting bundle in the vault. Reading the platform store is best-effort: a headless
  daemon may have no session bus, hence the token-file fallback.
- `CLAUDE_CONFIG_DIR` (or `PASSERELLE_CLAUDE_DIR`) selects the Claude Code settings directory;
  `PASSERELLE_CONFIG` and `PASSERELLE_STATE` move the two folders above.
- The proxy listens on `127.0.0.1:8790` by default. Do not expose it on a public interface.

## What is implemented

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
- Mistral Vibe adoption: `auth.mistral.import` reads the key the Vibe CLI already stores (keyring
  `ai.mistral.vibe` then legacy `vibe`, `MISTRAL_API_KEY`, `~/.vibe/.env`), else refreshes its OIDC
  bundle (keyring `ai.mistral.vibe.oidc` or `~/.vibe/oidc_tokens.json`; the client id comes from
  that bundle or the installed CLI, never from this repository). A Vibe-provisioned key is refused
  with `402 billing_api_budget_exhausted` unless the body carries
  `metadata.call_source = "vibe_code"` (observed on 2026-12-08 with Vibe 3.2.1); the
  OpenAI-compatible adapter adds it for hosts flagged `vibe`, and so does the provider probe.
  Verified end to end on Work (2026-12-09) through the keyring key: 31 models synced, and a
  `/v1/messages` call on the real proxy route answered 200 where the same key without the marker
  is `402`. A host added by hand with a Vibe-provisioned key is not flagged `vibe`, so its first
  calls are 402: "Session Mistral Vibe" in the row's menu adopts the CLI's key and flags it.
  The OIDC path (token store, refresh, workspace header) is written but untested: the test
  machine had no OIDC session, only an API key.
- Claude Code `/model` projection: a model is named `passerelle/<provider>/<model id>` (for example
  `passerelle/openrouter/openai/gpt-6-astra`) with `behavesAs`, `modelSettings` and a per-host
  policy (all / free only / selection); tier rows are `passerelle/tier/<tier>-<auto|handpicked>`;
  ids from older versions are still accepted;
- model ids keep routing after a projection change (provider policy, `latest_only`, catalog
  refresh) as long as the model is still in the catalog, so a session pinned to an old `/model`
  row does not fail with "model may not exist";
- tier rows (`Passerelle: <Tier> tier (auto|handpicked)`): Claude first while the quota lasts, then
  the ranked candidates at the effort of the request, with pauses on quota, rate limit and capacity
  errors (see [TIERS-CONTRACT.md](TIERS-CONTRACT.md));
- image input on text-only models: Claude Code replays earlier screenshots on every turn, so
  Claude Passerelle replaces image blocks with a visible note when the routed model has no vision
  capability (vision models receive the image unchanged); upstream 404s are reported as gateway
  errors instead of being translated by Claude Code into "the selected model may not exist";
- Haiku/Sonnet/Opus/Fable tier routing, including forced full model IDs and virtual response model names;
- context guard for mapped models;
- per-main-model internal profiles: an explicit `/model` choice is never remapped; when the main
  model is a non-Anthropic model served by Claude Passerelle, internal Haiku/Sonnet/Opus/Fable/Mythos
  requests follow that same model by default, and the GUI lets you override each tier; Anthropic
  main models keep the native fallback;
- safety toggle keeping the auto-mode classifier and permission checks on native Anthropic;
- OpenAI-compatible translation adapter (Chat Completions: OpenAI API key, Mistral, Ollama, custom);
- OpenAI ChatGPT OAuth (Codex PKCE and the `codex login` session in `~/.codex/auth.json`) with
  the Codex Responses adapter, streaming included;
- model compatibility probes (small tool call) from the Models page;
- usage journal (native + foreign, metadata only) and Usage dashboard;
- Tauri 2 shell with a static UI (hosts, models, tiers, `/model`, usage, settings, doctor);
- CLI daemon/control socket, installer and `install`/`doctor` path;
- free CLI tiers as hosts: OpenCode Zen and OpenCode Go (`open_code`, public catalog, per-IP daily
  free quota; the account sign-in is adopted from the OpenCode CLI),
  Grok Build (`grok`, device login or `auth grok-import` to adopt `~/.grok/auth.json`),
  Antigravity and the Gemini CLI (`antigravity`, `gemini_cli`, sharing the Google Code Assist
  adapter and adopting the CLI's own Google session), GitHub Copilot and CodeBuddy Code
  (`copilot`, `codebuddy`) behind the same host shape;
- per-host credential header (`auth_header`), so a provider that wants a raw key in `X-Api-Key`
  (CodeBuddy) works alongside bearer hosts;
- generic OAuth device-code flow (`oauth/device.rs`) shared by Copilot and Grok, with per-host
  refresh in the proxy;
- the Claude Code mod (`integrations/claude-code/`), embedded in the binary and installed on request
  (`passerelle mod install`).
- one host per account, each with its own plan (`Host.plan`); a plan with its own endpoint
  (`PLAN_ENDPOINTS` in `hosts/catalog.rs`: Z.ai GLM Coding Plan, Kimi, OpenCode Go, Alibaba,
  BytePlus, StepFun, Tencent, Xiaomi MiMo) moves the host there and back; an Anthropic API key is
  a `custom_anthropic` host on `api.anthropic.com` with `x-api-key`;
- native only (`routing.native_only`, control method `routing.native_only {on}`, the switch in
  the app's top bar): every host is set aside from routing, `/model` and the tiers while each
  keeps its own switch;
- self-update as in Claude Bascule (`update.rs`): the daemon reads GitHub's release list at start
  and every hour of wall-clock time while `app.check_updates` is on, and publishes
  `update {current, latest, available, notes, url, checked_at, error}` in its state;
  `update.check` checks on demand. Only the app applies an update (`apply_update`): it runs the
  install one-liner detached (its own `systemd-run --user` unit on Linux, a hidden breakaway
  process on Windows), output in `update.log`; the installer checks `SHA256SUMS`, replaces the
  binaries, restarts the service and opens the app again;
- the Claude Bascule integration (`bascule.rs`, `bascule.enabled`): a native `/v1/messages`
  answer that is a 429 with `anthropic-ratelimit-unified-status: rejected` (not
  `representative-claim = overage`) runs `bascule limit --source passerelle --claim <claim>
  --resets-at <unix s> --request-at-ms <request start>`, one at a time, in the background. Nothing
  identifies the account: Bascule knows the active one, and ignores a refusal that started before
  its last switch. The 429 goes back to Claude Code unchanged and is not replayed. On a switch the
  Claude quota read here is forgotten, so the tier rows try Claude again. `bascule.status` and
  the state's `bascule` give the setting, whether the command is found, and the last answer.

## Providers

Verified end to end against the live providers:

- **OpenCode Zen** — catalog syncs without credentials; the free models are usable until the
  per-IP daily quota is reached (`429 FreeUsageLimitError`, `retry-after` ~15 h). The quota is
  shared with the OpenCode CLI on the same machine.
- **Grok Build** — the device login works, and `auth grok-import` adopts the CLI's session: the
  import reads `~/.grok/auth.json` (its `expires_at` is RFC 3339 or a Unix timestamp), refreshes
  the access token, persists the rotated refresh token, and syncs the catalog. The Responses
  adapter is verified with a real tool call (`200`). The official CLI sends
  `x-grok-client-version`, `x-grok-client-identifier`, `x-grok-client-mode` and
  `x-grok-model-override`; all four are required by the subscription proxy. The test machine's
  CLI session had expired and its refresh token was rejected (`invalid_grant`), so the import
  now fails with that answer instead of pretending to work; a fresh `grok login` is needed to
  re-check it. Observed on Work (2026-12-09): on a free X plan the proxy answers `/models` with
  `403 {"error":"User does not have Grok Code CLI permission"}` while the `grok` CLI itself works,
  because it goes through its own agent-host; that 403 is classified `plan_no_api` and shown as
  "plan without API access" rather than as a refused credential. Grok Build 2.0.15 signs in
  through Cursor (`~/.grok/auth.json` holds one `cursor::session`, issuer `https://cursor.com`)
  and mints a per-request token inside its agent host: that session is refused here
  (`401 … x_xai_token_auth=none, upstream=Unauthenticated, reason=no auth context`), and the same
  token in `x-xai-token-auth` reads `=unknown`, so the agent-host path is not imitated. The CLI's
  xAI login (`grok login --oauth`, issuer `https://auth.x.ai`) is the token the proxy accepts
  (`auth_kind=bearer`, then the plan's entitlement applies), so `auth grok-import` adopts only
  that entry and says plainly when the CLI holds a Cursor session instead. Verified on
  2026-12-10.
- **OpenCode** — `auth opencode-import` (or the GUI's "OpenCode account") adopts the account the
  OpenCode CLI signed in with: the `credential` row of its SQLite store
  (`~/.local/share/opencode/opencode.db`, integration `opencode`), or `auth.json` on older
  builds. The CLI's device flow uses the public client `opencode-cli` on
  `https://opencode.ai/console`, and the same endpoint (`/auth/device/token`) refreshes the
  session, so no token endpoint is guessed. The account token bills Zen and Go; verified on
  2026-12-10 against Go: 37 models, `/chat/completions` 200 with `x-opencode-session` (Go refuses
  a request without that header, and an `x-org-id` header is not needed for inference). A plain
  API key typed into the CLI is adopted as the host's key instead.
- **Codex CLI** — `auth openai-import` (or the GUI's "Codex CLI session") adopts the ChatGPT
  session in `~/.codex/auth.json` when it can refresh it, and the PKCE login works too; the
  Responses adapter is verified end to end (2026-12-05), streaming included.
- **Antigravity** — verified end to end (HTTP 200 with a real tool call). The endpoint is
  POST-only and wraps the public generateContent shape in the Code Assist envelope
  `{"model": <bare id>, "project": "aicode-consumers", "request": {…}}`, with `toolConfig` instead
  of `tool_choice`; `models/…` is a 404 and any project other than `aicode-consumers` is a 403
  "no valid license". The license gate also reads the `user-agent`, so the CLI's is sent verbatim.
  The sign-in is adopted from the CLI's keyring entry (service `gemini`, user `antigravity`), with
  `ANTIGRAVITY_TOKEN_FILE` (default `~/.config/passerelle/antigravity.token`) as the fallback when
  the store is not readable, as on a headless daemon without a session bus. The bundle is
  refreshed with the CLI's public OAuth client when it expires. That client is a public
  installed-app credential (RFC 8252) shipped by Google in the CLI, embedded so a fresh install
  can refresh without setup, and overridable with `ANTIGRAVITY_CLIENT_ID` /
  `ANTIGRAVITY_CLIENT_SECRET`; no user token is committed. Capacity is
  best-effort: a 503 "No capacity" is transient and a retry succeeds. A quota refusal spells out
  its reset (`Resets in 67h53m28s`); the Test button reads that date, so the row shows the real
  end of the allowance. Import (`auth antigravity`, or the GUI's "Antigravity" way), refresh and
  both streaming and non-streaming `/v1/messages` were verified on 2026-12-05.
- **Gemini CLI** — the same Code Assist adapter on `cloudcode-pa.googleapis.com`
  (`HostKind::GeminiCli`). `auth gemini` (or the GUI's "Gemini CLI" way) reads the flat
  `~/.gemini/oauth_creds.json` bundle (`expiry_date` in milliseconds), refreshes it with the
  Gemini CLI's installed-app client (`GEMINI_CLIENT_ID` / `GEMINI_CLIENT_SECRET` override it),
  discovers the Code Assist project through `loadCodeAssist`, and stores the result. Not verified
  against a live account on 2026-12-05: the test machine has no Gemini CLI session. The
  missing-session path is verified, and reports the file it looked for.

Partly verified:

- **GitHub Copilot** — the catalog syncs (36-46 models) with a raw GitHub token and
  `copilot-integration-id: copilot-developer-cli`, but **no chat completion has been
  verified**: the account used for testing returns `model_not_supported` on every model. The
  device-code login (`auth copilot`) is implemented and starts correctly, but the token exchange
  has **not** been completed against a live account, so the free "0x" models are untested.
- **CodeBuddy Code** — the `state` handshake is verified against the live endpoint
  (`POST /v2/plugin/auth/state?platform=CLI`, payload wrapped in `data`). The token polling step
  (`CODEBUDDY_TOKEN_URL`) is **untested**: no account was available to finish a login. The
  endpoints are community-documented, not published by Tencent, and are overridable by
  environment variable.

## Still to come

- the Antigravity free-tier quota (weekly, capacity permitting);
- finishing the Copilot and CodeBuddy logins against real accounts;
- a live Gemini CLI session check and a fresh `grok login` import;
- more end-to-end tests.
