# Plugins and marketplaces

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/plugins/overview.md, https://code.claude.com/docs/en/plugins/create.md, https://code.claude.com/docs/en/plugins/components.md, https://code.claude.com/docs/en/plugins/manifest-reference.md, https://code.claude.com/docs/en/plugins/install.md, https://code.claude.com/docs/en/plugins/create-marketplace.md, https://code.claude.com/docs/en/plugins/marketplace-reference.md, https://code.claude.com/docs/en/plugins/cli-reference.md, https://code.claude.com/docs/en/plugins/loading.md

## What a plugin is

A plugin is a directory of components that Claude Code loads as one unit: skills, commands, subagents, hooks, MCP servers, LSP servers, output styles, themes, monitors, workflows, executables. Every component is namespaced under the plugin `name` (skill `/my-plugin:review`, agent `my-plugin:reviewer`).

A **marketplace** is a catalog: a repository or directory with `.claude-plugin/marketplace.json` that lists plugins and where to fetch each. You add a marketplace once, then install plugins by `plugin-name@marketplace-name`.

Anthropic's official marketplace is **`claude-plugins-official`**. Claude Code adds it automatically the first time you start an interactive terminal session (unless policy blocks it). On a fresh machine from a script, add it first: `claude plugin marketplace add anthropics/claude-plugins-official`.

A plugin that has a hooks module (`modules` in `hooks/hooks.json`) is a **mod**. See mods.md.

## Layout

```text
my-plugin/                      <- plugin root (what you pass to --plugin-dir)
├── .claude-plugin/
│   └── plugin.json             <- manifest (ONLY this file goes here)
├── skills/review/SKILL.md      <- /my-plugin:review
├── commands/status.md          <- /my-plugin:status (older format)
├── agents/reviewer.md          <- subagent my-plugin:reviewer
├── hooks/hooks.json            <- hooks (same shape as settings "hooks", wrapped)
├── .mcp.json                   <- MCP servers
├── .lsp.json                   <- LSP servers
├── output-styles/terse.md      <- /output-style my-plugin:terse
├── themes/dracula.json
├── monitors/monitors.json
├── workflows/release-audit.js
├── bin/deploy-tool             <- on the Bash tool PATH while enabled
└── scripts/format.sh           <- anything else your hooks call
```

- The manifest is optional. Without it, the name comes from the marketplace entry, or from the directory name with `--plugin-dir`.
- A `CLAUDE.md` at the plugin root is **not** loaded. Put instructions in a skill.
- A `SKILL.md` at the plugin root (with no `skills/`) loads as a single skill. Set `name` in it.
- `bin/` comes after the user's PATH, so it cannot shadow `git` or `ls`.

## plugin.json

Only `name` is required (kebab-case; no spaces, `@`, `:`, or slashes).

```json
{
  "name": "deploy-tools",
  "displayName": "Deploy Tools",
  "version": "1.2.0",
  "description": "Deployment commands, a review agent, and a status monitor",
  "author": { "name": "Example Team", "email": "dev@example.com", "url": "https://example.com" },
  "homepage": "https://example.com/docs/deploy-tools",
  "repository": "https://github.com/example/deploy-tools",
  "license": "MIT",
  "keywords": ["deployment", "ci"],
  "defaultEnabled": true,
  "engines": { "claude-code": ">=2.1.323" },
  "dependencies": ["secrets-vault"],
  "skills": ["./extra-skills/"],
  "commands": {
    "about": { "content": "Explain what this plugin provides.", "description": "Describe this plugin" }
  },
  "agents": ["./agents/reviewer.md"],
  "hooks": "./config/extra-hooks.json",
  "mcpServers": {
    "deploy-api": { "command": "node", "args": ["${CLAUDE_PLUGIN_ROOT}/server.js"] }
  },
  "lspServers": "./.lsp.json",
  "outputStyles": "./styles/",
  "userConfig": {
    "api_token": { "type": "string", "title": "API token", "description": "Token for the API", "sensitive": true }
  }
}
```

Other documented keys: `$schema`, `metadata` (ignored), `network` (informational host list), `types` (mod `.d.ts`), `channels`, `workflows`, `experimental.themes`, `experimental.monitors`, `experimental.evals`. Directory-listing keys `icon`, `documentationUrl`, `supportUrl`, `privacyPolicyUrl`, `termsOfServiceUrl` are ignored by Claude Code.

Path rules:
- Every component path is relative to the plugin root and **must start with `./`** (`"commands/foo.md"` fails).
- A path must exist and stay inside the plugin root. `..` is rejected.
- `skills` **adds** to the default `skills/` scan. `commands`, `agents`, `outputStyles`, `workflows`, `experimental.themes`, `experimental.monitors` **replace** their default folder. `hooks`, `mcpServers`, `lspServers` **merge** with the default file.
- Unknown top-level keys are stripped (warning). Unknown keys inside `userConfig`, `channels`, `lspServers`, `monitors` entries are errors and the plugin does not load.
- `version` pins users to that version until you change the string. Omit it (in both manifest and marketplace entry) to let users follow git commits.

`userConfig` values: non-sensitive ones go to `pluginConfigs` in `settings.json`; `sensitive: true` goes to the OS credential store. Reference them as `${user_config.KEY}` (MCP/LSP config, exec-form hook `args`, skill and agent content) or as the env var `CLAUDE_PLUGIN_OPTION_<KEY>` in hooks. Shell-form hook commands reject `${user_config.*}`.

## Path variables

| Variable | Value |
| :- | :- |
| `${CLAUDE_PLUGIN_ROOT}` | Installed copy of this version, `~/.claude/plugins/cache/<marketplace>/<plugin>/<version>/`. Changes on every update: do not write state here |
| `${CLAUDE_PLUGIN_DATA}` | `~/.claude/plugins/data/<id>/`, kept across updates, deleted on final uninstall (unless `--keep-data`) |
| `${CLAUDE_PROJECT_DIR}` | Project root |

They resolve in hook `command`/`args`, MCP stdio `command`/`args`/`env`, MCP remote `url`/`headers`, LSP config, and skill/command/agent Markdown. They are **not** set in the environment of commands Claude runs with the Bash tool. In shell-form hooks, quote them: `"\"${CLAUDE_PLUGIN_ROOT}\"/scripts/format.sh"`.

## Components, short form

- **Hooks** `hooks/hooks.json` needs the top-level `"hooks"` wrapper:
  ```json
  { "hooks": { "PostToolUse": [ { "matcher": "Write|Edit",
      "hooks": [ { "type": "command", "command": "\"${CLAUDE_PLUGIN_ROOT}/scripts/format.sh\"" } ] } ] } }
  ```
  Plugin hooks fire on every event from session load, not only when the plugin's skills run.
- **MCP** `.mcp.json`: `{ "mcpServers": { "db": { "command": "node", "args": ["${CLAUDE_PLUGIN_ROOT}/server.js"] } } }`. Shows in `/mcp` as `plugin:my-plugin:db`; tools are named `mcp__plugin_my-plugin_db__<tool>` (use that in permission rules and hook matchers).
- **Agents** `agents/*.md`: supported frontmatter `name`, `description`, `model`, `effort`, `maxTurns`, `autoCompactWindow`, `tools`, `disallowedTools`, `skills`, `memory`, `background`, `omitClaudeMd`, `isolation` (`"worktree"` only), `color`. Ignored in plugin agents: `permissionMode`, `hooks`, `mcpServers`, `initialPrompt`. Subfolders add name segments: `agents/review/security.md` -> `my-plugin:review:security`.
- **LSP** `.lsp.json`: `{ "gopls": { "command": "gopls", "args": ["serve"], "extensionToLanguage": { ".go": "go" } } }` (no wrapper). The binary must already be on PATH.
- **Commands** `commands/db/migrate.md` -> `/my-plugin:db:migrate`. Older format; prefer skills.

## Develop and test without a marketplace

```bash
claude plugin validate ./my-plugin          # add --strict for CI
claude --plugin-dir ./my-plugin             # load for one session (repeatable; also .zip)
claude --plugin-url https://example.com/p.zip
claude plugin init my-tool                  # scaffold ~/.claude/skills/my-tool/, loads every session as my-tool@skills-dir
```

- Inside the session, run `/reload-plugins` after editing files.
- `--plugin-dir` takes a plugin root, not a marketplace root.
- `CLAUDE_CODE_PLUGIN_DIRS` (absolute paths) does the same as `--plugin-dir` when you cannot pass a flag.
- A session-only plugin appears as `<name>@inline`; it wins over an installed plugin of the same name.
- Debug: `/plugin` -> Installed tab (components found) and Errors tab; `claude plugin list`; `claude plugin details <name>`.

## Install scopes and settings

| Scope | Written to |
| :- | :- |
| user (default for CLI) | `enabledPlugins` in `~/.claude/settings.json` |
| project | `.claude/settings.json` (commit it; each collaborator still installs once) |
| local | `.claude/settings.local.json` |
| managed | managed settings; users cannot change it |

Precedence: local over project over user. To opt out of a project-enabled plugin, set it to `false` in `.claude/settings.local.json` (setting `false` in user settings does not override the project).

```json
{
  "enabledPlugins": {
    "code-formatter@team-tools": true,
    "experimental-features@personal": false
  },
  "extraKnownMarketplaces": {
    "team-tools": { "source": { "source": "github", "repo": "acme-corp/claude-plugins" }, "autoUpdate": true },
    "security-plugins": { "source": { "source": "git", "url": "https://git.example.com/security/plugins.git" } }
  }
}
```

`extraKnownMarketplaces` in a repository's settings is honored only after the user accepts the workspace trust dialog.

## Commands

In the shell (`claude plugin ...`):

| Command | Notes |
| :- | :- |
| `install <plugin>[@<mkt>] [-s user\|project\|local] [--marketplace <source>] [--config k=v] [-y]` | Alias `i`. Default scope user |
| `uninstall <plugin> [-s scope] [--keep-data] [--prune]` | Aliases `remove`, `rm` |
| `enable <plugin>` / `disable [plugin]` | Act on the most specific scope that lists it |
| `update <plugin>` | Restart or `/reload-plugins` to apply |
| `list [--json]` | Installed plugins with version, scope, status |
| `details <name>` | Component inventory and token cost |
| `validate <path> [--strict] [--json]` | Plugin, marketplace, or a skills/agents/commands directory |
| `init <name>`, `configure <plugin>`, `prune`, `tag`, `eval`, `test` | `test` runs a mod's tests |
| `marketplace add <source> [--scope] [--sparse paths]` | `owner/repo[#ref]`, git URL, `https://.../marketplace.json`, `./dir`, `./file.json` |
| `marketplace list` / `remove <name>` / `update [name]` | Removing a marketplace uninstalls its plugins |

In a session: `/plugin` (tabs Discover, Installed, Marketplaces, Errors), `/plugin install <plugin>@<mkt>` (opens details, you pick the scope), `/plugin enable|disable|uninstall|configure <plugin>`, `/plugin marketplace add|list|update|remove`, `/plugin validate <path>`, `/reload-plugins [--force]`. `/plugin` does not work in `claude -p`; use the shell commands.

## marketplace.json

Required: `name`, `owner` (with `name`), `plugins` (each with `name` and `source`).

```json
{
  "name": "my-marketplace",
  "description": "Plugins for my team",
  "owner": { "name": "Example Team" },
  "plugins": [
    { "name": "my-first-plugin", "source": "./plugins/my-first-plugin", "description": "Greeting plugin" },
    { "name": "formatter", "source": { "source": "github", "repo": "your-org/formatter", "ref": "v2.0.0" } },
    { "name": "mono-tool", "source": { "source": "git-subdir", "url": "your-org/monorepo", "path": "tools/mono-tool" } },
    { "name": "gl-tool", "source": { "source": "url", "url": "https://gitlab.example.com/g/gl-tool.git", "ref": "main" } },
    { "name": "npm-tool", "source": { "source": "npm", "package": "@scope/npm-tool", "version": "^2.0.0" } },
    { "name": "zip-tool", "source": { "source": "archive", "url": "https://artifacts.example.com/zip-tool.zip", "sha256": "<64 hex>" } }
  ]
}
```

Plugin source types: relative path (`./...`, from the marketplace root, the folder that contains `.claude-plugin/`), `github` (`repo`, `ref`, `sha`), `url` (any git URL), `git-subdir` (`url`, `path`), `npm` (`package`, `version`, `registry`; install scripts never run), `archive` (`url`, `sha256`), `command` (`command`, `timeout`, `mode`). Entries also accept `version`, `category`, `tags`, `strict` (default `true`), `dependencies`, `engines`, `defaultEnabled`, `displayName`, and any `plugin.json` field. Optional top-level keys: `version`, `metadata.pluginRoot`, `forceRemoveDeletedPlugins`, `renames`, `allowCrossMarketplaceDependenciesOn`.

Test loop: `claude plugin validate ./my-marketplace`, then `claude plugin marketplace add ./my-marketplace`, then `claude plugin install my-first-plugin@my-marketplace`.

## Gotchas

- Only `plugin.json` goes in `.claude-plugin/`. `skills/`, `hooks/` etc. placed there do not load, with no obvious error.
- Installed marketplace plugins are **copied into the cache**. Anything outside the plugin folder (`../shared`) is missing at runtime. Symlinks that leave the plugin are rejected.
- Keep the marketplace entry `name` equal to the `plugin.json` `name`. The entry name is the install id and the `enabledPlugins` key; the manifest name is the skill prefix.
- Relative `source` paths do not work when the marketplace was added by direct `marketplace.json` URL (only that file is fetched).
- A hook in both settings and the plugin runs twice: hooks have no namespace.
- A plugin enabled in project settings is not downloaded automatically for collaborators.
- Reserved marketplace names include `claude-plugins-official`, `claude-code-plugins`, `anthropic-plugins`, `inline`, `builtin`, `skills-dir`, `synced`, and anything starting with `claudeai-`. Plugin names starting with `claude-`, `anthropic-`, or `cc-plugin-` fail `claude plugin validate`.
- Auto-update is on by default only for official Anthropic marketplaces; third-party and local marketplaces default to off.
- `userConfig` prompts appear only when installing through `/plugin`; with `--plugin-dir` run `/plugin configure <name>`.
- Plugin skills ignore `skillOverrides`; manage them via `/plugin`.
