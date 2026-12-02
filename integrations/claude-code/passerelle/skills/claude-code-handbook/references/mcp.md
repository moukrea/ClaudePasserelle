# MCP servers

As of Claude Code 2.1.334. Source: https://code.claude.com/docs/en/mcp (also https://code.claude.com/docs/en/env-vars, https://code.claude.com/docs/en/permissions#mcp) and `claude mcp --help`.

MCP (Model Context Protocol) servers give Claude Code extra tools, resources and prompts.
You add a server with the `claude mcp` command in a normal shell (not inside a session),
or by writing JSON in `.mcp.json` / `~/.claude.json`. Inside a session, `/mcp` shows status and runs sign-in.

## Transports

| Transport | Use for | How to add |
| - | - | - |
| `http` (alias `streamable-http` in JSON) | Remote servers. Recommended. | `claude mcp add --transport http ...` |
| `sse` | Old remote servers. **Deprecated**: use `http`. `--transport http` falls back to SSE automatically. | `claude mcp add --transport sse ...` |
| `stdio` | A local process (npx, uvx, a binary, a script) | `claude mcp add ... -- <command> [args]` |
| `ws` | Remote WebSocket servers that push events | Only JSON (`add-json` or `.mcp.json`); `--transport` does not accept `ws` |

`claude mcp add --help` says `--transport` defaults to `stdio`. So always pass `--transport http` for a URL.

## `claude mcp add`: exact syntax

```bash
# Remote HTTP server
claude mcp add --transport http notion https://mcp.notion.com/mcp

# Remote HTTP server with a header (repeat --header / -H for more)
claude mcp add --transport http secure-api https://api.example.com/mcp \
  --header "Authorization: Bearer your-token"

# Local stdio server: everything after -- is the server command, passed untouched
claude mcp add --env AIRTABLE_API_KEY=YOUR_KEY --transport stdio airtable \
  -- npx -y airtable-mcp-server

# Choose the scope (local is the default)
claude mcp add --transport http stripe --scope user https://mcp.stripe.com
```

Form: `claude mcp add [options] <name> <commandOrUrl> [args...]`.
Options: `-t/--transport`, `-s/--scope local|project|user`, `-e/--env KEY=value`, `-H/--header "Name: value"`,
`--client-id`, `--client-secret` (prompts, or reads `MCP_CLIENT_SECRET`), `--callback-port`.

Rules:
- For stdio, put `--` before the server command. Without it, flags like `--port` or `-y` are read as Claude's own options.
- `--env` takes several `KEY=value` pairs. If the server name comes right after `--env`, it is read as another pair and rejected. Put another option (such as `--transport stdio`) between `--env` and the name.
- Server names may contain only letters, numbers, `-` and `_`.
- Reserved names are rejected: `workspace`, `claude-in-chrome`, `computer-use`, `Claude Preview`, `Claude Browser`.

## Other `claude mcp` commands

```bash
claude mcp add-json <name> '<json>'           # add from a JSON object (see below)
cat server.json | claude mcp add-json <name> -   # read JSON from stdin (v2.1.327+)
claude mcp add-from-claude-desktop            # import from Claude Desktop (macOS and WSL only)
claude mcp list                               # all servers with health status
claude mcp get <name>                         # one server's details
claude mcp remove <name>                      # add --scope <scope> if the name is in several scopes
claude mcp login <name>                       # OAuth sign-in from the shell (--no-browser to print the URL)
claude mcp logout <name>                      # clear stored OAuth credentials
claude mcp reset-project-choices              # forget approve/reject choices for .mcp.json servers
claude mcp serve                              # run Claude Code itself as a stdio MCP server
```

`add-json` examples:

```bash
claude mcp add-json weather-api '{"type":"http","url":"https://api.weather.com/mcp","headers":{"Authorization":"Bearer token"}}'
claude mcp add-json local-weather '{"type":"stdio","command":"/path/to/weather-cli","args":["--api-key","abc123"],"env":{"CACHE_DIR":"/tmp"}}'
claude mcp add-json events-server '{"type":"ws","url":"wss://mcp.example.com/socket","headers":{"Authorization":"Bearer YOUR_TOKEN"}}'
```

If you copy an `mcpServers` block written for another client (Claude Desktop, Cursor), pass only the inner object
for one server to `add-json`, not the `mcpServers` wrapper.

## Scopes: where each server is stored

| Scope | Loads in | Shared with team | Stored in |
| - | - | - | - |
| `local` (default) | Current project only | No | `~/.claude.json`, under `projects["/abs/path"].mcpServers` |
| `project` | Current project only | Yes, commit the file | `.mcp.json` at the project root |
| `user` | All your projects | No | `~/.claude.json` (not under a project entry) |

MCP "local" scope is NOT `.claude/settings.local.json`. It lives in `~/.claude.json` in your home directory.

Local scope result in `~/.claude.json`:

```json
{
  "projects": {
    "/path/to/your/project": {
      "mcpServers": {
        "stripe": { "type": "http", "url": "https://mcp.stripe.com" }
      }
    }
  }
}
```

Precedence when the same server is defined twice (whole entry wins, no field merge):
1. local, 2. project, 3. user, 4. plugin-provided servers, 5. claude.ai connectors.
A server from the managed setting `managedMcpServers` ranks above all of these.

## `.mcp.json` shape

```json
{
  "mcpServers": {
    "shared-server": {
      "type": "http",
      "url": "https://example.com/mcp"
    },
    "api-server": {
      "type": "http",
      "url": "${API_BASE_URL:-https://api.example.com}/mcp",
      "headers": { "Authorization": "Bearer ${API_KEY}" }
    },
    "local-tool": {
      "command": "npx",
      "args": ["-y", "some-mcp-package"],
      "env": { "TOKEN": "${MY_TOKEN}" },
      "timeout": 120000
    },
    "core-tools": {
      "type": "http",
      "url": "https://mcp.example.com/mcp",
      "alwaysLoad": true
    }
  }
}
```

Fields: `type` (`stdio` | `http` | `sse` | `ws`), `command`, `args`, `env` (stdio); `url`, `headers`, `headersHelper` (remote);
`timeout` (ms per tool call, values below 1000 ignored); `alwaysLoad` (true = skip tool search for this server; false = keep all its tools deferred).

Environment variable expansion works in `command`, `args`, `env`, `url`, `headers`:
- `${VAR}` expands to the value of `VAR`.
- `${VAR:-default}` uses `default` when `VAR` is unset. A variable set to an empty string counts as set.
- An unset variable with no default stays as literal `${VAR}` text, with a warning in `claude mcp list`.

`headersHelper` is a command whose JSON output is merged into the headers at connect time:

```json
{ "mcpServers": { "internal-api": { "type": "http", "url": "https://mcp.internal.example.com",
  "headersHelper": "/opt/bin/get-mcp-auth-headers.sh" } } }
```

## Project-scope approval and trust

- In an interactive session, Claude Code asks you to approve each server from `.mcp.json` before using it.
  Until then `claude mcp list` shows `⏸ Pending approval (run claude to approve)`.
- In `claude -p`, the Agent SDK and cloud sessions there is no prompt: project servers load without asking.
  To keep one out, list it in `disabledMcpjsonServers`, or use `--strict-mcp-config` with `--mcp-config`.
- Settings keys: `enableAllProjectMcpServers` (true), `enabledMcpjsonServers` (list), `disabledMcpjsonServers` (list).
  If these are committed in the project's `.claude/settings.json`, they are ignored until you trust the folder.
- `/mcp` toggles write `disabledMcpServers` / `enabledMcpServers` per project in `~/.claude.json`. These are different keys from the `...McpjsonServers` ones.

## Authentication (OAuth)

```bash
claude mcp add --transport http sentry https://mcp.sentry.dev/mcp
```
Then inside Claude Code run `/mcp`, pick the server, and sign in in the browser.
Or from the shell: `claude mcp login sentry`. Tokens are stored and refreshed automatically.
`claude -p` has no `/mcp` panel: sign in interactively first.
If you set your own `Authorization` header and the server rejects it, Claude Code reports a failed connection; it does not fall back to OAuth.

## Using MCP inside a session

- Tool names: `mcp__<server>__<tool>`, for example `mcp__github__get_issue`.
  Characters outside `A-Z a-z 0-9 _ -` in the server name become `_`.
- Plugin servers: `mcp__plugin_<plugin-name>_<server-name>__<tool>`, for example `mcp__plugin_my-plugin_database-tools__query`.
- Connectors fetched from claude.ai: `mcp__claude_ai_<server>__<tool>`.
- Permission rules: `mcp__puppeteer` or `mcp__puppeteer__*` = all tools of that server; `mcp__puppeteer__puppeteer_navigate` = one tool.
  Allow-rule globs must start with a literal `mcp__<server>__`. `"mcp__*"` works in deny/ask, but is skipped in allow.
- Resources: type `@` and pick, or write `@server:protocol://resource/path`, for example `Can you analyze @github:issue://123?`
  (In `claude -p` a resource mention stays plain text.)
- Prompts become commands: `/mcp__github__list_prs`, `/mcp__github__pr_review 456`. The `/` menu lists them as `/servername:promptname (MCP)`.

## Limits and environment variables

| Variable | Meaning | Default |
| - | - | - |
| `MCP_TIMEOUT` | Server startup (connect) timeout, ms | 30000 |
| `MCP_TOOL_TIMEOUT` | Tool execution timeout, ms (per-server `timeout` overrides) | 100000000 (about 28 h) |
| `MAX_MCP_OUTPUT_TOKENS` | Max tokens in a tool result; warning shown above 10,000 | 25000 |
| `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT` | Abort a call with no response/progress for this long, ms; `0` = off | 5 min network, 30 min stdio |
| `CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS` | Move a long main-conversation call to a background task after this; `0` = off | 2 minutes |
| `ENABLE_TOOL_SEARCH` | `true`, `false`, `auto`, `auto:N` (percent of context) | on (deferred) |

- Text results over 50,000 characters (or over the token limit) are saved to a file and Claude gets the path instead.
- Tool search is on by default: only tool names load at start; full definitions load on demand through the `ToolSearch` tool.
  Set `ENABLE_TOOL_SEARCH=false` to load all MCP tools upfront. Behind a gateway (`ANTHROPIC_BASE_URL`), the gateway must
  forward `defer_loading` and `tool_reference`; Claude Code retries without tool search after a 400/422 (v2.1.305+).

## Plugin-provided servers

A plugin declares servers in `.mcp.json` at the plugin root, or inline under `mcpServers` in `.claude-plugin/plugin.json`:

```json
{
  "mcpServers": {
    "database-tools": {
      "command": "${CLAUDE_PLUGIN_ROOT}/servers/db-server",
      "args": ["--config", "${CLAUDE_PLUGIN_ROOT}/config.json"],
      "env": { "DB_URL": "${DB_URL}" }
    }
  }
}
```

They start when the plugin is enabled. Add or remove them by installing/uninstalling the plugin, not with `claude mcp`.
Placeholders: `${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}`, `${CLAUDE_PROJECT_DIR}`.

## Managed (organization) MCP

Admins can deploy `managed-mcp.json`, provide servers with `managedMcpServers`, and restrict with
`allowedMcpServers` / `deniedMcpServers`. See https://code.claude.com/docs/en/managed-mcp

## Gotchas

- A JSON entry with `url` but no `type` is an error: no `type` means stdio. Add `"type": "http"` (or `sse` / `ws`).
- `claude mcp add name https://...` without `--transport http` treats the URL as a stdio command.
- Forgetting `--` before a stdio command makes Claude Code eat the server's flags.
- In a remote server's `url` / `headers`, credential variables such as `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`,
  `AWS_BEARER_TOKEN_BEDROCK`, `NPM_TOKEN`, `HTTPS_PROXY` always expand to empty (a `:-default` is ignored). Copy the value into your own variable name.
- For stdio servers, `CLAUDE_PROJECT_DIR` is set in the server's environment. To use it in `command`/`args` of `.mcp.json`
  or `~/.claude.json`, write `${CLAUDE_PROJECT_DIR:-.}` (plugins can write `${CLAUDE_PROJECT_DIR}` directly).
- A permission rule like `mcp__server__tool(arg)` with parentheses is skipped when loaded from settings.
- A hook matcher on the bare server key (`mcp__database-tools__.*`) never fires for a plugin server; use the `mcp__plugin_...` name.
- Running `claude mcp add` again with the same name and scope fails ("already exists"). Remove first.
- `claude mcp remove` deletes stored tokens but does not revoke them; run `claude mcp logout <name>` first to revoke.
- Same name in several scopes with different endpoints gives a warning; keep one with `claude mcp remove <name> --scope <scope>`.
