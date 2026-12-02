# Skills and slash commands

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/skills.md and https://code.claude.com/docs/en/commands.md

## What a skill is

A skill is a folder that contains a `SKILL.md` file. `SKILL.md` has YAML frontmatter between `---` lines, then Markdown instructions.

- Claude sees only each skill's name and `description` until the skill is used. The body loads when the skill is invoked (progressive disclosure). Long reference files in the folder cost nothing until Claude reads them.
- The user runs a skill by typing `/skill-name`. Claude can also invoke it on its own (through the Skill tool) when the description matches the request.
- Skills follow the open Agent Skills standard (agentskills.io). Claude Code adds extra fields (invocation control, `context: fork`, dynamic context injection).

**Custom commands have been merged into skills.** A file `.claude/commands/deploy.md` still works and still gives `/deploy`. It accepts the same frontmatter as a skill except `name` and `paths`. Prefer a skill folder for new work, because only skill folders can hold supporting files. To convert: move `.claude/commands/deploy.md` to `.claude/skills/deploy/SKILL.md`; you still type `/deploy`. If a skill and a command file have the same name, the skill wins.

## Minimal example

`~/.claude/skills/summarize-changes/SKILL.md`:

```markdown
---
description: Summarizes uncommitted changes and flags anything risky. Use when the user asks what changed, wants a commit message, or asks to review their diff.
---

## Current changes

!`git diff HEAD`

## Instructions

Summarize the changes above in two or three bullet points, then list any risks.
If the diff is empty, say there are no uncommitted changes.
```

Run it with `/summarize-changes`, or ask "What did I change?".

## Where skills live

| Location | Path | Loads in |
| :- | :- | :- |
| Enterprise | `.claude/skills/<name>/SKILL.md` inside the managed settings directory (for example `/etc/claude-code/.claude/skills/` on Linux) | All users of that machine |
| Personal | `~/.claude/skills/<name>/SKILL.md` | All your projects on this machine |
| Project | `.claude/skills/<name>/SKILL.md` (commit it) | This repository |
| Nested | `<subdir>/.claude/skills/<name>/SKILL.md` | Sessions started in or below `<subdir>`; or once Claude reads/edits a file there |
| Added directory | `.claude/skills/` in a directory passed with `--add-dir` or `/add-dir` | That session |
| Plugin | `<plugin>/skills/<name>/SKILL.md` | Wherever the plugin is enabled, as `/plugin-name:skill-name` |
| claude.ai account | Skills enabled on claude.ai, synced to `~/.claude/skills/synced/` | Sessions signed in with that account |

Rules:
- Project skills load from `.claude/skills/` in the start directory and every parent up to the repository root.
- Same name in several places: enterprise beats personal, personal beats project. Plugin skills never clash because they are namespaced (`/plugin-name:skill`).
- Your skill with the same name as a built-in command replaces that command in a local terminal session (the built-in alias still works). Names `ship`, `ship-local`, `steward` are not loaded where `/ship` exists.
- Reserved folder names: `synced` and anything named `anthropic-skills` or starting with `anthropic-skills:`.
- Claude Code watches skill folders. Edits apply in the running session. If a new skill does not appear, run `/reload-skills`.
- `permissions.additionalDirectories` in settings grants file access only; it does not load skills. Use `--add-dir` / `/add-dir`.

## Frontmatter fields (all optional)

```yaml
---
name: my-skill                    # command name; defaults to the folder name
description: What it does and when to use it. Key use case first.
when_to_use: Extra trigger phrases, appended to description
argument-hint: "[issue-number]"   # shown in autocomplete
arguments: [issue, branch]        # named positional args -> $issue, $branch
disable-model-invocation: true    # only the user can run it (/name)
user-invocable: false             # only Claude can run it; hidden from / menu
allowed-tools: Bash(git add *) Bash(git commit *) Read
disallowed-tools: AskUserQuestion
model: inherit                    # /model value or inherit
effort: high                      # low | medium | high | xhigh | max
context: fork                     # run in a separate subagent
agent: Explore                    # subagent type used with context: fork
background: false                 # with context: fork, wait for the result
hooks: {}                         # hook map keyed by event, e.g. PreToolUse
paths: "src/**/*.ts"              # globs that activate the skill
shell: bash                       # bash (default) or powershell for ! commands
metadata: {}                      # free-form; Claude Code ignores it
license: MIT                      # accepted, not used
compatibility: "..."              # accepted, not used (max 500 chars)
---
```

Field notes:
- Only `description` is recommended. Without it, the first non-empty body line is used.
- `description` + `when_to_use` are truncated at 1,536 characters in the skill listing.
- Field names must match exactly (hyphens included). Unknown fields are ignored silently.
- Frontmatter is read only if `---` is the very first line. If the YAML does not parse, the skill loads with no fields set (so Claude cannot match it by description). Find this with `claude --debug` or `claude plugin validate .claude/skills`.
- Booleans accept `true/false/yes/no/on/off/1/0`.
- `allowed-tools` pre-approves tools only for the turn that invokes the skill. The grant ends when the user sends the next message. It does not restrict other tools.
- `model` applies when the user runs `/name`. When Claude invokes the skill itself, the session keeps its model.
- Upload to claude.ai or the Skills API accepts only `name`, `description`, `license`, `compatibility`, `metadata`, `allowed-tools`. Other fields make that upload fail.

Who can invoke:

| Frontmatter | User can run | Claude can run | Description in context |
| :- | :- | :- | :- |
| (default) | Yes | Yes | Yes |
| `disable-model-invocation: true` | Yes | No | No |
| `user-invocable: false` | No | Yes | Yes |

## String substitutions in the body

| Variable | Value |
| :- | :- |
| `$ARGUMENTS` | Everything typed after the command. If no placeholder is used, Claude Code appends `ARGUMENTS: <value>` |
| `$ARGUMENTS[0]`, `$0`, `$1` ... | One argument, 0-based. Shell-style quoting: `/s "hello world" x` gives `$0` = `hello world` |
| `$name` | Named argument from the `arguments` field |
| `${CLAUDE_SKILL_DIR}` | Folder that contains this `SKILL.md` (for plugin skills: the skill subfolder, not the plugin root) |
| `${CLAUDE_PROJECT_DIR}` | Project root |
| `${CLAUDE_SESSION_ID}` | Current session ID |
| `${CLAUDE_EFFORT}` | Current effort level |
| `${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}` | Plugin skills only |

An indexed placeholder with no argument (`$2` when one argument was given) stays as literal text. A named one becomes empty. Escape a literal dollar with a backslash: `\$1.00`.

Run a bundled script without a prompt by using the same variable in body and `allowed-tools`:

```markdown
---
name: render-chart
description: Render a chart from a CSV file
allowed-tools: Bash("${CLAUDE_SKILL_DIR}/scripts/render.sh" *)
---

Run `"${CLAUDE_SKILL_DIR}/scripts/render.sh" <csv-file>` to render the chart.
```

## Dynamic context injection: `!` commands

`` !`command` `` runs a shell command before Claude sees the skill and replaces the line with the output. The `!` must be at the start of a line or after whitespace. Multi-line form:

````markdown
```!
node --version
git status --short
```
````

- Commands are checked against permission rules and never prompt. Outside auto mode, a command that is not allowed aborts the skill. Pre-approve it with `allowed-tools`.
- `PreToolUse` hooks do not fire for these; use a `PreSkillShellCommand` hook.
- `"disableSkillShellExecution": true` in settings replaces each command with `[shell command execution disabled by policy]`.
- Output is inserted once and not re-scanned.

## Supporting files

```text
my-skill/
├── SKILL.md        (required: overview and navigation)
├── reference.md    (loaded when Claude reads it)
├── examples.md
└── scripts/helper.py  (executed, not loaded)
```

Link each file from `SKILL.md` and say when to read it. Keep `SKILL.md` under 500 lines.

## `context: fork`

Runs the skill as the prompt of a new subagent of type `agent` (for example `Explore`, `Plan`, or a custom agent). The subagent does **not** see the conversation history, so the skill must contain a full task. It runs in the background by default; set `background: false` to wait. Do not use it for pure reference/guideline skills (the subagent gets no task).

## Permission rules for skills

In `permissions.allow` / `permissions.deny` (settings) or `/permissions`:

```json
{
  "permissions": {
    "allow": ["Skill(commit)", "Skill(review-pr *)"],
    "deny": ["Skill(deploy *)"]
  }
}
```

- `Skill` alone in deny disables all skills.
- `Skill(name)` is an exact match; `Skill(name *)` matches any arguments.
- Synced skills: `Skill(anthropic-skills:pdf)`.

`skillOverrides` in settings hides skills without editing them (values: `"on"`, `"name-only"`, `"user-invocable-only"`, `"off"`). It does not affect plugin skills.

```json
{ "skillOverrides": { "legacy-context": "name-only", "deploy": "off" } }
```

## Command names

| File | Command |
| :- | :- |
| `.claude/skills/deploy-staging/SKILL.md` | `/deploy-staging` (or `/deploy` with `name: deploy`) |
| `.claude/commands/deploy.md` | `/deploy` |
| `.claude/commands/frontend/component.md` | `/frontend:component` |
| `my-plugin/skills/review/SKILL.md` | `/my-plugin:review` |
| `apps/web/.claude/skills/deploy/` clashing with a root `deploy` | `/apps/web:deploy` |

A command is recognized only at the start of the message. `/deploy staging` runs it. "go ahead and /deploy" only gives Claude permission to run it.

## Useful built-in commands (from the commands reference)

| Command | Purpose |
| :- | :- |
| `/help` | Help and available commands |
| `/init` | Generate a starter `CLAUDE.md` |
| `/memory` | Edit `CLAUDE.md` files, toggle auto memory |
| `/config` | Settings UI; `/config key=value` sets directly |
| `/permissions` | Manage allow / ask / deny rules |
| `/hooks` | View hook configuration |
| `/mcp` | Manage MCP servers and OAuth |
| `/plugin` | Plugin manager; `/reload-plugins` applies changes |
| `/skills` | List skills, cycle visibility; `/reload-skills` re-scans |
| `/agents` | Reminder to ask Claude or edit `.claude/agents/` (no UI since v2.1.198) |
| `/model`, `/effort` | Switch model; set effort (`low`..`xhigh`, `max`, `auto`) |
| `/compact [instructions]` | Summarize the conversation to free context |
| `/clear` | New conversation with empty context |
| `/context` | Show context usage |
| `/rewind` | Rewind conversation and/or code (aliases `/checkpoint`, `/undo`) |
| `/resume`, `/branch`, `/rename` | Session management |
| `/plan` | Enter plan mode |
| `/tasks` | Background work in this session |
| `/statusline`, `/output-style`, `/keybindings`, `/theme` | UI customization |
| `/status`, `/usage`, `/doctor` | Status, usage/cost, setup checkup |
| `/add-dir`, `/cd` | Add a working directory; move the session |

MCP servers can also expose prompts as commands (see mcp.md).

## Gotchas

- A plugin skill is `/plugin-name:skill`, never bare-only. The bare form works only if nothing else has that name.
- `disable-model-invocation: true` also hides the description from Claude and blocks preloading into subagents.
- Skill content stays in context after invocation and is not re-read. After compaction only the first 5,000 tokens of each recent skill are kept (25,000 tokens total), so put key rules at the top.
- A rule that must always hold belongs in a hook, not a skill.
- Angle brackets in `description` display as `&lt;` `&gt;`; use `[arg]` or `argument-hint`.
- A project skill's `allowed-tools` applies even in a `-p` run in an untrusted folder. Review repository skills.
- Skills in subdirectories below the start directory do not load at startup; they load when Claude touches files there (or after `/add-dir`).
