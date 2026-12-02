# Hooks

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/hooks (reference) and https://code.claude.com/docs/en/hooks-guide (guide).

A hook is a handler (shell command, HTTP endpoint, MCP tool, LLM prompt, or agent) that Claude Code runs itself at a fixed point of the session. The harness runs hooks, not the model. Use a hook when the user says "every time X, do Y", "before/after X", "block X".

## Where hooks live

| Location | Scope |
| :- | :- |
| `~/.claude/settings.json` | All your projects, this machine only |
| `.claude/settings.json` | This project, committed to the repo |
| `.claude/settings.local.json` | This project, not committed |
| Managed policy settings | Whole organization, set by an admin |
| Plugin `hooks/hooks.json` | While the plugin is enabled |
| Skill frontmatter (`hooks:` key) | After the skill is invoked, until `/clear`, `/resume` or exit |
| Subagent frontmatter (`hooks:` key) | Only while that subagent runs (`Stop` becomes `SubagentStop`) |

Hooks from all levels are merged (added together), they do not replace each other. The same handler defined in two settings files runs once.

## JSON shape (three levels: event, matcher group, handlers)

```json
{
  "hooks": {
    "PostToolUse": [
      {
        "matcher": "Edit|Write",
        "hooks": [
          { "type": "command", "command": "f=$(jq -r '.tool_input.file_path') && npx prettier --write --ignore-unknown \"$f\"" }
        ]
      }
    ]
  }
}
```

The `"hooks"` key sits at the top level of the settings file, next to `"permissions"`, `"env"`, etc. In a plugin, `hooks/hooks.json` has the same `{"hooks": {...}}` shape plus an optional top-level `"description"`.

### Handler fields

Common to all types: `type` (required), `if` (one permission rule, e.g. `"Bash(git *)"`, `"Edit(*.ts)"`; only on tool events and `PreSkillShellCommand`), `timeout` (seconds), `statusMessage` (spinner text), `once` (skill frontmatter only).

| `type` | Extra fields |
| :- | :- |
| `"command"` | `command` (required), `args` (array: exec form, no shell), `async`, `asyncRewake`, `shell` (`"bash"` or `"powershell"`), `onFailure` (`"continue"` or `"block"`) |
| `"http"` | `url` (required, receives a POST with the JSON input), `headers`, `allowedEnvVars` (env vars allowed in header values), `onFailure` |
| `"mcp_tool"` | `server`, `tool` (required), `input` (supports `"${tool_input.file_path}"`), `onFailure` |
| `"prompt"` | `prompt` (required; `$ARGUMENTS` = input JSON), `model`, `continueOnBlock` |
| `"agent"` | same as prompt; spawns a verifier subagent with Read/Grep/Glob. Experimental |

Default timeouts: 600 s for command/http/mcp_tool, 30 s for prompt, 60 s for agent. Lowered to 30 s on `UserPromptSubmit`, `PreModelSwitch`, `PostModelSwitch`; 10 s on `MessageDisplay`. All `SessionEnd` hooks share a 1.5 s budget (raised up to 60 s if you set a longer `timeout`).

Exec form vs shell form: with `args`, `command` is spawned directly (no pipes, no `&&`, no quoting problems). Without `args`, the string runs through `sh -c` (Git Bash or PowerShell on Windows).

```json
{ "type": "command", "command": "node", "args": ["${CLAUDE_PLUGIN_ROOT}/scripts/format.js", "--fix"] }
```

### Path placeholders and environment

- `${CLAUDE_PROJECT_DIR}`: project root where the session started. It does NOT follow Claude into a worktree or after `cd`; read `cwd` from the input JSON for that.
- `${CLAUDE_PLUGIN_ROOT}`: the plugin's install directory.
- `${CLAUDE_PLUGIN_DATA}`: the plugin's persistent data directory (survives updates).
- These three are also exported as environment variables to the hook process.
- `CLAUDE_ENV_FILE` (SessionStart only): append `export VAR=value` lines to this file to set env vars for later Bash commands.
- There is no `$CLAUDE_MODEL`. `$CLAUDE_EFFORT` holds the effort level.

## Events

Matcher column: what the `matcher` string is compared to. "none" = matcher is silently ignored.

| Event | Fires | Matcher |
| :- | :- | :- |
| `SessionStart` | Session starts or resumes | `startup`, `resume`, `clear`, `compact`, `fork` |
| `Setup` | `--init-only`, or `--init`/`--maintenance` with `-p` | `init`, `maintenance` |
| `UserPromptSubmit` | Prompt submitted, before Claude sees it | none |
| `UserPromptExpansion` | A typed slash command expands into a prompt | command name |
| `PreSkillShellCommand` | Before a skill's injected shell command runs | `Bash`, `PowerShell` |
| `PreToolUse` | Before a tool call; can block it | tool name |
| `PermissionRequest` | A tool call needs a permission decision | tool name |
| `PermissionDenied` | Auto mode denied a tool call | tool name |
| `PostToolUse` | After a tool call succeeds | tool name |
| `PostToolUseFailure` | After a tool call fails | tool name |
| `PostToolBatch` | After a batch of parallel tool calls, before next model call | none |
| `Notification` | Claude Code sends a notification | `permission_prompt`, `idle_prompt`, `agent_needs_input`, ... |
| `MessageDisplay` | While assistant text is displayed (display only) | none |
| `SubagentStart` / `SubagentStop` | Subagent spawned / finished | agent type (`Explore`, `Plan`, custom name) |
| `TaskCreated` / `TaskCompleted` | Task created / marked completed | none |
| `Stop` | Claude finishes responding (not on user interrupt) | none |
| `StopFailure` | Turn ended by an API error | error type (`rate_limit`, `server_error`, ...) |
| `TeammateIdle` | Agent-team teammate about to go idle | none |
| `InstructionsLoaded` | A CLAUDE.md or `.claude/rules/*.md` file is loaded | load reason |
| `ConfigChange` | A config file changes during the session | `user_settings`, `project_settings`, `local_settings`, `policy_settings`, `skills` |
| `CwdChanged` | Working directory changes | none |
| `DirectoryAdded` | `/add-dir` adds a directory | `slash_command`, `register_repo_root` |
| `FileChanged` | A watched file changes | literal filenames, e.g. `.envrc\|.env` |
| `WorktreeCreate` / `WorktreeRemove` | Worktree created / removed (replaces default git behavior) | none |
| `PreCompact` / `PostCompact` | Before / after compaction | `manual`, `auto` |
| `PreModelSwitch` / `PostModelSwitch` | Before / after the session model changes | model name |
| `Elicitation` / `ElicitationResult` | MCP server asks the user for input / user answered | MCP server name |
| `SessionEnd` | Session ends | `clear`, `resume`, `logout`, `prompt_input_exit`, `other` |

### Matcher syntax

- `"*"`, `""` or no matcher: match everything.
- Only letters, digits, `_`, `-`, space, `,`, `|`: exact names. `"Edit|Write"` and `"Edit, Write"` both mean Edit or Write. Case-sensitive.
- Any other character: unanchored JavaScript regex. `"Edit.*"` also matches `NotebookEdit`; use `"^Edit$"` for exact.
- MCP tools are named `mcp__<server>__<tool>`. Use `"mcp__memory__.*"` (the `.*` is required; `"mcp__memory"` matches nothing). Plugin MCP tools are `mcp__plugin_<plugin>_<server>__<tool>`.
- A `Bash` matcher on `PreToolUse`/`PermissionRequest` also sees Monitor commands, but can only deny or ask for them; use `Bash|Monitor` to allow or rewrite them.

## Input (stdin JSON for command hooks, POST body for HTTP hooks)

Common fields: `session_id`, `prompt_id`, `transcript_path`, `cwd`, `scratchpad_dir`, `permission_mode` (`default`, `plan`, `acceptEdits`, `auto`, `dontAsk`, `bypassPermissions`), `effort` (`{"level": ...}`), `hook_event_name`, plus `agent_id`/`agent_type` inside subagents. Tool events add `tool_name`, `tool_input`, `tool_use_id`. Stop adds `stop_hook_active`, `last_assistant_message`, `background_tasks`, `session_crons`.

```json
{ "session_id": "abc123", "cwd": "/home/user/my-project", "permission_mode": "default",
  "hook_event_name": "PreToolUse", "tool_name": "Bash",
  "tool_input": { "command": "npm test", "description": "Run test suite" }, "tool_use_id": "toolu_01..." }
```

## Output: exit codes

- Exit 0: success. Stdout is parsed as JSON if it is exactly one JSON object; otherwise it is plain text. Plain stdout is added to Claude's context only on `UserPromptSubmit`, `UserPromptExpansion`, `SessionStart`, `PostModelSwitch` (and becomes compaction instructions on `PreCompact`).
- Exit 2: blocking error. Stderr is the reason. Blocks on: `PreToolUse` (tool call), `UserPromptSubmit` (prompt), `UserPromptExpansion`, `PreSkillShellCommand`, `Stop`/`SubagentStop` (keeps Claude working), `TeammateIdle`, `TaskCreated`, `TaskCompleted`, `ConfigChange` (except policy), `PostToolBatch`, `PreCompact`, `PreModelSwitch`, `Elicitation`, `ElicitationResult`. On `PostToolUse`/`PostToolUseFailure` stderr is shown to Claude (the tool already ran). `PermissionRequest` does NOT read exit 2; use the `decision` object.
- Any other exit code (including 1): non-blocking error. The action goes ahead. For a policy hook use `exit 2`, not `exit 1`.
- `WorktreeCreate`/`WorktreeRemove`: any non-zero exit fails the operation.

## Output: JSON fields (print on stdout, exit 0)

Universal: `continue` (false = stop Claude entirely), `stopReason` (shown when `continue` is false), `systemMessage` (warning shown to the user), `terminalSequence` (allowlisted OSC escape for desktop notifications/bell), `suppressOutput` (documented as "Has no effect").

Top-level `decision: "block"` + `reason`: `UserPromptSubmit`, `UserPromptExpansion`, `PostToolUse`, `PostToolUseFailure`, `PostToolBatch`, `Stop`, `SubagentStop`, `ConfigChange`, `PreCompact`, `TaskCreated`, `TaskCompleted`, `TeammateIdle`.

`hookSpecificOutput` (must include `hookEventName`):
- `PreToolUse`: `permissionDecision` = `"allow"` | `"deny"` | `"ask"` | `"defer"` (`defer` only with `-p`), `permissionDecisionReason`, `updatedInput` (replaces the whole input), `additionalContext`. Several hooks: `deny` > `defer` > `ask` > `allow`. Old top-level `decision: "approve"/"block"` is deprecated for PreToolUse.
- `PermissionRequest`: `decision: {"behavior": "allow"|"deny", "updatedInput", "updatedPermissions", "message", "interrupt"}`.
- `PostToolUse`: `additionalContext`, `updatedToolOutput`.
- `SessionStart`: `additionalContext`, `initialUserMessage` (`-p` only), `sessionTitle`, `watchPaths`, `reloadSkills`.
- `additionalContext` reaches Claude as a system reminder. Each string is capped at 10,000 characters (longer text is saved to a file and replaced by a path plus preview).

```json
{ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "deny",
  "permissionDecisionReason": "Database writes are not allowed" } }
```

Prompt/agent hooks: the model must answer `{"ok": true|false, "reason": "...", "impossible": false}`.

## Examples

Block `rm -rf` (`.claude/hooks/block-rm.sh`, `chmod +x` it; needs `jq`):

```json
{ "hooks": { "PreToolUse": [ { "matcher": "Bash", "hooks": [
  { "type": "command", "if": "Bash(rm *)", "command": "${CLAUDE_PROJECT_DIR}/.claude/hooks/block-rm.sh", "args": [] } ] } ] } }
```

```bash
#!/bin/bash
COMMAND=$(jq -r '.tool_input.command')
if echo "$COMMAND" | grep -q 'rm -rf'; then
  echo "Blocked: rm -rf is not allowed" >&2
  exit 2
fi
exit 0   # no decision: the normal permission flow applies
```

Desktop notification when Claude needs input (Linux):

```json
{ "hooks": { "Notification": [ { "matcher": "", "hooks": [
  { "type": "command", "command": "notify-send 'Claude Code' 'Claude Code needs your attention'" } ] } ] } }
```

Re-inject context after compaction:

```json
{ "hooks": { "SessionStart": [ { "matcher": "compact", "hooks": [
  { "type": "command", "command": "echo 'Reminder: use Bun, not npm. Run bun test before committing.'" } ] } ] } }
```

Keep Claude working until a check passes (Stop hook; exit early when `stop_hook_active` is true to avoid loops):

```bash
#!/bin/bash
INPUT=$(cat)
[ "$(echo "$INPUT" | jq -r '.stop_hook_active')" = "true" ] && exit 0
npm test >/dev/null 2>&1 || { echo "Tests fail. Fix them before finishing." >&2; exit 2; }
exit 0
```

## Menu, disabling, debugging

- `/hooks`: read-only browser of configured hooks, labeled by source. Edit the JSON files to change hooks.
- `"disableAllHooks": true` in settings turns hooks off (cannot disable managed hooks unless set in managed settings). For one run: `claude --settings '{"disableAllHooks": true}'`. There is no switch to disable one hook.
- Edits to settings files are picked up by a file watcher; restart the session if `/hooks` does not show them.
- Debug: `claude --debug` writes to `~/.claude/debug/<session-id>.txt` (not to the terminal), or `claude --debug-file /tmp/claude.log`. `/debug` turns logging on mid-session. `Ctrl+O` shows hook outcomes in the transcript view.
- Test a script by hand: `echo '{"tool_name":"Bash","tool_input":{"command":"ls"}}' | ./my-hook.sh; echo $?`

## Mods (plugins only)

A plugin's `hooks/hooks.json` can also hold a `"modules": ["./register.js"]` key. That makes the plugin a mod: JavaScript hooks that run inside Claude Code and can draw in its interface. See `mods.md`.

## Gotchas

- Hooks run with your full user permissions. Review every command.
- Interactive sessions hold back settings-file hooks until the workspace trust dialog is accepted. `-p` and SDK sessions treat the folder as trusted, so a repo's committed `.claude/settings.json` hooks run. For untrusted repos, use `--bare` or `--settings '{"disableAllHooks": true}'`.
- Exit 0 without output does NOT approve a tool call; it only means "no decision".
- A hook `"allow"` cannot bypass `deny` rules. A hook `"deny"` holds in every mode, even `bypassPermissions`.
- A timed-out or crashing `PreToolUse` hook does NOT block by default. Set `"onFailure": "block"` for policy hooks (v2.1.295+).
- `if` is best-effort for Bash; enforce hard rules with permission rules, not hooks.
- Put `permissionDecision` and `additionalContext` inside `hookSpecificOutput`; at top level they are silently ignored.
- Anything your shell profile prints before the JSON makes Claude Code read it as plain text, so the decision is ignored.
- `"matcher"` on an event with no matcher support is silently ignored. `"mcp__server"` without `__.*` matches nothing.
- Stop hooks that keep blocking are overridden after 8 consecutive continuations (`CLAUDE_CODE_STOP_HOOK_BLOCK_CAP`).
- `async: true` hooks cannot block; their output arrives on the next turn. In `-p`, still-running async hooks are killed at exit.
- `prompt` and `agent` hooks call the "background functionality" model by default, not the main model.
- Several `PreToolUse` hooks rewriting the same tool's `updatedInput` are not merged; the winner is not guaranteed.
- Hooks cannot run slash commands or call tools themselves; they only talk through exit codes, stdout/stderr, or HTTP responses.
- No `/dev/tty` for hooks: use `terminalSequence` or `systemMessage` to reach the user.
