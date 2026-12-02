---
name: claude-code-handbook
description: Facts about Claude Code itself (Anthropic's CLI), taken from its official docs. Load it when the user asks how Claude Code works or asks to configure or extend it, for example hooks, settings.json, permissions and permission modes, MCP servers, skills, slash commands, subagents, plugins, marketplaces, mods, memory, CLAUDE.md or AGENTS.md, output styles, the status line, keybindings, headless mode (-p), worktrees, sessions and resume, /model, effort, compaction, checkpoints and /rewind, or background tasks. Do not load it for ordinary coding work on the user's own project.
---

# Claude Code handbook

As of Claude Code 2.1.334 (December 2026). Taken from the official docs at https://code.claude.com/docs/en/overview.

Use this skill to answer questions about Claude Code itself, or to change its configuration.
Do not answer from memory. Open the matching reference file below first, then answer.
If the references do not cover something, say so. You can point the user to https://code.claude.com/docs/llms.txt
(the docs index) or the CLI's own help (`claude --help`, `claude mcp --help`, `claude plugin --help`).

## What Claude Code is

- Claude Code is Anthropic's agentic coding tool. It runs in a terminal (`claude`), in VS Code and JetBrains,
  in the Claude desktop app, and in the browser at claude.ai/code. The command is `claude`.
- It reads the code, edits files and runs commands through tools (Read, Edit, Write, Bash, Agent, Skill,
  WebFetch, MCP tools...). On Linux, macOS and WSL there is no Glob or Grep tool by default: Claude runs
  `find` and `grep` through Bash. Permission rules and modes decide what runs without asking.
- You extend it with CLAUDE.md, skills, subagents, hooks, MCP servers and plugins (plugins bundle all of those).

What it is NOT. Do not mix in other tools' files or flags:

| Other tool | Its files that Claude Code does NOT use |
| - | - |
| OpenAI Codex CLI | `~/.codex/`, `config.toml`, `AGENTS.override.md` |
| Gemini CLI | `~/.gemini/`, `GEMINI.md`, `settings.json` under `.gemini/` |
| OpenCode | `opencode.json`, `.opencode/` |
| Aider | `.aider.conf.yml`, `CONVENTIONS.md` |
| Cursor | `.cursor/rules/`, `.cursorrules` (`/init` can import them once) |

Claude Code does read `AGENTS.md`, but only when there is no `CLAUDE.md` (see references/memory.md).
Claude Code config is JSON (settings) and Markdown with YAML frontmatter (skills, agents, commands,
output styles, rules). It is never TOML or YAML files.

## Where the files live

`~` is the home directory. `.claude/` alone means the folder inside the project.
`CLAUDE_CONFIG_DIR` moves everything under `~/.claude` (and `~/.claude.json`) to another folder.

| What | User (all projects) | Project (commit to git) | Personal, this project only |
| - | - | - | - |
| Settings | `~/.claude/settings.json` | `.claude/settings.json` | `.claude/settings.local.json` |
| Instructions | `~/.claude/CLAUDE.md` | `CLAUDE.md` or `.claude/CLAUDE.md` | `CLAUDE.local.md` |
| Rules | `~/.claude/rules/*.md` | `.claude/rules/*.md` | |
| Skills | `~/.claude/skills/<name>/SKILL.md` | `.claude/skills/<name>/SKILL.md` | |
| Commands (older format) | `~/.claude/commands/<name>.md` | `.claude/commands/<name>.md` | |
| Subagents | `~/.claude/agents/<name>.md` | `.claude/agents/<name>.md` | |
| Output styles | `~/.claude/output-styles/*.md` | `.claude/output-styles/*.md` | |
| MCP servers | `~/.claude.json` (user and local scope) | `.mcp.json` at the project root | `~/.claude.json` (local scope) |
| Keybindings | `~/.claude/keybindings.json` | | |
| Auto memory | `~/.claude/projects/<project>/memory/MEMORY.md` | | |
| Installed plugins | `~/.claude/plugins/` (managed by `claude plugin`) | | |

Managed settings, set by an organization and not edited by the user:
- Linux and WSL: `/etc/claude-code/managed-settings.json` (plus `/etc/claude-code/CLAUDE.md`)
- macOS: `/Library/Application Support/ClaudeCode/managed-settings.json`
- Windows: `C:\Program Files\ClaudeCode\managed-settings.json`
- They can also come from MDM policies or from server-managed settings in the claude.ai console.

`~/.claude.json` is a different file from `~/.claude/settings.json`. Claude Code writes it for itself:
account, trust decisions, per-project state, user and local MCP servers, and `/config` global options.
Do not put permissions or hooks in it.

## Precedence

Settings, from highest to lowest. A key set higher wins:

1. Managed settings (nothing below can override them)
2. Command line: `--settings <file-or-json>` for one session (plus single flags such as `--model`, `--permission-mode`)
3. `.claude/settings.local.json`
4. `.claude/settings.json`
5. `~/.claude/settings.json`

- List keys such as `permissions.allow` are **merged** across files, not replaced.
- In permissions, `deny` beats `ask`, and `ask` beats `allow`, wherever each rule comes from.
- Environment variables are not a level in this list. Each env var and setting pair has its own rule.
- Most edits to settings files apply to the running session. `model` and `effortLevel` do not: use `/model` and `/effort`.
- `/status` shows which settings files loaded. `claude doctor` lists rejected entries.

Name clashes:
- Skills: enterprise beats personal (`~/.claude/skills`), and personal beats project (`.claude/skills`).
  A skill beats a `.claude/commands/` file with the same name. Plugin skills never clash because they are
  namespaced as `/plugin-name:skill-name`.
- Subagents: managed, then `--agents`, then `.claude/agents/`, then `~/.claude/agents/`, then plugins.
  This is the opposite order to skills: here project beats user.
- CLAUDE.md files never override each other. All of them load, broadest first.

## Reference index: read the file that matches the question

All paths are relative to this skill's folder.

- `references/settings-and-permissions.md`: settings files and keys, permission rules (`allow`/`ask`/`deny`,
  `Bash(...)`, `Read(...)`, `mcp__...`), permission modes, `/permissions`, `/config`. Read it for "allow X",
  "block Y", "set env var", "change default mode".
- `references/hooks.md`: hook events, the JSON shape in settings, matchers, stdin input, exit codes,
  JSON output, examples. Read it for "every time X happens, do Y" and for "block this command automatically".
- `references/mcp.md`: `claude mcp add` syntax, scopes, `.mcp.json`, OAuth, `/mcp`. Read it to connect a tool or server.
- `references/skills-and-commands.md`: SKILL.md format and frontmatter, `$ARGUMENTS`, custom slash
  commands, the list of built-in commands. Read it to create a `/command` or a skill.
- `references/subagents.md`: `.claude/agents/*.md` format, built-in subagents, `/agents`, `--agents`,
  background and worktree isolation. Read it to create or use a subagent.
- `references/plugins-and-marketplaces.md`: plugin layout, `plugin.json`, `/plugin` and `claude plugin`
  commands, `marketplace.json`, `enabledPlugins`. Read it to install, build or share a plugin.
- `references/mods.md`: mods (plugins with a hooks module: `hooks/hooks.json` `modules`, `register(on)`),
  what they can draw and intercept, `claude plugin validate` and `claude plugin test`. Read it for interface changes,
  themes, panels, and JavaScript hooks on tool calls.
- `references/memory.md`: CLAUDE.md locations and load order, `@imports`, `.claude/rules/`, AGENTS.md,
  auto memory, `/memory`, `/init`. Read it for "remember this", "project instructions".
- `references/cli-and-headless.md`: `claude` flags, `-p` print mode, output formats, `--resume`/`--continue`,
  sessions, worktrees (`--worktree`), CI use. Read it for scripting and command-line questions.
- `references/ui-and-shortcuts.md`: interactive keys (Esc, Shift+Tab, Ctrl+B, `!`, `@`), vim mode,
  `keybindings.json`, status line, output styles, checkpoints and `/rewind`, background tasks.
- `references/models-and-context.md`: `/model` and aliases, effort, context window, `/compact` and
  auto-compaction, `/context`, `/clear`, the built-in tools list (Bash, Monitor, Agent...), and env vars
  such as `ANTHROPIC_BASE_URL` and `ANTHROPIC_MODEL`.

## How to make changes safely

- Before editing a settings file, read it and keep every existing key. Settings files must stay valid JSON
  (no comments, no trailing commas).
- Pick the scope on purpose: personal and for every project goes in `~/.claude/settings.json`.
  For the team, use `.claude/settings.json`. For you only, in this project, use `.claude/settings.local.json`.
- For MCP servers, prefer the `claude mcp add ...` command over editing `~/.claude.json` by hand.
- For plugins, use `/plugin` or `claude plugin install <name>@<marketplace>`.
- New skills, agents and output styles are plain files. Tell the user when a restart or `/reload-plugins` is needed
  (the reference files say which).
- Instructions in CLAUDE.md are guidance only. Anything that must always happen, or must never happen, needs a
  hook or a permission rule.
