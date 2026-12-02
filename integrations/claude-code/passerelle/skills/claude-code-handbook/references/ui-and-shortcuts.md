# Interactive UI: keys, commands, keybindings, status line, output styles, rewind

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/interactive-mode, https://code.claude.com/docs/en/commands, https://code.claude.com/docs/en/keybindings, https://code.claude.com/docs/en/statusline, https://code.claude.com/docs/en/output-styles, https://code.claude.com/docs/en/checkpointing

## Keys you will be asked about

| Key | What it does |
| - | - |
| `Esc` | Interrupt Claude mid-turn (work done so far is kept), or close a dialog |
| `Esc` `Esc` | Empty prompt: open the rewind menu. Prompt has text: clear it (Up recalls it) |
| `Ctrl+C` | Interrupt; if idle, first press clears input, second press exits |
| `Ctrl+D` | Exit (press twice within 800 ms) |
| `Shift+Tab` | Cycle permission modes: default (labeled Manual) -> acceptEdits -> plan, then bypassPermissions and auto where available. `Alt+M` on some Windows setups |
| `Ctrl+B` | Move a running Bash command or agent to the background. In tmux press it twice |
| `Ctrl+O` | Toggle the transcript viewer (detailed tool calls) |
| `Ctrl+R` | Reverse search prompt history |
| `Ctrl+T` | Show/hide Claude's to-do checklist (not the background task list) |
| `Ctrl+G` or `Ctrl+X Ctrl+E` | Edit the prompt in your external editor |
| `Ctrl+S` | Stash the prompt; press again on an empty prompt to restore it |
| `Ctrl+L` | Redraw the screen (keeps conversation) |
| `Ctrl+V` (`Alt+V` on Windows/WSL) | Paste an image from the clipboard |
| `Ctrl+X Ctrl+K` | Stop all background subagents (press twice within 3 s) |
| `Ctrl+Enter` | Send queued messages now |
| `Alt+P` / `Option+P` | Switch model |
| `Alt+T` / `Option+T` | Toggle extended thinking (no effect on models that always think) |
| `Alt+O` / `Option+O` | Toggle fast mode |
| `Ctrl+Z` | Suspend to the shell (Unix); `fg` to resume |
| `?` on empty input | Shortcut help panel |

Multiline input: `\` then `Enter` (works everywhere), `Ctrl+J` (works everywhere), `Shift+Enter` (native in iTerm2, WezTerm, Ghostty, Kitty, Warp, Windows Terminal 1.25+; run `/terminal-setup` for others), `Option+Enter` on macOS with Option-as-Meta.

## Prompt prefixes

| Prefix | Meaning |
| - | - |
| `/` at start | Run a command or skill, e.g. `/compact` |
| `!` at start | Shell mode: run the command yourself, e.g. `! npm test`. Output goes into context and Claude responds to it. No approval needed |
| `@` | File path mention with autocomplete, e.g. `@src/auth.ts` |
| `:` | Emoji shortcode |

There is no documented `#` prefix in 2.1.334. To save a memory, ask Claude ("remember that tests need Redis") or use `/memory` to edit CLAUDE.md.

## Useful built-in commands

`/help`, `/config` (settings UI; `/config key=value` sets one), `/status`, `/model [model]`, `/effort [level]`, `/permissions`, `/hooks`, `/mcp`, `/plugin`, `/skills`, `/agents`, `/memory`, `/init` (create CLAUDE.md), `/compact [instructions]`, `/clear [name]`, `/context`, `/usage` (alias `/cost`), `/resume`, `/rename`, `/branch`, `/rewind` (alias `/undo`), `/diff`, `/export`, `/tasks` (alias `/bashes`), `/background`, `/add-dir`, `/output-style`, `/statusline`, `/keybindings`, `/theme`, `/tui [classic|fullscreen]`, `/doctor`, `/reload-plugins`, `/reload-skills`, `/loop`, `/schedule`, `/btw`, `/plan`, `/goal`.

- `/vim` was removed in 2.1.92. Turn vim mode on with `/config` -> Editor mode, or `"editorMode": "vim"` in settings.
- `/agents` now only prints a reminder: ask Claude to create a subagent, or edit `.claude/agents/` yourself.

## Vim mode

```json
{ "editorMode": "vim", "vimInsertModeRemaps": { "jj": "<Esc>" } }
```

Each remap key is exactly two characters and `"<Esc>"` is the only allowed target. `vimInsertModeRemaps` is read only from user settings, `--settings`, and managed settings (ignored in project settings). `Esc` enters NORMAL; `i a I A o O` enter INSERT; `v` / `V` start visual selection.

## Background tasks

- Ask Claude to run a command in the background, or press `Ctrl+B` while it runs.
- A foreground command that reaches its timeout moves to the background instead of being killed (unless it starts with `sleep`).
- Output goes to a file Claude can read. `/tasks` lists and stops background shells and subagents.
- Background tasks stop when Claude Code exits (unless you background the session with `/background`).
- Disable all of it with env var `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` (also removes `Ctrl+B`).

## Keybindings: `~/.claude/keybindings.json`

Run `/keybindings` to create/open it. Changes apply without restart.

```json
{
  "$schema": "https://www.schemastore.org/claude-code-keybindings.json",
  "$docs": "https://code.claude.com/docs/en/keybindings",
  "bindings": [
    {
      "context": "Chat",
      "bindings": {
        "ctrl+e": "chat:externalEditor",
        "ctrl+s": null,
        "meta+g": "command:compact"
      }
    }
  ]
}
```

- Top level: `bindings` array. Each block: `context` + a map of keystroke -> action. `null` unbinds a default.
- Contexts include: `Global`, `Chat`, `Autocomplete`, `Settings`, `Confirmation`, `Tabs`, `Help`, `Transcript`, `HistorySearch`, `Task`, `ThemePicker`, `Footer`, `MessageSelector`, `DiffDialog`, `ModelPicker`, `EffortSlider`, `Select`, `Plugin`, `Pane`, `Agents`, `Scroll`.
- Actions are `namespace:action`: `app:interrupt`, `app:toggleTodos`, `app:toggleTranscript`, `chat:submit`, `chat:newline`, `chat:cycleMode`, `chat:modelPicker`, `chat:thinkingToggle`, `chat:fastMode`, `chat:stash`, `chat:externalEditor`, `chat:imagePaste`, `chat:killAgents`, `command:<name>` (runs `/<name>`).
- Key syntax: `ctrl`, `shift`, `alt`/`opt`/`option`/`meta`, `cmd`/`super`/`win`, joined with `+`. Chords are space-separated: `"ctrl+k ctrl+s"` (each key within 3 s). Special keys: `escape`, `enter`, `tab`, `space`, `up`, `down`, `left`, `right`, `pageup`, `pagedown`, `home`, `end`, `backspace`, `delete`.
- Cannot be rebound: `Ctrl+C`, `Ctrl+D`, `Ctrl+M` (Enter), `Ctrl+[` (Escape), `Ctrl+I` (Tab), `Ctrl+H`.
- Text-editing shortcuts (`Ctrl+A`, `Ctrl+W`, `Alt+B`...) have no actions and cannot be remapped.
- Errors (bad JSON, `ctl+k`, `"ctrl+ k"` with a space, unknown action) are only written to the debug log: start with `claude --debug` to see them.

## Status line

Easiest: `/statusline show model name and context percentage with a progress bar` (Claude writes a script in `~/.claude/` and updates settings). Remove with `/statusline delete`.

Manual, in `~/.claude/settings.json` (or project settings):

```json
{
  "statusLine": {
    "type": "command",
    "command": "~/.claude/statusline.sh",
    "padding": 2,
    "refreshInterval": 5
  }
}
```

Optional fields: `padding` (default 0), `refreshInterval` (seconds, min 1; default is event-driven only), `hideVimModeIndicator` (true/false).

`~/.claude/statusline.sh` (make it executable with `chmod +x`):

```bash
#!/bin/bash
input=$(cat)
MODEL=$(echo "$input" | jq -r '.model.display_name')
DIR=$(echo "$input" | jq -r '.workspace.current_dir')
PCT=$(echo "$input" | jq -r '.context_window.used_percentage // 0' | cut -d. -f1)
echo "[$MODEL] ${DIR##*/} | ${PCT}% context"
```

The script receives JSON on stdin. Main fields: `model.id`, `model.display_name`, `workspace.current_dir`, `workspace.project_dir`, `workspace.added_dirs`, `cost.total_cost_usd`, `cost.total_duration_ms`, `cost.total_lines_added`, `cost.total_lines_removed`, `context_window.used_percentage`, `context_window.remaining_percentage`, `context_window.context_window_size`, `context_window.current_usage`, `effort.level`, `thinking.enabled`, `fast_mode`, `rate_limits.five_hour.used_percentage`, `session_id`, `session_name`, `transcript_path`, `version`, `output_style.name`, `vim.mode`, `agent.name`, `pr.number`, `worktree.name`, `worktree.branch`.

- Each printed line is a row. ANSI colors and OSC 8 links work. Width is in `$COLUMNS`.
- Runs at session start, after each assistant message, after `/compact`, on mode change, etc. Debounced 300 ms. Runs locally, costs no tokens.
- Output is shown only if the script exits 0 and prints something.
- Stays blank until the workspace trust dialog is accepted.

## Output styles

Built-ins: `Default` (no style), `Proactive`, `Concise`, `Explanatory`, `Learning`.

Switch: `/output-style concise`, or `/config` -> Output style (both save to `.claude/settings.local.json`), or set in settings:

```json
{ "outputStyle": "Explanatory" }
```

Custom style: a Markdown file in `~/.claude/output-styles/` (user) or `.claude/output-styles/` (project). The file name is the style name unless `name` is set.

```markdown
---
name: Diagrams first
description: Lead every explanation with a diagram
keep-coding-instructions: true
---
When explaining code, start with a Mermaid diagram, then explain in prose.
```

Frontmatter: `name`, `description`, `keep-coding-instructions` (default false), `force-for-plugin` (plugin styles only).

## Checkpoints and /rewind

- Every prompt creates a checkpoint of files Claude changed with its file-edit tools. Last 100 kept; survive resume; deleted after ~30 days.
- Open with `/rewind` (alias `/undo`) or `Esc` `Esc` on an empty prompt. Actions: Restore code and conversation, Restore conversation, Restore code, Summarize from here, Summarize up to here, Never mind.
- NOT tracked: files changed only by Bash commands (`rm`, `mv`, scripts, formatters), most subagent edits, symlinked/hard-linked files. Use git for those.
- Restoring code can overwrite changes you made yourself to a file Claude had edited. Commit first.
- Checkpoints are not version control.

## Gotchas

- `outputStyle` in settings is case-sensitive (`Explanatory`, not `explanatory`; a wrong value silently gives Default). `/output-style` ignores case.
- New or edited style files are read at startup: restart Claude Code after creating one.
- Custom output styles drop Claude Code's built-in coding instructions unless `keep-coding-instructions: true`.
- Output styles do not apply to subagents (only the main conversation and forks).
- Option/Alt shortcuts on macOS need "Option as Meta" in the terminal settings.
- `Ctrl+T` is the to-do list; background work is `/tasks`.
