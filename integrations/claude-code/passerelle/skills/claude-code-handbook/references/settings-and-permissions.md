# Settings and permissions

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/settings, https://code.claude.com/docs/en/settings-reference, https://code.claude.com/docs/en/permissions, https://code.claude.com/docs/en/permission-modes, https://code.claude.com/docs/en/managed-settings

## The settings files

Settings are strict JSON files. No `//` comments, no trailing commas: a syntax error makes Claude Code skip the file.

| Scope | File | Who it affects |
| :- | :- | :- |
| User | `~/.claude/settings.json` | You, in every project on this machine |
| Shared project | `.claude/settings.json` (in the project) | Everyone in the project. Commit it to git |
| Project local | `.claude/settings.local.json` (in the project) | You, in this project only. Kept out of git |
| Managed | `managed-settings.json` (system folder), MDM policy, or server-managed settings from the claude.ai admin console | Everyone the organization deploys it to |

Managed settings file locations:

- macOS: `/Library/Application Support/ClaudeCode/managed-settings.json`
- Linux and WSL: `/etc/claude-code/managed-settings.json`
- Windows: `C:\Program Files\ClaudeCode\managed-settings.json`
- An optional `managed-settings.d/*.json` folder next to it is merged in.

Another file, `~/.claude.json`, is written by Claude Code itself. It holds account details, MCP server configs (user and local scope), per-project state such as trust decisions, and the "global config" keys that `/config` writes. You normally do not edit it by hand. It is NOT a settings file.

`CLAUDE_CONFIG_DIR` moves `~/.claude` somewhere else.

Add the schema line for editor autocomplete:

```json
{
  "$schema": "https://json.schemastore.org/claude-code-settings.json"
}
```

## Precedence (highest first)

1. Managed settings. Nothing below can override them.
2. Command line: `claude --settings '<json>'` or `--settings <file>`, for that session only.
3. Project local: `.claude/settings.local.json`
4. Shared project: `.claude/settings.json`
5. User: `~/.claude/settings.json`

- A key set at a higher level wins over the same key lower down.
- Lists MERGE instead of overriding. `permissions.allow` in user settings and `permissions.allow` in project settings both apply. (Exceptions: `fallbackModel`, `modelPicker`, `availableModels`, `modelSettings`.)
- Environment variables are not a level in this stack. `ANTHROPIC_MODEL` exported in your shell beats the `model` key from any file, and `--model` beats both.
- To override a team value only for yourself, put your value in `.claude/settings.local.json`.

Check what loaded: run `/status` (the `Setting sources` line). Run `claude doctor` to list rejected entries.

## Changing settings

- `/config` inside Claude Code opens a menu of a few personal options (theme, editor mode, verbose...). It saves most options to `~/.claude/settings.json`, output style to `.claude/settings.local.json`, global config options to `~/.claude.json`. One option without the menu: `/config verbose=true`.
- Edit the JSON file directly. Claude Code watches settings files and reloads most edits (including `permissions` and `hooks`) without a restart. `model` and `effortLevel` are read only at start; use `/model` and `/effort` mid-session.
- One session only: `claude --settings '{"model": "claude-opus-5-5"}'`, or a dedicated flag (`--model`, `--effort`, `--permission-mode`).
- `--setting-sources user,project,local` chooses which non-managed files load.

## Useful keys (all real, all from the settings reference)

```json
{
  "$schema": "https://json.schemastore.org/claude-code-settings.json",
  "model": "claude-sonnet-5",
  "effortLevel": "high",
  "outputStyle": "Explanatory",
  "language": "french",
  "cleanupPeriodDays": 30,
  "env": {
    "DISABLE_AUTO_COMPACT": "1",
    "ANTHROPIC_BASE_URL": "https://proxy.example.com"
  },
  "apiKeyHelper": "/bin/generate_temp_api_key.sh",
  "permissions": {
    "allow": ["Bash(npm run test *)", "Bash(npm run lint)"],
    "ask": ["Bash(git push *)"],
    "deny": ["Read(./.env)", "Read(./.env.*)", "Read(./secrets/**)"],
    "additionalDirectories": ["../docs/"],
    "defaultMode": "acceptEdits"
  },
  "statusLine": { "type": "command", "command": "~/.claude/statusline.sh", "padding": 2 },
  "enabledPlugins": { "code-formatter@team-tools": true },
  "hooks": {}
}
```

Notes per key:

- `env`: object of string values. Applies to every session and its subprocesses. It overwrites the same variable exported in your shell. From project/local files most values wait for workspace trust.
- `apiKeyHelper`: a shell command whose output is sent as both `X-Api-Key` and `Authorization: Bearer`. Cached 5 minutes by default (`CLAUDE_CODE_API_KEY_HELPER_TTL_MS`), rerun on 401/403.
- `cleanupPeriodDays`: days to keep transcripts. Default `30`, minimum `1`. `0` fails validation.
- `model`: alias or full model ID. `--model` and `ANTHROPIC_MODEL` override it.
- `statusLine`: `type` must be `"command"`. See the statusline reference.
- `hooks`: see hooks.md. `disableAllHooks: true` turns off all hooks and the custom status line.
- `enabledPlugins`: keys are `plugin-name@marketplace-name`. `extraKnownMarketplaces` registers marketplaces. See plugins-and-marketplaces.md.
- Other real keys you may meet: `autoCompactEnabled`, `autoMemoryEnabled`, `fileCheckpointingEnabled`, `includeGitInstructions`, `attribution`, `respectGitignore`, `theme`, `editorMode`, `spinnerTipsEnabled`, `sandbox`, `worktree`, `availableModels`, `fallbackModel`, `alwaysThinkingEnabled`, `claudeMdExcludes`, `skillOverrides`, `disableBundledSkills`, `enableAllProjectMcpServers`, `enabledMcpjsonServers`, `disabledMcpjsonServers`.
- Some keys are ignored in `.claude/settings.json` (their Scope in the reference is `User`, `User or managed`, `Managed`, or `Global config`). Example: `modelPicker`, `autoMode`, `permissions.denyInsteadOfPrompting` are user or managed only.

## Permission rules

Three lists under `permissions`: `allow` (no prompt), `ask` (always prompt), `deny` (blocked).

**Evaluation order: deny, then ask, then allow. The first match wins. A more specific rule does NOT win.** An allow rule cannot carve an exception out of a deny rule. `Bash(aws *)` in deny blocks `aws s3 ls` even if `Bash(aws s3 ls)` is in allow. A deny at any level (user, project, managed, `--disallowedTools`) cannot be undone by an allow at another level.

Rule format: `Tool` or `Tool(specifier)`. Use canonical tool names (`Bash`, `Read`, `Edit`, `Write`, `WebFetch`, `WebSearch`, `Agent`, `Skill`, `TaskStop`...), not the label shown in the UI.

### Whole tool

| Rule | Effect |
| :- | :- |
| `Bash` or `Bash(*)` | All shell commands |
| `WebFetch` | All fetches |
| `Read` | All file reads |

A bare tool name in `deny` removes the tool from Claude's context entirely.

### Bash

```json
{
  "permissions": {
    "allow": ["Bash(npm run *)", "Bash(git commit *)"],
    "deny": ["Bash(git push *)"]
  }
}
```

| Rule | Matches | Does not match |
| :- | :- | :- |
| `Bash(npm run build)` | `npm run build` exactly | `npm run build --watch` |
| `Bash(npm run *)` | `npm run build`, `npm run` | `npm install` |
| `Bash(ls *)` | `ls -la`, `ls` | `lsof` (the space matters) |
| `Bash(ls*)` | `ls -la`, `lsof` | |
| `Bash(* --version)` | `node --version` | `node -v` |

- `*` matches any text, including spaces. Put it after the subcommand: `Bash(git log *)`, not `Bash(git *)`.
- `Bash(ls:*)` is the older equivalent of `Bash(ls *)`. `:*` works only at the end.
- Compound commands (`&&`, `||`, `;`, `|`, `&`, newline) are split. Every part must be allowed. `Bash(safe *)` does not allow `safe && rm -rf x`.
- Wrappers `timeout`, `time`, `nice`, `nohup`, `stdbuf`, bare `xargs` are stripped before matching. `npx`, `docker exec`, `devbox run` are NOT stripped.
- A Bash rule matches command text, not the program. `Bash(rm *)` in deny does not stop `/bin/rm` or `bash -c 'rm ...'`. Use sandboxing or a PreToolUse hook for a real boundary.
- Built-in read-only commands (`ls`, `cat`, `grep`, `find`, `head`, `tail`, `wc`, read-only `git`...) run without a prompt in every mode.

### Read and Edit (gitignore-style paths)

| Pattern | Meaning | Example |
| :- | :- | :- |
| `//path` | Absolute from filesystem root | `Read(//etc/secrets/**)` |
| `~/path` | From home directory | `Read(~/.ssh/**)` |
| `/path` | Relative to the settings source (project root for project files, `~/.claude/` for user settings!) | `Edit(/src/**/*.ts)` |
| `path` or `./path` | Relative to current directory | `Read(*.env)` |

- `Edit(...)` rules cover every file-editing tool (Edit, Write, NotebookEdit). Write `Edit(docs/**)`, not `Write(docs/**)`; `Write(path)`, `Grep(path)`, `Glob(path)` rules never match.
- A `Read` deny also blocks Edit and Write on that path.
- `.claudeignore` has no effect. Use `Read` deny rules.
- `*` stays inside one path segment, `**` crosses folders.

### Other tools

- `WebFetch(domain:example.com)` matches that host only. Add `WebFetch(domain:*.example.com)` for subdomains.
- MCP: `mcp__github` or `mcp__github__*` = every tool of server `github`; `mcp__github__get_issue` = one tool. `mcp__*` in deny blocks every MCP tool. Do not put parentheses in MCP allow rules. Plugin servers: `mcp__plugin_<plugin>_<server>__*`.
- Subagents: `Agent(Explore)`, `Agent(my-custom-agent)`. Example: `"deny": ["Agent(Explore)"]`.
- Skills: `Skill(commit)` exact, `Skill(deploy *)` with any arguments, bare `Skill` in deny disables all skills.
- Parameter form (deny and ask only, built-in tools): `Agent(model:opus)`, `Bash(run_in_background:true)`.

### Rules from the command line

```bash
claude --allowedTools "Bash(git *)" "Edit" --disallowedTools "WebFetch"
```

### Workspace trust

`permissions.allow` and `additionalDirectories` from a committed `.claude/settings.json` apply only after you accept the folder's trust dialog. `deny` and `ask` apply immediately. `claude -p` never shows the dialog and counts as trusted.

## Permission modes

| Mode | What runs without asking |
| :- | :- |
| `default` (alias `manual`; shown as "Manual") | File reads in working dirs, read-only commands |
| `acceptEdits` | Plus file edits and `mkdir`, `touch`, `mv`, `cp` in working dirs |
| `plan` | Reads only; no source edits until you approve a plan |
| `auto` | Everything, with a background classifier checking each action |
| `dontAsk` | Only pre-approved tools; anything that would prompt is denied |
| `bypassPermissions` | Everything (use only in containers/VMs) |

How to switch:

- During a session: `Shift+Tab` cycles `default` -> `acceptEdits` -> `plan` (then `bypassPermissions`/`auto` if enabled). `dontAsk` is never in the cycle.
- At start: `claude --permission-mode plan`. `--dangerously-skip-permissions` = `bypassPermissions`.
- As default: `"permissions": { "defaultMode": "acceptEdits" }`.

Deny rules block in every mode, including `bypassPermissions`. Allow rules have no effect in `bypassPermissions`. Ask rules still prompt in `auto`.

## Working directories

Claude can read files under the folder it started in. Add more with `--add-dir <path>`, `/add-dir <path>`, or `permissions.additionalDirectories`. `/cd <path>` moves the session. Directories in `additionalDirectories` give file access only; they do not load that folder's `.claude/` config.

## Managing rules interactively

`/permissions` lists every rule and the file it comes from, and lets you add or remove rules. "Yes, and don't ask again" on a Bash prompt saves an allow rule to `.claude/settings.local.json` at the git repository root.

## Sandboxing

Permissions decide which tools may run. Sandboxing (`"sandbox": { "enabled": true }`, macOS/Linux/WSL2) adds OS-level limits on files and network for Bash commands and their children. See https://code.claude.com/docs/en/sandboxing.

## Gotchas

- Single leading slash is NOT absolute. `Read(/Users/alice/file)` anchors at the settings source. Use `//Users/alice/file`. In user settings `Read(/secrets/**)` means `~/.claude/secrets/**`.
- Specific allow does not beat broad deny or ask. Order is deny > ask > allow, always.
- `"defaultMode": "auto"` or `"bypassPermissions"` in `.claude/settings.json` or `.claude/settings.local.json` is ignored. Put it in `~/.claude/settings.json` or use `--permission-mode`.
- Setting a plugin to `false` in user settings does not disable a plugin the project enables (project is higher). Use `.claude/settings.local.json`.
- Permission rules are enforced by Claude Code, not by the model. Writing "never run git push" in CLAUDE.md is a hint, not a rule.
- `permissions.allow` cannot pre-approve writes to protected paths (`.git`, `.claude`, `.vscode`, `.idea`, `.husky`...); they still prompt in `default`/`acceptEdits`.
- A PreToolUse hook returning `"allow"` does not bypass deny or ask rules. A hook that exits with code 2 blocks the call even if an allow rule matches.
- A mod handling `tool.check` answers after PreToolUse hooks. Without managed settings, `managed-mcp.json`, or a Team/Enterprise `/login`, it can approve calls that a hook blocked, some calls a deny rule refuses, and calls `dontAsk` would deny. Do not rely on rules to stop a mod.
- Invalid entries are skipped with a "Settings Warning"; invalid JSON skips the whole file ("Settings Error"). In `claude -p` the problem is printed on stderr.
- `~/.claude.json` and `~/.claude/settings.json` are different files with different jobs.
