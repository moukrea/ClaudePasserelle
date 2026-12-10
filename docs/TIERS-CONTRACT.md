# Tier rows: contract between the daemon and the GUI

Phase 2 of the tier plan. The daemon (crates/) owns every computation; the GUI
(app/ui) only displays what these methods return and sends edits back. Field
names are the JSON names; Rust types follow serde defaults (snake_case).

Times are unix milliseconds (`u64`). Efforts are Claude Code's ladder:
`max | xhigh | high | medium | low | minimal | none`. Tiers: `fable | opus |
sonnet | haiku`. Modes: `auto | handpicked`.

## 1. Data: `data/passerelle.json`

Written by the update-model-ranking skill (`tools/compile.py`), committed,
fetched daily by the daemon from
`https://raw.githubusercontent.com/moukrea/ClaudePasserelle/main/data/passerelle.json`
(ETag), cached in the state dir, with a copy bundled in the binary
(`include_str!`) for offline first runs.

```jsonc
{
  "version": 1,                       // bump on breaking change; the daemon ignores newer major versions
  "updated_at": "2026-12-02",
  "efforts": ["max","xhigh","high","medium","low","minimal","none"],
  "tiers": {                          // tier references, fixed rows (never "best Opus at this effort")
    "fable":  "claude-fable-52-anthropic",
    "opus":   "claude-opus-55-anthropic",
    "sonnet": "claude-sonnet-55-anthropic",
    "haiku":  "claude-haiku-55-anthropic"
  },
  "claude": {                          // native model id Claude Code uses for each tier
    "fable": "claude-fable-5-2", "opus": "claude-opus-5-5",
    "sonnet": "claude-sonnet-5-5", "haiku": "claude-haiku-5-5"
  },
  "models": [{
    "id": "glm-52-or",                // ranking row id
    "name": "GLM 5.2",
    "provider_key": "or",             // see provider map below
    "upstream": ["z-ai/glm-5.2:free"],  // id(s) this provider serves it under; [] when the research has none
                                      // (Copilot, some Alibaba/BytePlus rows): match on the normalised name then
    "perf_e": {"max": 52.1, "xhigh": 52.1, "high": 50.3, "medium": 47.0, "low": 40.2, "minimal": 40.2, "none": 38.0},
    "confidence": "high",             // high | medium | low
    "access": "free",                 // free | free_quota | paid
    "price_mixed": 0.0,               // $/M tokens, (3*in + out)/4; paid twin's price on free rows
    "price_in": 0.0, "price_out": 0.0,
    "context": 202752,                // or null
    "via_cli": null                   // CLI key when only usable through that CLI
  }],
  "plans": [{
    "provider_key": "copilot", "plan": "Pro", "plan_en": "Pro",
    "price": "10 $/mois", "price_en": "$10/month",
    "covers": "all",                  // "all" or a list of model ids
    "cli_ok": "yes",                  // yes | partial | no | unknown
    "cli": null                       // CLI key when the plan is used through that CLI
  }],
  "clis": [{ "key": "opencode", "name": "OpenCode", "provider_key": "oc", "free_plan": null, "free_cli_only": true }],
  "cache": [{                          // config/cache.json of the skill, one row per provider, optional model override
    "provider_key": "anthropic", "model": "*",   // or a glob on the lowercased, hyphenated display name
                                                 // ("gemini-4*"); the longest matching pattern wins
    "via": "api",                     // or a CLI / plan channel key when the row is about one
    "mode": "explicit",               // explicit | automatic | none | unknown | pass_through
                                      // (pass_through: a gateway such as OpenRouter; use the row of the
                                      // provider that serves the model upstream)
    "ttl_s": 300,                     // idle lifetime; null when unknown
    "ttl_max_s": 3600,                // longest TTL the caller can ask for, or null
    "effort_breaks": false,           // does changing effort lose the cache?
    "model_scope": "model",           // model | provider (cache survives a model switch at this provider)
    "min_tokens": 1024,
    "discount": 0.1,                  // cached input price / normal input price, or null
    "notes_fr": "…", "notes_en": "…",
    "source": "https://…", "checked": "2026-12-02"
  }]
}
```

Provider map (`provider_key` → Claude Passerelle host kind): `or` → `open_router`,
`oc` → `open_code`, `copilot` → `copilot`, `xai` → `grok`, `openai` →
`chat_gpt` or `open_ai`, `mistral` → `mistral`, `google` → `antigravity`,
`anthropic` → native. Others match a `custom` host only through a manual rule.
The daemon owns this map.

`plans[].covers` is `"all"`, or a list of ranking row ids, so a plan covers a
model whose `id` is in that list. `access` is declared per provider, not per
line: a model reached through an owned plan always reports `"plan"`, whatever
the export says about it.

Keys are the catalog key `host_id/upstream_id` everywhere in this document
(`overrides`, `handpicked`, `candidates[].key`, `usage`, `pauses`, `pins`), so
one spelling means one model. `key` is never a host kind.

## 2. Config: `[tier_rows]` in config.toml

```rust
pub struct TierRowsSettings {
    pub enabled: bool,                       // default true
    pub claude_first: bool,                  // default true: native tier model while quota lasts
    pub auto: TierSet<bool>,                 // which (auto) rows exist; default all true
    pub policy: TierSet<Policy>,             // default best_score for every tier
    pub dir: TierSet<SortDir>,               // default desc (best first)
    pub priority: TierSet<Vec<AccessGroup>>, // kinds of access served first, in order; default none
    pub handpicked: TierSet<Vec<String>>,    // ModelRef keys ("host_id/upstream_id"); empty = no row
    pub disabled: TierSet<Vec<String>>,      // keys switched off in that tier's (auto) list
    pub allow_partial_plans: bool,           // default false: cli_ok = partial excluded from auto
}
pub struct TierSet<T> { pub fable: T, pub opus: T, pub sonnet: T, pub haiku: T }
pub enum Policy { BestScore, Value }      // "best_score" | "value"; "free_first" reads as best_score
pub enum SortDir { Desc, Asc }            // "desc" | "asc"
pub enum AccessGroup { Plan, Api, Free }  // "plan" | "api" | "free"
// The priority groups come first, in their order; the rest follow, mixed. The
// measure (score, or score per dollar with free and plan models priceless) then
// orders each group in `dir`. [free, plan, api] is what free_first was.

pub struct OwnedPlan { pub provider_key: String, pub plan: String }
// Host.plan: Option<String>  (the subscription of that account, as the export names it)
// Settings.plans: Vec<OwnedPlan>  (plans declared per provider before 0.2; still read.
// Setting a plan on a host drops the provider-wide one.) OAuth hosts imply theirs.
```

`PickerProjection::default()` changes to `mode = Manual`, `include_free =
false` (no individual rows by default). Migration: an existing config file
keeps its `[picker]` block verbatim, so nobody loses rows already in `/model`;
only a config created from scratch gets the new default.

`TierRowsSettings` also carries what the router needs to keep three readings
of effort from drifting apart:

```rust
pub default_effort: Effort,   // "high" when a request names none, like the
                              // Antigravity client; one value for both modes
```

## 3. Control methods

Every method answers `{ "id", "ok": true, "result": … }` or
`{ "id", "ok": false, "error": "…" }` on the control socket, like the ones
already there. The bodies below are the `result` value.

### `ranking.status` → `RankingStatus`
```jsonc
{ "source": "remote" | "cache" | "bundled", "updated_at": "2026-12-02", "fetched_at": 1796240000000,
  "models": 644, "matched": 212,          // ranking rows matched to a catalog model of an enabled host
  "error": null }                          // last fetch error, if any
```
### `ranking.refresh` → `RankingStatus`
Fetches now, ignoring the daily schedule.

### `plans.get` → `{ "owned": [OwnedPlan], "implied": [OwnedPlan], "available": [Plan] }`
`implied`: plans an OAuth host proves (Copilot, ChatGPT, Grok). `available`: the
export's plans, for the GUI's picker.
`owned` includes every enabled host's `plan`.
### `plans.set { "owned": [OwnedPlan] }` → same as `plans.get`
### `hosts.update { "id", "plan": "OpenCode Go" | null, … }`
Sets or clears the account's subscription (`hosts.add` takes `plan` too, set
before the first sync). A plan served at its own address
(`hosts::catalog::PLAN_ENDPOINTS`: GLM Coding Plan, Kimi Code, Alibaba Token
and Coding Plans, Step Plan, ModelArk Coding Plan, TokenHub Token Plan, MiMo
Token Plan, OpenCode Go) moves the account there, and clearing it moves the
account back; an address the person typed is kept. Plans in `providers.status`
and `plans.get` carry that `base_url` and the `key_url` of the plan's own key.

### `tiers.config.get` → `TierRowsSettings`
### `tiers.config.set { "config": TierRowsSettings }` → `TierRowsSettings`
Saves, rebuilds the projection and applies it to Claude Code's settings
(like `picker.apply`).

### `tiers.candidates { "tier", "mode", "effort" }` → `TierCandidates`
The router's live order for that row at that effort. The GUI never reorders it.
```jsonc
{
  "tier": "opus", "mode": "auto", "effort": "high", "policy": "best_score", "dir": "desc", "priority": [],
  "band": { "ref": "claude-opus-55-anthropic", "ref_score": 51.8, "low": 46.6, "high": 56.8 },
  // The native entry is `null` when claude_first is off, so the GUI cannot
  // show "Claude first" for a row that will never try it.
  "claude": { "model": "claude-opus-5-5", "available": false, "paused_until": 1796250000000,
              "reason": "quota_allowance" } | null,
  "candidates": [{
    "key": "openrouter/z-ai/glm-5.2:free", "host_id": "openrouter", "host_label": "OpenRouter",
    "label": "GLM 5.2", "ranking_id": "glm-52-or",
    "score": 50.3, "confidence": "high",
    "in_band": true,                       // false = filled from below (fewer than 3 in band)
    "access": "free" | "free_quota" | "plan" | "paid",
    "plan": { "provider_key": "copilot", "plan": "Pro" },   // when access = plan
    "price_mixed": 0.0, "context": 202752,
    "available": true, "paused_until": null, "reason": null,
    "disabled": false,                     // switched off in this tier: listed, never tried
    "pinned_sessions": 1,
    "cache": { "mode": "automatic", "ttl_s": 300, "effort_breaks": false, "model_scope": "model" }
  }],
  "excluded": [{ "ranking_id": "kimi-k3-moonshot", "label": "Kimi K3", "key": null, "reason": "no_host" }]
}
```
`excluded[].key` is the catalog key when the model exists in a catalog but has
no usable host, `null` when no catalog model matched at all.

`reason` values: `quota_allowance`, `quota_credits`, `rate_limited`,
`overloaded`, `auth_failed`, `host_disabled`, `host_blocked`, `no_key`,
`no_host`, `plan_forbids_cli`, `plan_not_owned`, `no_tools`,
`context_too_small`, `cli_required`, `unmatched`, `disabled`.

The GUI lists switched-off models in place (`disabled: true`) so they can be
switched back on; the router leaves them out of the `(auto)` row. A
handpicked list ignores `disabled`: it is the person's own choice.

### `tiers.models { "effort" }` → `[TierModel]`
Every reachable catalog model with its ranking data at that effort, for the
handpicked editor and the Models page:
```jsonc
[{ "key": "...", "host_id": "...", "label": "...", "ranking_id": "glm-52-or" | null,
   "score": 50.3 | null, "tier": "opus" | null,   // band it falls in at this effort
   "access": "free", "price_mixed": 0.0, "context": 202752, "tools": true }]
```

### `quota.status` → `QuotaStatus`
```jsonc
{
  "anthropic": {
    "status": "allowed" | "allowed_warning" | "rejected" | null,  // null = never observed
    "claim": "five_hour" | "seven_day" | null,
    "resets_at": 1796250000000,
    "five_hour": { "utilization": 0.82, "resets_at": 1796250000000 },
    "seven_day": { "utilization": 0.41, "resets_at": 1796600000000 },
    "overage": { "status": "...", "utilization": 0.0, "resets_at": null } | null,
    "observed_at": 1796240000000
  },
  "pauses": [{ "key": "openrouter/z-ai/glm-5.2:free", "host_id": "openrouter",
               "until": 1796290000000, "reason": "quota_allowance",
               "since": 1796240000000, "last_error": "429 free-models-per-day" }]
}
```
### `quota.clear { "key": null | "anthropic" | "<candidate key>" }` → `QuotaStatus`
Lifts one candidate pause, or every pause plus the Anthropic rejection when
`key` is null, so the next request tries everything again. A key of
`"anthropic"` clears only the quota observation, for a "try Claude again now".

### `providers.status` → `[ProviderStatus]`
Claude Code first (`id: "claude-code"`, its switch is `claude_first`, with
`quota` and its tier `models`), then every host:
```jsonc
{ "id": "openrouter-1a2b3c4d", "kind": "openrouter", "label": "OpenRouter", "enabled": true,
  "provider_key": "or", "plan": "OpenCode Go" | null,
  "plans": [{ "plan", "plan_en", "price", "price_en", "cli_ok" }],   // that provider's, free ones included
  "auth": "vault", "has_key": true, "models": 436, "free_models": 13, "last_sync": "…",
  "state": "ok" | "off" | "needs_key" | "auth" | "limited" | "busy" | "plan_no_api",
  "vibe": false,                  // the account came from the Mistral Vibe CLI
  "sync_failure": { "code": "plan_no_api", "message": "…" } | null,
  "reason": "quota_credits" | null, "until": 1796250000000 | null,
  "reset_known": false,          // false: a guessed pause, retried at `until`
  "paused_models": 2, "last_error": "HTTP 429 · Free usage limit reached." | null,  // words, not JSON
  "credits": { "currency": "USD", "usage": 0.78, "limit": null, "remaining": null,
               "free_tier": false } | null }   // OpenRouter only, cached 5 min
```
`limited` = a quota or credits pause, `busy` = rate limits or overload on some
models, `auth` = a refused credential (retried every 15 min), `plan_no_api` =
the provider refused the account on its plan (xAI answers a free X plan with
403 "User does not have Grok Code CLI permission"): the row keeps the provider's
words in `last_error`, and a successful sync clears the state. A guessed pause
(no `retry-after`, no quota reset) doubles each time the model is refused
again within the hour, up to 6 h, and starts over once it answers.

### `providers.probe { "id" }` → probe result `+ { "model" }`
Sends a tiny request to one model of the host (a free one with tools first);
when it answers, the host's pauses go. For `claude-code` it clears the
Anthropic quota observation and pause: the next request tries Claude.

### `models.ranked { "effort" }` → `{ "effort", "models": [RankedEntry] }`
The ranking best first at that effort, one entry per model name, then the
catalog models it does not know (`unranked: true`):
```jsonc
{ "name": "GLM 5.2", "score": 50.3, "tier": "opus" | null, "confidence": "high",
  "access": ["free", "paid"], "price_mixed": 0.0, "context": 202752,
  "offers": [{ "key": "openrouter-1/z-ai/glm-5.2:free", "host_id": "…", "host_label": "OpenRouter",
               "free": true, "tools": true, "in_picker": false }] }
```
`offers` holds only enabled hosts. `in_picker` is what `/model` shows now,
tier rows aside.

### `picker.pick { "key", "on" }` → `picker.apply` result
Puts one model in `/model` or takes it out. `/model` is the tier rows plus
these picks: the first call turns an older picker policy (`providers`,
`include_free`, …) into picks of what it showed, so nothing disappears.

### `sessions.pins` → `[Pin]`
```jsonc
[{ "session": "…", "row": "passerelle/tier/opus-auto", "tier": "opus", "mode": "auto",
   "key": "openrouter/z-ai/glm-5.2:free" | "native", "effort": "high",
   "since": 1796240000000, "last_used": 1796241000000 }]
```

Pins are memory-only and die with the daemon or when the pinned candidate's
cache `ttl_s` has elapsed since `last_used`; `key` may be `"native"`. A pin is
advisory: the router drops it as soon as the candidate is paused or absent.

### Usage records (`usage.records`) gain
`row` (tier row alias or null), `effort`, `fallback_from` (key of the
candidate that failed before this one, or null), `quota_status` (Anthropic
status seen on a native response).

## 4. Rows in /model

Alias `passerelle/tier/<tier>-<mode>`, label `Passerelle: <Tier> tier
(<mode>)` (labels stay English: they are Claude Code UI). An `(auto)` row
exists when `enabled && auto.<tier>`; a `(handpicked)` row when
`enabled && !handpicked.<tier>.is_empty()`. Individual model rows come only
from picker overrides.

Individual models are `passerelle/<provider>/<model id>` (provider = the host
id without its 8-hex suffix; a second host of the same provider keeps its full
id). Claude Code 2.1.335 shows such ids in the picker and sends them with
thinking, effort and its betas; only the Anthropic server tool `advisor` is
left out, which no foreign host could run. The ids before 0.2
(`passerelle/claude-<hex>`, `passerelle/claude-tier-<tier>-<mode>`) still
route, and a saved default model or profile under one is renamed.
`classify_tier` reads `opus` out of `tier/opus-auto`, which keeps internal
requests of a tier row on their own tier. `behavesAs` is computed from the candidates that the picker would keep
(`require_tools`, `min_context`), picking the smallest context window of the
first five; `maxEffortLevel` is `max`.

## 5. Events the GUI polls

The GUI polls `state` every few seconds as today. `state` gains
`tier_rows: { enabled, rows: [alias], ranking: RankingStatus, quota:
{ status, resets_at } }` so the overview needs no extra call.

## 6. Errors the router classifies

One table, used by both sides to agree on what a pause means. `retry-after` is
read first; a value above 10 minutes counts as `quota_allowance` even on a 429,
which is how OpenRouter and Mistral report a spent free tier.

| Signal | Reason | Pause |
|---|---|---|
| 402, `insufficient_quota`, `FreeUsageLimitError` | `quota_credits` / `quota_allowance` | until `retry-after`, else 1 h |
| 429 with `retry-after` ≤ 600 s | `rate_limited` | `retry-after` |
| 429 with `retry-after` > 600 s | `quota_allowance` | `retry-after` |
| 429 without `retry-after` | `rate_limited` | 60 s |
| 503, 529, `MODEL_CAPACITY_EXHAUSTED` | `overloaded` | 60 s |
| 401, 403 | `auth_failed` | none, the host is flagged instead |
| 400 | none: the error goes back to Claude Code untouched | — |

A native `anthropic-ratelimit-unified-status: rejected` pauses the Claude
entry until its `-reset`, with `quota_credits` when `-overage-status` is also
present and `quota_allowance` otherwise. A candidate is tried again when its
pause ends, without any user action.
