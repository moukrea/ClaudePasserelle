# Memory: CLAUDE.md, AGENTS.md, rules, auto memory

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/memory.md and https://code.claude.com/docs/en/claude-directory.md

Claude Code starts every session with an empty context. Two things carry knowledge across sessions:

- **CLAUDE.md files**: instructions the user writes. Loaded every session.
- **Auto memory**: notes Claude writes for itself in `~/.claude/projects/<project>/memory/`.

Both are context, not enforced rules. To block an action no matter what the model decides, use a
`PreToolUse` hook or a `permissions.deny` rule instead (see hooks.md and settings-and-permissions.md).

## Where CLAUDE.md files live

Listed in load order, broadest first. Later files appear later in context.

| Scope | Location | Shared with |
| - | - | - |
| Managed policy | Linux/WSL: `/etc/claude-code/CLAUDE.md`; macOS: `/Library/Application Support/ClaudeCode/CLAUDE.md`; Windows: `C:\Program Files\ClaudeCode\CLAUDE.md` | Everyone on the machine |
| User | `~/.claude/CLAUDE.md` | Only you, all projects |
| Project | `./CLAUDE.md` or `./.claude/CLAUDE.md` | Team, via git |
| Local | `./CLAUDE.local.md` (add it to `.gitignore`) | Only you, this project |

How they load:

- Claude Code loads `CLAUDE.md` and `CLAUDE.local.md` from the working directory **and every parent
  directory** at launch. They are all concatenated. Nothing overrides anything.
- Order: from the filesystem root down to the working directory. In each directory, `CLAUDE.local.md`
  comes after `CLAUDE.md`.
- `CLAUDE.md` files in **subdirectories** load on demand, the first time Claude reads, writes or edits
  a file in that subdirectory (a `cat`/`head` of one file through Bash also counts as a read).
- Files from `--add-dir` directories are NOT loaded unless `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1`.
- Block-level HTML comments (`<!-- note -->`) are stripped before injection (not inside code blocks).
- CLAUDE.md content is sent as a user message after the system prompt, not inside the system prompt.
  For system-prompt-level text, use `--append-system-prompt` at launch.

Check what loaded: run `/context all` and look under **Memory files**. Open or create files with `/memory`.
Generate a starter file with `/init` (it suggests improvements if a CLAUDE.md already exists).

## Imports with @path

```text
See @README for the overview and @package.json for npm scripts.

# Additional instructions
- git workflow @docs/git-instructions.md
- @~/.claude/my-project-instructions.md
```

- Relative paths resolve from the file that contains the import, not from the working directory.
- Imports can nest, at most 4 hops deep.
- A path with spaces needs a backslash before each space: `@Design\ Docs/api.md`. Quoted paths are not imported.
- `@path` inside backticks or a code block is NOT imported. Use backticks to mention a path literally.
- Imports outside the working directory (external imports) in a project file trigger a one-time
  approval dialog. If the user declines, they stay disabled.
- Imports do not save context: the imported file loads together with the file that imports it.

## Rules: .claude/rules/

Topic files, one per subject. All `.md` files are found recursively.

```text
your-project/
└── .claude/
    ├── CLAUDE.md
    └── rules/
        ├── code-style.md
        ├── testing.md
        └── frontend/react.md
```

- A rule without frontmatter loads at launch, same priority as `.claude/CLAUDE.md`.
- A rule with `paths` loads only when Claude reads/writes/edits a matching file:

```markdown
---
paths:
  - "src/api/**/*.ts"
  - "src/**/*.{ts,tsx}"
---

# API rules
- Every endpoint validates its input.
```

- `paths` is the only frontmatter field a rule reads. Other fields are ignored.
- Patterns are relative to the folder that contains the rule's `.claude` folder (project rules) or
  to the primary working directory (user rules).
- User-level rules: `~/.claude/rules/*.md`, loaded before project rules, for every project.
- Symlinks into `.claude/rules/` work; a target outside the working directory needs the
  external-import approval.

## AGENTS.md

Claude Code reads `AGENTS.md` (Claude Code 2.1.277 and later), with this default:

| Repository has | Claude reads |
| - | - |
| `AGENTS.md`, and no `CLAUDE.md`/`.claude/CLAUDE.md`/`CLAUDE.local.md` in the working dir or above | `AGENTS.md` |
| `AGENTS.md` and one of those CLAUDE files | Only the CLAUDE files |
| A `CLAUDE.md` that contains `@AGENTS.md` | Both, through the import |

- `~/.claude/CLAUDE.md`, the managed CLAUDE.md and `.claude/rules/` do not count for that check.
- Not read: `AGENTS.local.md`, `AGENTS.override.md`, anything under `.agents/`.
- Change it in `/config` > **Project instructions**: `claude-md-or-agents-md` (default),
  `claude-md-and-agents-md`, `claude-md`, `managed-only`. Or in `~/.claude/settings.json`:

```json
{
  "pluginConfigs": {
    "cc-plugin-agents-md@builtin": {
      "options": { "instructionFiles": "claude-md-and-agents-md" }
    }
  }
}
```

That `pluginConfigs` entry is ignored in project and local settings files.

The portable way to share one file with other agents: a `CLAUDE.md` next to it containing:

```markdown
@AGENTS.md

## Claude Code
Use plan mode for changes under `src/billing/`.
```

## Auto memory

- On by default in local sessions. Toggle in `/memory` (writes `autoMemoryEnabled` to `~/.claude/settings.json`).
- Off for one project: `{ "autoMemoryEnabled": false }` in that project's settings. Off everywhere by
  env: `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`.
- Location: `~/.claude/projects/<project>/memory/`. `<project>` comes from the git repository, so all
  worktrees and subdirectories of one repo share it. Machine-local, never synced.
- Move it: `{ "autoMemoryDirectory": "~/my-memory" }` (absolute path or starting with `~/`).

```text
~/.claude/projects/<project>/memory/
├── MEMORY.md            # index, one line per memory, loaded at session start
├── user_role.md         # one memory per file, read on demand
└── feedback_testing.md
```

- Only the first **200 lines or 25 KB** of `MEMORY.md` load at session start. Topic files are read on demand.
- Memory types recorded in frontmatter `type`: `user`, `feedback`, `project`, `reference`.
- "Remember that we use pnpm" goes to auto memory. To put it in CLAUDE.md, say "add this to CLAUDE.md".
- Subagents do not get the main auto memory (a fork does). A subagent can have its own with the
  `memory` frontmatter field (stored under `.claude/agent-memory/<agent-name>/` or `~/.claude/agent-memory/`).

## Settings that touch memory

```json
{
  "claudeMdExcludes": [
    "**/monorepo/CLAUDE.md",
    "/home/user/monorepo/other-team/.claude/rules/**"
  ],
  "autoMemoryEnabled": true,
  "autoMemoryDirectory": "~/my-memory"
}
```

- `claudeMdExcludes`: glob patterns against absolute paths; arrays merge across settings layers;
  cannot exclude the managed CLAUDE.md. Good place: `.claude/settings.local.json`.
- `claudeMd` (string) puts CLAUDE.md content directly in managed settings. Ignored in user/project/local settings.

## Gotchas

- There is no file called `MEMORY.md` in the project for CLAUDE.md. Instructions go in `CLAUDE.md`;
  `MEMORY.md` is only the auto memory index under `~/.claude/projects/...`.
- Keep each CLAUDE.md under about 200 lines. A file over 4 MiB is skipped entirely.
- On-demand files (subdirectory CLAUDE.md, path-scoped rules) are cut at a per-file size limit
  (40,000 characters with a 200K context window); Claude gets only the start plus a note to read the rest.
- Adding a `CLAUDE.local.md` to a repo that relies on `AGENTS.md` stops `AGENTS.md` from loading
  (unless Project instructions is `claude-md-and-agents-md`).
- Editing the project-root or user CLAUDE.md mid-session changes nothing in the running session: the
  files are read at session start and held in memory. Run `/clear` or `/compact`, or restart.
  (Source: https://code.claude.com/docs/en/prompt-caching.md)
- After `/compact`, the project-root CLAUDE.md is re-read from disk. Instructions given only in chat
  can be lost; nested CLAUDE.md and path rules reload when matching files are touched again.
- Two contradictory instructions (user vs project, CLAUDE.md vs rule): the model may follow either.
  Neither overrides the other.
- A gitignored `CLAUDE.local.md` exists only in the worktree where it was created; import a file from
  `~` to share personal notes across worktrees.
- Debug which files load and why with the `InstructionsLoaded` hook (it does not fire for an
  `AGENTS.md` read directly through the setting).
