# Models, effort, thinking, context window, compaction, built-in tools

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/model-config, https://code.claude.com/docs/en/context-window, https://code.claude.com/docs/en/prompt-caching, https://code.claude.com/docs/en/tools-reference, https://code.claude.com/docs/en/env-vars, https://code.claude.com/docs/en/settings-reference

## Choose the model

Priority, highest first:

1. In the session: `/model sonnet` (or `/model` alone for the picker)
2. At launch: `claude --model opus`
3. Env var: `ANTHROPIC_MODEL=sonnet`
4. Settings: `"model": "opus"` in a settings file
5. Default for new sessions: env var `ANTHROPIC_DEFAULT_MODEL`

```json
{
  "permissions": { "allow": ["Bash(npm run lint)"] },
  "model": "opus"
}
```

Aliases:

| Alias | Meaning |
| - | - |
| `default` | Clear any override; use the account's default (not a real alias) |
| `sonnet` | Latest Sonnet (daily coding) |
| `opus` | Latest Opus (complex reasoning). `best` = same as `opus` |
| `haiku` | Fast, cheap Haiku |
| `fable` | Fable model, for the hardest long tasks (needs access) |
| `sonnet[1m]`, `opus[1m]` | 1M-token context variant (no effect on models that are 1M natively) |
| `opusplan` | Opus in plan mode, Sonnet for execution |

Pin versions with a full model name, e.g. `claude-opus-5-5`, or remap aliases with env vars:

| Env var | Remaps |
| - | - |
| `ANTHROPIC_DEFAULT_OPUS_MODEL` | `opus` (and `opusplan` in plan mode) |
| `ANTHROPIC_DEFAULT_SONNET_MODEL` | `sonnet` (and `opusplan` outside plan mode) |
| `ANTHROPIC_DEFAULT_HAIKU_MODEL` | `haiku` and background functions (replaces deprecated `ANTHROPIC_SMALL_FAST_MODEL`) |
| `ANTHROPIC_DEFAULT_FABLE_MODEL` | `fable` |
| `CLAUDE_CODE_SUBAGENT_MODEL` | Default model for subagents/teammates with no model set otherwise |

Add one extra row to the `/model` picker:

```bash
export ANTHROPIC_CUSTOM_MODEL_OPTION="my-gateway/claude-opus-5-5"
export ANTHROPIC_CUSTOM_MODEL_OPTION_NAME="Opus via Gateway"          # optional
export ANTHROPIC_CUSTOM_MODEL_OPTION_DESCRIPTION="Routed through proxy" # optional
```

The ID in `ANTHROPIC_CUSTOM_MODEL_OPTION` is not validated. `CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY=1` fills the picker from the gateway's `/v1/models`.

`--fallback-model sonnet,haiku` (or the `fallbackModel` setting) lists models to try when the main one is overloaded or unavailable.

## Effort

Levels: `low`, `medium`, `high`, `xhigh`, `max` (which ones exist depends on the model). Newest models default to `medium`; unsupported levels fall back to the highest supported one below.

| How | Example | Lasts |
| - | - | - |
| `/effort` slider or `/effort high` | `/effort high` | Saved per model (press `s` in the slider for this session only) |
| `/effort auto` | | Clears the saved level for the active model |
| `/effort status` | | Prints the current level |
| Flag | `claude --effort high` | This session |
| Env var | `CLAUDE_CODE_EFFORT_LEVEL=high` | Overrides everything else; `auto` or `unset` = send no effort |
| Settings | `"effortLevel": "high"` or per model in `modelSettings` | Persistent (`max` not accepted here) |
| Skill/subagent frontmatter | `effort: high` | While that skill/subagent runs |

- `max` is session-only unless set through `CLAUDE_CODE_EFFORT_LEVEL`.
- `ultracode` (`/effort ultracode`, `--effort ultracode`) is a Claude Code mode, not a level: Claude plans dynamic workflows for big tasks.
- `ultrathink` anywhere in a prompt asks for deeper reasoning on that one turn. "think", "think hard", "think more" are NOT keywords; they are plain text. Disable with `CLAUDE_CODE_DISABLE_ULTRATHINK=1`.

## Extended thinking

| Control | How |
| - | - |
| Toggle for this session | `Alt+T` (Linux/Windows), `Option+T` (macOS) |
| Global default | `/config` -> thinking mode (saved as `alwaysThinkingEnabled` in `~/.claude/settings.json`) |
| Disable by env var | `MAX_THINKING_TOKENS=0` |
| See thinking | `Ctrl+O` (transcript viewer) |

Thinking cannot be turned off on Opus 5.5, Sonnet 5.5, Haiku 5.5 or Fable models; lower the effort instead.

## Context window and compaction

- Recent models (Fable, Sonnet 5+, Haiku 5.5, Opus 4.7+) run with a 1M-token window by default. `CLAUDE_CODE_DISABLE_1M_CONTEXT=1` holds them to 200K.
- With a 1M model, auto-compaction happens near 400K tokens by default.
- `/context` shows what fills the window (add `all` for detail, including which CLAUDE.md files loaded).
- `/compact` summarizes the conversation now. `/compact focus on the auth bug fix` guides the summary.
- `/clear` starts an empty context (the old session stays resumable with `/resume`).
- `/rewind` -> "Summarize from here" / "Summarize up to here" compacts only part of the conversation.

Set when auto-compaction triggers (minimum 100K):

| Where | Example |
| - | - |
| Command (saved per model in user settings) | `/autocompact 500k`, `/autocompact auto` |
| Flag (one launch) | `claude --autocompact 500k` |
| Setting (all models) | `"autoCompactWindow": 200000` |
| Env var (wins over the others) | `CLAUDE_CODE_AUTO_COMPACT_WINDOW=200000` |

Turn auto-compaction off: `"autoCompactEnabled": false` in settings, or `DISABLE_AUTO_COMPACT=1` (manual `/compact` still works). `DISABLE_COMPACT=1` disables all compaction, including `/compact`.

What survives compaction: system prompt and output style; project-root CLAUDE.md and unscoped rules (re-read from disk); auto memory; skill descriptions; up to 5 recently modified files Claude read/edited; invoked skill bodies (5,000 tokens each, 25,000 total). Path-scoped rules and nested CLAUDE.md files are summarized away and reload only when Claude touches their files again. `SessionStart` hooks with matcher `compact` run after compaction.

## Prompt caching (why some turns are slow)

These cause one slow, uncached turn: switching model (`/model`, each `opusplan` plan-mode toggle), changing effort, turning on fast mode, adding/removing an MCP server, enabling/disabling a plugin, denying a whole tool, compacting, upgrading Claude Code.

These keep the cache: editing files, editing CLAUDE.md mid-session (the change is NOT seen until `/clear`, `/compact` or restart), changing permission mode, changing output style, invoking skills, rewinding.

Disable caching (debug only): `DISABLE_PROMPT_CACHING=1` (also `_HAIKU`, `_SONNET`, `_OPUS`, `_FABLE` variants).

## Running against a non-Anthropic or proxy endpoint

| Env var | What it does |
| - | - |
| `ANTHROPIC_BASE_URL` | Send API requests to this URL (proxy/gateway). It changes WHERE requests go, not which model name is requested |
| `ANTHROPIC_AUTH_TOKEN` | Value for the `Authorization` header (prefixed with `Bearer `) |
| `ANTHROPIC_API_KEY` | Sent as `X-Api-Key`. Overrides a logged-in subscription (always in `-p`; after one approval interactively) |
| `ANTHROPIC_CUSTOM_HEADERS` | Extra headers, `Name: Value`, newline-separated |
| `API_TIMEOUT_MS` | Time each request has to receive response headers (default 600000) |
| `CLAUDE_CODE_MAX_CONTEXT_TOKENS` | Real context window of a model Claude Code does not recognize, e.g. `128000` |
| `CLAUDE_CODE_AUTO_COMPACT_WINDOW` | Compact at this size, e.g. `200000` if the backend rejects bigger prompts |
| `CLAUDE_CODE_MAX_OUTPUT_TOKENS` | Max output tokens (unknown model IDs: default 32000, cap 128000) |
| `CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS` | Strip `anthropic-beta` headers and beta schema fields a proxy rejects |
| `ENABLE_TOOL_SEARCH` | `false` loads all MCP tools upfront instead of deferring them behind `ToolSearch` |
| `CLAUDE_CODE_ENABLE_TODO_TOOLS` | `1` gives the task tools to every model, including unrecognized IDs |
| `CLAUDE_CODE_SIMPLE_SYSTEM_PROMPT` | `1` shorter system prompt, `0` full prompt, on any model |
| `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` | No auto-update, telemetry, error reporting, release notes, etc. |
| `DISABLE_TELEMETRY`, `DISABLE_ERROR_REPORTING` | Opt out (any non-empty value, even `0`, opts out) |
| `DISABLE_AUTOUPDATER` | No background auto-update |
| `CLAUDE_CONFIG_DIR` | Use another config dir instead of `~/.claude` |

Env vars can also go in any `settings.json`:

```json
{
  "env": {
    "API_TIMEOUT_MS": "1200000",
    "CLAUDE_CODE_MAX_CONTEXT_TOKENS": "128000"
  }
}
```

## Built-in tools (exact names)

Use these names in permission rules, `--tools`, `--allowedTools`, hook matchers and subagent `tools:` fields.

| Tool | What it does |
| - | - |
| `Bash` | Run shell commands (default timeout 2 min, `BASH_DEFAULT_TIMEOUT_MS`; max 10 min, `BASH_MAX_TIMEOUT_MS`). Supports background runs |
| `Read` | Read a file |
| `Edit` | Targeted edit of a file |
| `Write` | Create or overwrite a file |
| `NotebookEdit` | Edit Jupyter notebook cells |
| `Glob` / `Grep` | File-name / content search. Absent by default on macOS, Linux, WSL (Claude uses `find`/`grep` through `Bash`) |
| `WebFetch` / `WebSearch` | Fetch a URL / web search |
| `Agent` | Spawn a subagent with its own context |
| `Skill` | Run a skill in the main conversation |
| `Monitor` | Run a background watcher and feed each output line back to Claude (default 5 min, max 30 min) |
| `TaskStop` | Stop a background task by ID |
| `AskUserQuestion` | Ask the user multiple-choice questions |
| `EnterPlanMode` / `ExitPlanMode` | Enter plan mode / present a plan for approval |
| `EnterWorktree` / `ExitWorktree` | Create/enter or leave a git worktree |
| `CronCreate` / `CronDelete` / `CronList` | Session-scoped scheduled prompts (`/loop`) |
| `ScheduleWakeup` | Reschedule a self-paced `/loop` |
| `TaskCreate` / `TaskGet` / `TaskList` / `TaskUpdate` | Task checklist (only on some models by default; `TodoWrite` with `CLAUDE_CODE_ENABLE_TASKS=0`) |
| `ToolSearch` | Load deferred tools (MCP tool search) |
| `ListMcpResourcesTool` / `ReadMcpResourceTool` | List / read MCP resources |
| `WaitForMcpServers` | Wait for MCP servers still connecting |
| `SendMessage` / `ListAgents` | Message other agents/sessions |
| `LSP` | Language-server code intelligence (with a code-intelligence plugin) |
| `PowerShell` | Native PowerShell (Windows, when enabled) |
| `Workflow` | Run a dynamic workflow of many subagents |
| `PushNotification` | Desktop / phone notification |

MCP tools are named `mcp__<server>__<tool>`.

## Gotchas

- `/model <name>` SAVES the model as your default for new sessions (writes `model` in user settings). For this session only, open `/model` and press `s`. `--model` and `ANTHROPIC_MODEL` affect only the launched session.
- `/model` also changes the model of subagents that inherit the main model.
- A mistyped `--model` / `ANTHROPIC_MODEL` / `model` value is not rejected at startup; the first request fails.
- An unrecognized model ID (typical behind a proxy) is assumed to have a 1M context window (since 2.1.323; 200K before). If the real model has less, set `CLAUDE_CODE_MAX_CONTEXT_TOKENS` or `CLAUDE_CODE_AUTO_COMPACT_WINDOW`, or prompts will overflow before compaction. Claude Code warns about such a model: until it is mapped (`behavesAs` on a `modelPicker` row, or `modelOverrides` for a provider id of a known model), auto-compact keeps the session within the window it assumes; `CLAUDE_CODE_DISABLE_UNKNOWN_MODEL_WINDOW_ENFORCEMENT=1` restores the older behaviour of waiting for the API to reject an oversized prompt (from the 2.1.334 binary's warning text). `behavesAs` copies only the target's context window (output limit and effort do not follow; effort is capped with `maxEffortLevel` in `modelSettings`), and every 5.x Claude model declares 1M: map a 200K model to a 200K Claude model such as `claude-opus-4-6`, a smaller one to `claude-haiku-4-5`.
- Unrecognized model IDs get no `TaskCreate`/`TodoWrite` tools by default; set `CLAUDE_CODE_ENABLE_TODO_TOOLS=1`.
- `CLAUDE_CODE_AUTO_COMPACT_WINDOW=200` means 200 tokens (rejected, minimum 100K), while `/autocompact 200` means 200,000.
- Editing CLAUDE.md mid-session does nothing until `/clear`, `/compact` or a restart.
- `DISABLE_TELEMETRY=0` still disables telemetry; unset it to re-enable.
- `ANTHROPIC_API_KEY` in the environment silently beats your subscription login in `-p` mode.
