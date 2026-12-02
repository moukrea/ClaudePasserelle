# CLI, headless mode (-p), sessions and worktrees

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/cli-reference, https://code.claude.com/docs/en/headless, https://code.claude.com/docs/en/sessions, https://code.claude.com/docs/en/worktrees, https://code.claude.com/docs/en/scheduled-tasks

The command is `claude`. It is not `codex`, `gemini`, `opencode` or `aider`, and their flags do not apply.

## Start a session

| Command | What it does |
| - | - |
| `claude` | Start an interactive session in the current directory |
| `claude "explain this project"` | Interactive session with a first prompt |
| `claude -p "explain this function"` | Non-interactive ("print"/headless): answer, then exit |
| `cat logs.txt \| claude -p "explain"` | Pipe content in (stdin is capped at 10 MB) |
| `claude -c` | Continue the most recent conversation in this directory |
| `claude -c -p "Check for type errors"` | Continue it non-interactively |
| `claude -r "auth-refactor" "Finish this PR"` | Resume a session by ID or name |
| `claude -r` | Open the session picker |
| `claude -n my-feature` | Start with a session name (resume later with `claude -r my-feature`) |
| `claude -w feature-auth` | Start in a new git worktree (see below) |

## Main flags (exact names)

| Flag | Meaning |
| - | - |
| `-p`, `--print` | Non-interactive mode |
| `-c`, `--continue` | Continue the latest conversation in this directory |
| `-r`, `--resume [id\|name\|path.jsonl]` | Resume a given session, or open the picker |
| `--fork-session` | With `-r`/`-c`: copy into a new session ID instead of reusing the old one |
| `-n`, `--name <name>` | Session display name |
| `--session-id <uuid>` | Force a session ID (must be a UUID) |
| `--model <alias\|id>` | Model for this session (`sonnet`, `opus`, `haiku`, `fable`, or a full name) |
| `--fallback-model sonnet,haiku` | Models to try when the main one is overloaded or unavailable |
| `--effort <level>` | `low`, `medium`, `high`, `xhigh`, `max`, or `ultracode` (depends on the model) |
| `--permission-mode <mode>` | `default` (alias `manual`), `acceptEdits`, `plan`, `auto`, `dontAsk`, `bypassPermissions` |
| `--dangerously-skip-permissions` | Same as `--permission-mode bypassPermissions` |
| `--allowedTools "Bash(git log *)" "Read"` | Tools that run without a prompt (permission rule syntax) |
| `--disallowedTools "Edit" "mcp__*"` | Deny rules; a bare tool name removes the tool |
| `--tools "Bash,Edit,Read"` | Restrict which built-in tools exist (`""` = none, `"default"`) |
| `--add-dir ../lib` | Extra directories Claude may read/edit |
| `--output-format text\|json\|stream-json` | Print-mode output format |
| `--input-format text\|stream-json` | Print-mode input format |
| `--json-schema '<schema>'` | Validated structured output (print mode) |
| `--max-turns 3` | Limit agentic turns (print mode). Not shown in `--help`, but documented |
| `--max-budget-usd 5.00` | Stop when estimated spend reaches the cap (print mode) |
| `--system-prompt "..."` / `--system-prompt-file f` | REPLACE the whole default system prompt |
| `--append-system-prompt "..."` / `--append-system-prompt-file f` | ADD to the end of the default prompt |
| `--mcp-config ./mcp.json` | Load MCP servers from JSON files or strings |
| `--strict-mcp-config` | Only use servers from `--mcp-config`; ignore `.mcp.json`, `~/.claude.json`, plugins |
| `--agents '{"reviewer":{"description":"Reviews code","prompt":"You are a code reviewer"}}'` | Define subagents for this session |
| `--agent my-agent` | Run the session as that agent |
| `--plugin-dir ./my-plugin` | Load a plugin for this session only (repeat the flag for more) |
| `--settings ./settings.json` | Extra settings file or inline JSON for this session |
| `--setting-sources user,project` | Which settings files to load (`user`, `project`, `local`) |
| `--bare` | Minimal mode: skip hooks, skills, plugins, MCP, CLAUDE.md, auto memory |
| `--safe-mode` | Start with your customizations off, to debug a broken config |
| `--verbose` | Full turn-by-turn output (required with `stream-json`) |
| `--debug` / `--debug='mcp,startup'` / `--debug-file path` | Debug logs; the filter only binds in the `=` form |
| `-w`, `--worktree [name]` | Start in an isolated git worktree |
| `--bg` | Start as a background session and return immediately (cannot combine with `-p`) |
| `-v`, `--version` | Print the version |

`claude --help` does not list every flag. A flag missing from `--help` may still exist.

## Subcommands

| Command | Purpose |
| - | - |
| `claude mcp ...` | Add/list/remove MCP servers (see mcp.md) |
| `claude plugin ...` (alias `plugins`) | Install/manage plugins and marketplaces (see plugins-and-marketplaces.md) |
| `claude update` (alias `upgrade`) | Update Claude Code |
| `claude install [stable\|latest\|2.1.118]` | Install/reinstall the native binary |
| `claude doctor` | Read-only install and settings diagnostics (in-session: `/doctor`) |
| `claude auth login` / `logout` / `status` | Authentication (`status` prints JSON; exit 0 if logged in) |
| `claude setup-token` | Print a long-lived OAuth token for CI (needs a Claude subscription) |
| `claude agents` | Agent view for background sessions (`--json` for scripts) |
| `claude attach <id>` / `logs <id>` / `stop <id>` / `respawn <id>` / `rm <id>` | Manage background sessions |
| `claude auto-mode defaults` | Print the built-in auto mode classifier rules |
| `claude purge [path]` | Delete all local Claude Code data for a project (`--dry-run` first) |
| `claude import codex --dry-run` | Import config from another coding agent |

## Headless examples

```bash
# One question, plain text answer
claude -p "What does the auth module do?"

# Pre-approve tools so no prompt blocks the run
claude -p "Run the test suite and fix any failures" --allowedTools "Bash,Read,Edit"

# Narrow Bash rules. The space before * matters: "git diff *" does not match "git diff-index"
claude -p "Look at my staged changes and create an appropriate commit" \
  --allowedTools "Bash(git diff *),Bash(git log *),Bash(git status *),Bash(git commit *)"

# JSON result; the text is in .result, the session id in .session_id
claude -p "Summarize this project" --output-format json | jq -r '.result'

# Structured output: read .structured_output (absent if the run failed or declined)
claude -p "Extract the main function names from auth.py" --output-format json \
  --json-schema '{"type":"object","properties":{"functions":{"type":"array","items":{"type":"string"}}},"required":["functions"]}' \
  | jq '.structured_output'

# Stream tokens as they arrive
claude -p "Write a poem" --output-format stream-json --verbose --include-partial-messages | \
  jq -rj 'select(.type == "stream_event" and .event.delta.type? == "text_delta") | .event.delta.text'

# Multi-step conversation from a script
session_id=$(claude -p "Start a review" --output-format json | jq -r '.session_id')
claude -p "Continue that review" --resume "$session_id"

# Unattended job: deny anything that would need a human
claude -p "Update the dependency pins and run the tests" --permission-mode auto --permission-prompts none

# CI: fast start without the host's hooks/plugins/CLAUDE.md (needs ANTHROPIC_API_KEY)
claude --bare -p "Summarize README.md" --allowedTools "Read"
```

`package.json` script example:

```json
{
  "scripts": {
    "lint:claude": "git diff main | claude -p \"you are a typo linter. report filename:line and the issue. return nothing else.\""
  }
}
```

In `-p` mode: `/skill-name` in the prompt is expanded; `/model sonnet`, `/effort high`, `/config verbose=true`, `/output-style <style>` accept arguments; terminal-only commands such as `/login` are not available.

Exit codes: 0 on success, non-zero on failure. SIGTERM gives exit code 143 and leaves the turn unfinished.

## Sessions

- Transcripts are JSONL files at `~/.claude/projects/<project>/<session-id>.jsonl`. `<project>` is the working directory path with non-alphanumeric characters replaced by `-`.
- The JSONL format is internal and changes between versions. Use `/export`, `claude -p --output-format json`, or the `transcript_path` field given to hooks and status line scripts instead of parsing it.
- Transcripts are deleted after 30 days by default (`cleanupPeriodDays` in settings).
- Name a session: `claude -n name`, `/rename name`, or `Ctrl+R` in the picker.
- Branch a session: `/branch [name]` inside a session, or `claude --continue --fork-session`.
- In a session: `/resume` switches session, `/clear` starts an empty context (old one stays resumable), `/compact [instructions]` summarizes, `/context` shows usage.
- Resume restores conversation, model and (from a terminal) permission mode. It does NOT restore these flags; pass them again: `--mcp-config`, `--plugin-dir`, `--add-dir`, `--settings`, `--fallback-model`, `--tools`, `--allowedTools`, `--disallowedTools`.
- Background Bash and Monitor tasks are not restored on resume.

## Worktrees

```bash
claude --worktree feature-auth   # or: claude -w feature-auth
```

- Creates `<repo>/.claude/worktrees/feature-auth/` on a new branch `worktree-feature-auth`. No name: Claude generates one.
- Base branch is the repository's DEFAULT branch from the remote (usually `main`), not your current branch. To branch from your current HEAD, set in settings: `{ "worktree": { "baseRef": "head" } }`. Only `"fresh"` (default) and `"head"` are allowed, not branch names.
- `claude -w '#123'` or a PR/MR URL fetches that pull request and branches from it.
- Add `.claude/worktrees/` to `.gitignore`.
- Gitignored files like `.env` are not copied. List them in a `.worktreeinclude` file at the project root (`.gitignore` syntax):

```text
.env
.env.local
config/secrets.json
```

- In a session, Claude can create/switch worktrees with the `EnterWorktree` / `ExitWorktree` tools.
- Subagents get their own worktree with `isolation: worktree` in their frontmatter.
- Cleanup on exit (interactive only): clean unnamed worktree is removed automatically; with changes, Claude asks keep or remove. Gitignored files do not count as changes and are lost on removal. `-p` runs never clean up: use `git worktree remove` (and `git worktree unlock` first if locked).
- "Yes, and don't ask again" approvals in a worktree are saved to the main checkout's `.claude/settings.local.json`.
- Interactive `--worktree` needs workspace trust in that directory first (run `claude` there once). `-p` skips the trust check.

## Scheduling

- `/loop 5m check the deploy` runs a prompt every 5 minutes while the session stays open. `/loop check the deploy` lets Claude choose the interval. Minimum interval 1 minute.
- Loops are session-scoped. For schedules that survive without an open session, use cloud scheduled tasks (`/schedule`) or Desktop scheduled tasks.

## Gotchas

- `--system-prompt` REPLACES the default prompt (drops tool guidance and safety rules). Use `--append-system-prompt` to keep Claude Code's behavior and add rules.
- The system prompt is recorded on the first request. On `--resume`/`--continue`, changed prompt flags apply only after compaction, unless you pass `--system-prompt-snapshot off`.
- Without `--bare`, `claude -p` runs the project's hooks and connects its `.mcp.json` servers even in an untrusted folder, with no trust dialog.
- `--bare` does not use your subscription login or keychain: set `ANTHROPIC_API_KEY` (or `apiKeyHelper` in `--settings`). Hooks never run in bare mode, even if passed with `--settings` or a plugin.
- Since 2.1.302, a `claude -p` run starts in Manual (default) mode when nothing sets a mode: calls needing approval are denied unless allowed by rules, a hook, or `--permission-prompt-tool`.
- `--allowedTools` only pre-approves; it does not restrict. To restrict, use `--tools` or `--disallowedTools`. `--tools` does not affect MCP tools; use `--disallowedTools "mcp__*"`.
- `claude -c` skips sessions created with `-p` or the Agent SDK. `claude -p --continue` includes them.
- Two processes resuming the same session write to one transcript; add `--fork-session` to keep both.
- `--max-turns`, `--max-budget-usd`, `--json-schema`, `--no-session-persistence` only work with `-p`.
- A `-p` run waits up to 10 minutes of idle time for background work (subagents, Monitor watches) before stopping it; change with `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS` (`0` = no cap).
