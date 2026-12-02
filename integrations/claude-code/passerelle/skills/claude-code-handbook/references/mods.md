# Mods (hooks modules)

As of Claude Code 2.1.334. Source: bundled plugin-authoring skill (Claude Code 2.1.334: `reference.md`, `look.md`, `types/claude-code.d.ts`) and
https://code.claude.com/docs/en/plugins/mods/overview, .../mods/create, .../mods/reference, .../mods/events, .../mods/api, .../mods/test, .../mods/troubleshoot, .../mods/admin

## What a mod is

A mod is a **plugin** whose `hooks/hooks.json` has a `modules` key. That key names one JavaScript or TypeScript file, the
**hooks module**. The module exports `register(on, options)`. Each `on(...)` call adds a handler (the docs call it a "hook")
that Claude Code runs **inside its own process** when an event happens.

Do not confuse the two kinds of hooks:
- **Settings hook**: a shell command, HTTP request or prompt configured in `settings.json` (see `hooks.md`). Runs outside Claude Code.
- **Mod hook**: a function in a hooks module. Runs inside Claude Code and can draw in the interface.

Mods are on by default (terminal v2.1.287+). They run in the CLI, the Desktop app Code tab and the VS Code extension.
In `claude -p` and the Agent SDK the hooks run, but nothing is drawn.

## What a mod can do

- **Tool calls**: `tool.call` sees every tool call (subagents and MCP tools included). It can let it run (`next(e)`), change its arguments, refuse it (`{ deny: 'reason' }`), answer it without running the tool (`{ result }`), or read the result after `await next(e)`.
- **Prompts and turns**: rewrite or drop a submitted prompt (`prompt.submit`), follow a turn (`turn.step`), change system prompt sections (`prompt.section`), change tool descriptions (`tool.describe`), send one request to another model.
- **Interface**: `ui.render` draws a `Pane` beside the transcript, a band `AbovePrompt`, or changes what Claude Code draws (`Spinner`, `ToolUse`, `UserMessage`...). Also toasts (`$.ui.toast`), transcript lines (`$.ui.log`), and Desktop/mobile themes (`$.theme.set`).
- **Slash commands**: `$.command.register` + a `command.run` hook. Runs your code at once, with no Claude turn.
- **Tools for Claude**: `$.tool.register`. Claude sees the tool as `mcp__<plugin-name>__<tool-name>`.
- **Other API namespaces on `$`**: `$.model.complete` / `$.model.fork` (bills to the user's plan or key), `$.fs`, `$.process`, `$.http.fetch`, `$.store` (persisted JSON, 4 MiB), `$.state`, `$.clock`, `$.session`, `$.agent`, `$.mcp`.
- **Subagents**: `agent.spawn` fires when a subagent starts; it can choose its model.
- **Settings hook events**: hookable as `classic.<Event>`, such as `classic.Stop`.

The full, exact list of events and methods is the type declaration file. Claude Code writes it into the mod's
`.claude-plugin/types/claude-code/index.d.ts` when it loads the mod from `--plugin-dir` in an interactive session.
Public copy: https://github.com/anthropics/claude-code/blob/main/mods/types/claude-code.d.ts

## File layout (minimal mod)

```text
first-mod/
├── .claude-plugin/
│   └── plugin.json        # normal plugin manifest; mods add no required fields
└── hooks/
    ├── hooks.json         # { "modules": ["./register.js"] }
    └── register.js        # the hooks module
```

`hooks/hooks.json`. `modules` is an array with **one** path, relative to `hooks.json`. The same file may also hold settings hooks under `hooks`:

```json
{
  "description": "The first-mod hooks module",
  "modules": ["./register.js"]
}
```

`hooks/register.js`. This one counts tool calls, shows the count beside the spinner, and adds `/tally`:

```javascript
let calls = 0

export function register(on) {
  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'tally', description: 'Show how many tool calls Claude has made' })
    return next(e)
  })

  on('tool.call', async ($, e, next) => {
    calls += 1
    $.ui.invalidate('ui.render')   // ask for a redraw
    return next(e)                 // let the tool run as usual
  })

  on('command.run', { command: 'tally' }, async () => {
    return { text: 'Claude has made ' + calls + ' tool calls since this mod loaded' }
  })

  on('ui.render', { component: 'Spinner' }, async ($, e, next) => {
    return next({ ...e, props: { ...e.props, suffix: ' · tool calls: ' + calls + '…' } })
  })
}
```

Every hook gets `($, e, next)`:
- `$`: the mods API. The only way to draw, read files, run processes, use the network or call a model.
- `e`: the event as plain data. For a tool call, `e.tool` is the tool name and its arguments are fields of `e` (`e.command` for Bash).
- `next(e)`: passes the event to the next mod, then to Claude Code. Not calling `next` means your hook answers the event.

The optional second argument to `on` is a matcher (filter): `{ tool: 'Bash' }`, `{ tool: ['Edit', 'Write'] }`, `{ command: 'tally' }`, `{ component: 'Spinner' }`.
`register`'s second argument, `options`, holds the manifest's `userConfig` values, with defaults filled in.

## Load, validate, test

```bash
claude --plugin-dir ./first-mod             # load for one session; hot-reloads on save in interactive mode
claude -p "/tally" --plugin-dir ./first-mod # quick non-interactive check
claude plugin validate ./first-mod          # static check: manifest + hooks module source
claude plugin validate --json ./first-mod   # same report as JSON; --strict makes warnings fail
claude plugin test ./first-mod              # runs every *.test.ts / *.test.tsx; default dir is the current one
```

`claude plugin validate` prints what the module hooks and calls, for example:

```text
  ❯ ./register.js hooks: session.start, tool.call, command.run{command=tally}, ui.render{component=Spinner}
  ❯ ./register.js calls: $.command.register, $.ui.invalidate
✔ Validation passed
```

A test imports its kit from `claude-code/testing` (`test`, `expect`, `mock`) and runs with no session, sign-in or network:

```typescript
import { expect, test } from 'claude-code/testing'

test('/tally counts tool calls', async ($, on) => {
  on('tool.call', () => ({ result: 'ok' }))   // stand in for Claude Code, so no tool runs
  await $.tool.call({ tool: 'Bash', command: 'ls' })
  const answer = await $.command.run({ command: 'tally', args: '' })
  expect(answer.text).toBe('Claude has made 1 tool calls since this mod loaded')
})
```

Install for real like any plugin: `claude plugin install <plugin>@<marketplace>` or `/plugin install ...`, then `/reload-plugins`
in an open session. `/plugin` shows a line such as `1 mod active · first-mod`. Debug with `claude --debug`.

## Turning mods off; admin controls

- One mod: disable or uninstall its plugin in `/plugin`.
- All installed mods for one session: `claude --safe-mode` (also `--bare`).
- All installed mods always: `"disableAllHooks": true` in `~/.claude/settings.json` (this also stops settings hooks and the custom status line).
- Built-in mods (such as `cc-plugin-agents-md`, `cc-plugin-diff`) are not stopped by these; disable each in `/plugin`.
- Organizations: managed settings, `pluginConfigs` → `"cc-plugin-sec-default@builtin"` → `options.allowManagedModsOnly: true`, plus `prependPlugins` / `appendPlugins` for order. See .../mods/admin.

## Gotchas

- `claude plugin init` does **not** create a mod. Write the three files yourself.
- The hooks module is an ES module with **no Node and no DOM**. Use `import` declarations only (no `require`, no dynamic `import()`), and import only plugin files by relative path, or `claude-code` (types and a few helpers).
- Write every API call in full: `$.store.get(...)`. Never `const ui = $.ui` or destructure `$`: validation fails.
- Event names must be string literals in `on('...')`. A typo like `tol.call` can pass validation, and then the mod does not load.
- A hook that throws, times out (10 s) or returns a wrong shape is **skipped**, and the event goes on as if the mod were absent. To make a guard fail closed, add `.catch(($, e, next) => next.called ? next(e) : { deny: 'why' })`.
- A hot reload runs `register` again, so module variables reset. Use `$.store` or `$.state` to keep values.
- `$.command.register` throws for a name a built-in command already uses (for example `/focus`).
- Mods are **not sandboxed**. They run with the user's permissions. `$.fs` and `$.process` calls can skip permission rules and `PreToolUse` hooks.
- Order: `PreToolUse` hooks from managed settings run before every mod's `tool.call`. `PreToolUse` hooks from other settings files run after the last mod calls `next`, so a mod that answers without `next` keeps them from running.
- Events and methods change between releases. Trust the `.d.ts` for the installed version over any example.
