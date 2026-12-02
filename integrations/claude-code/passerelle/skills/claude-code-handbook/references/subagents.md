# Subagents

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/sub-agents

A subagent is a helper that Claude starts with the `Agent` tool (renamed from `Task` in 2.1.63; `Task(...)` still works as an alias).
Each subagent has:
- its own fresh context window (it does NOT see your conversation, only the task message Claude writes),
- its own system prompt (the agent file body, plus environment details; NOT the Claude Code system prompt),
- its own tool set, model, and permission mode,
- and it returns only a final summary to the main conversation.

Use one to keep noisy work (searches, logs, big files) out of the main context, or to run work in parallel.

## Built-in subagents

| Name | Model | Tools | Used for |
| - | - | - | - |
| `Explore` | parent's model (see docs for Fable cases) | Bash, MCP, read tools; no Edit/Write/NotebookEdit | Searching and understanding a codebase. Thoroughness: quick / medium / very thorough |
| `Plan` | inherits parent | same as Explore | Research during plan mode |
| `general-purpose` | parent's model | every tool available to subagents | Multi-step tasks that explore and change code |
| `claude` | follows model order | every tool available to subagents | Catch-all; default agent for background sessions |
| `statusline-setup` | Sonnet | | `/statusline` |
| `claude-code-guide` | Haiku | | Questions about Claude Code |
| `web-fetch` | Haiku (or caller's model) | | Reading web pages, in sessions that use it |

Explore and Plan start without CLAUDE.md files and without the git status snapshot.
A user or project subagent named `Explore` overrides the built-in one.
Turn off Explore and Plan only: `CLAUDE_CODE_DISABLE_EXPLORE_PLAN_AGENTS=1`.
Remove all built-ins in `-p` / SDK: `CLAUDE_AGENT_SDK_DISABLE_BUILTIN_AGENTS=1`.

## Where subagent files live (priority order)

| Priority | Location | Scope |
| - | - | - |
| 1 (highest) | `.claude/agents/` inside the managed settings directory | Organization |
| 2 | `--agents '<json>'` CLI flag | This session only |
| 3 | `.claude/agents/` (walked up from the working directory to the repo root) | This project |
| 4 | `~/.claude/agents/` | All your projects |
| 5 (lowest) | `agents/` in an enabled plugin | Where the plugin is enabled |

Same `name` in two places: the higher priority wins. Directories are scanned recursively; subfolders do not change the name
(except in plugins: `agents/review/security.md` in plugin `my-plugin` becomes `my-plugin:review:security`).
Claude Code watches `.claude/agents/` and `~/.claude/agents/`: new or edited files apply within seconds, no restart.

## A complete subagent file

File `.claude/agents/code-reviewer.md`:

```markdown
---
name: code-reviewer
description: Expert code reviewer. Use proactively after code changes to check quality and security.
tools: Read, Grep, Glob, Bash
model: sonnet
permissionMode: default
maxTurns: 30
memory: project
color: blue
hooks:
  PreToolUse:
    - matcher: "Bash"
      hooks:
        - type: command
          command: "./scripts/validate-command.sh"
---

You are a senior code reviewer. When invoked:
1. Run git diff to see recent changes.
2. Review the changed files.
3. Report issues by priority: critical, warnings, suggestions. Include fixes.
```

The body after the closing `---` is the subagent's system prompt. Only `name` and `description` are required.

## Frontmatter fields

Field names are camelCase and must match exactly; an unknown field is silently ignored.

| Field | Values / meaning |
| - | - |
| `name` | Required. Unique id, max 256 chars, no `:`, must not start with `-`. Filename does not matter. |
| `description` | Required. When Claude should delegate. Claude picks subagents from this text. |
| `tools` | Allowlist, as `Read, Grep, Bash` or a YAML list. Omitted = inherit all tools available to subagents. `mcp__github__*` = all tools of one server. |
| `disallowedTools` | Denylist, same format. Applied before `tools`. `mcp__*` removes every MCP tool. |
| `model` | `sonnet`, `opus`, `haiku`, `fable`, a full model ID (for example `claude-opus-5-5`), or `inherit`. |
| `permissionMode` | `default` (alias `manual`), `acceptEdits`, `auto`, `dontAsk`, `bypassPermissions`, `plan`. |
| `maxTurns` | Max agentic turns; output is marked partial and the subagent can be resumed. |
| `autoCompactWindow` | Lower auto-compact window, token count of 100000 or more. |
| `skills` | List of skill names whose full content is preloaded at start (first 32). |
| `mcpServers` | List of server names already configured, or inline server definitions (same schema as `.mcp.json`). |
| `hooks` | Hooks active only while this subagent runs (`Stop` becomes `SubagentStop`). |
| `memory` | `user`, `project` or `local`: a persistent memory directory (see below). |
| `background` | `true` = stay in the background even when Claude asks to wait. |
| `omitClaudeMd` | `true` = start without user/project/local CLAUDE.md files. |
| `effort` | `low`, `medium`, `high`, `xhigh`, `max` (depends on the model). |
| `isolation` | `worktree` = run in a temporary git worktree (branches from the default branch, not your HEAD). |
| `color` | `red`, `blue`, `green`, `yellow`, `purple`, `orange`, `pink`, `cyan`. |
| `initialPrompt` | First user turn, only when the agent is the main session (`--agent`). |
| `experimental` | Map; only key `cacheTtl: 5m` or `1h`. |

Plugin subagents ignore `hooks`, `mcpServers` and `permissionMode` (security). Copy the file to `.claude/agents/` if you need them.

Memory directories: `user` → `~/.claude/agent-memory/<agent-name>/`; `project` → `.claude/agent-memory/<agent-name>/`;
`local` → `.claude/agent-memory-local/<agent-name>/`. The first 200 lines / 25 KB of `MEMORY.md` there is put in the
subagent's prompt, and Read, Write, Edit are added to its tools. No effect if auto memory is turned off.

## Model choice order

1. The `model` parameter Claude passes on the Agent call (alias only).
2. The `model` field in the definition (including `inherit`).
3. `CLAUDE_CODE_SUBAGENT_MODEL` environment variable.
4. The main conversation's model (or the spawning subagent's model, for a nested subagent).

## Session-only subagents: `--agents`

```bash
claude --agents '{
  "code-reviewer": {
    "description": "Expert code reviewer. Use proactively after code changes.",
    "prompt": "You are a senior code reviewer. Focus on code quality, security, and best practices.",
    "tools": ["Read", "Grep", "Glob", "Bash"],
    "model": "sonnet"
  },
  "debugger": {
    "description": "Debugging specialist for errors and test failures.",
    "prompt": "You are an expert debugger. Analyze errors, identify root causes, and provide fixes."
  }
}'
```

Each key is the agent name. `prompt` replaces the markdown body. Other keys are the frontmatter fields above (`color`, `experimental` are ignored).
In `-p` mode `--agents` also accepts a path to a JSON file: `claude -p --agents ./agents.json "Review my changes"`.

## How to use subagents

- Automatic: Claude reads every subagent's `description` and delegates when it fits. Write "use proactively" in the description to encourage it.
- By name in plain words: `Use the code-reviewer subagent to look at my recent changes`.
- @-mention: type `@` and pick, which inserts `@"code-reviewer (agent)"`. Or type `@agent-code-reviewer`; plugin agents `@agent-my-plugin:code-reviewer`.
- Whole session as that agent: `claude --agent code-reviewer`. Its prompt replaces the default system prompt. CLAUDE.md still loads.
  Project default: `{ "agent": "code-reviewer" }` in `.claude/settings.json` (the flag wins over the setting).
- Create or edit: ask Claude to write the file, or write it yourself. In 2.1.334 `/agents` only prints a reminder to do that
  (the old interactive wizard was in 2.1.197 and earlier).

## Foreground, background, forks

- Foreground: blocks the main conversation until done; permission prompts come to you.
- Background: runs while you keep working; its permission prompts show in the main session, naming the subagent.
  Results arrive later as a completion notification.
- Default: a subagent Claude spawns from the main conversation starts in the background (except `web-fetch`).
- Fork mode is on by default (v2.1.302+). A fork is a subagent that inherits the whole conversation, system prompt, tools and model.
  Start one yourself: `/subtask draft unit tests for the parser changes so far`.
  Stop Claude starting forks: deny `"Agent(fork)"`. Turn fork mode off: env `CLAUDE_CODE_FORK_SUBAGENT=0` (then Claude can wait for subagents).
- `Ctrl+B` moves a running foreground task to the background. `/tasks` lists running and recent subagents.
- Background subagents have a reduced built-in tool set (they keep MCP tools, Read, Grep, Glob, Bash, Edit, Write, WebFetch, Skill, Monitor, and a few more).

## Resuming, nesting, limits

- Each Agent call is a new instance. To continue one, ask Claude to continue it; Claude uses `SendMessage` with the agent ID or name.
  Explore and Plan may finish without an ID; use `general-purpose` or a custom agent for work you will continue.
- Transcripts: `~/.claude/projects/{project}/{sessionId}/subagents/agent-{agentId}.jsonl`, deleted after `cleanupPeriodDays` (30 by default).
- Nesting: subagents can spawn subagents up to 3 layers below the main conversation. Change with `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH` (`1` = no nesting).
- Concurrency: at least 20 subagents at once by default; `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` changes it.
- Worktree isolation: `isolation: worktree` gives an isolated repo copy; Claude Code can remove it if the subagent made no changes,
  and blocks commands that try to reach the main checkout.

## Restricting subagents

```json
{ "permissions": { "deny": ["Agent(Explore)", "Agent(my-custom-agent)"] } }
```
Or `claude --disallowedTools "Agent(Explore)"`. Deny `Agent` entirely to stop all delegation.
In an agent run with `claude --agent`, `tools: Agent(worker, researcher), Read, Bash` limits which types it may spawn
(inside a normal subagent definition the list in parentheses is ignored).

## Gotchas

- A subagent does not see your chat history. Everything it needs must be in the task message (or in `skills` / its prompt).
- Subagents never get `AskUserQuestion`, `EnterPlanMode`, `ExitPlanMode` (unless `permissionMode: plan`), `ScheduleWakeup`, `Workflow`.
- `disallowedTools: Bash(git push *)` removes the WHOLE Bash tool. To block one command, add a deny rule in settings `permissions.deny`.
- If the main conversation is in `bypassPermissions`, `acceptEdits` or `auto`, the subagent's `permissionMode` is ignored. In `plan` it stays in plan.
- A misspelled `tools` list that resolves to nothing makes the subagent fail to launch.
- Files with no `name`, no `description`, bad YAML, or `---` not on line 1 are skipped (check with `claude --debug`; `claude plugin validate .claude/agents` finds YAML errors).
- Project subagent frontmatter hooks run only after you trust the folder; a `-p` session does not count as trusted.
- Combined descriptions over 15,000 tokens trigger a startup warning; keep descriptions short and put detail in the body.
- Output style and the main conversation's auto memory do not reach subagents (except forks).
- `claude agents` (shell command) manages background SESSIONS (agent view), not subagent definitions.
