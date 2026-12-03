# Contributing

## Layout

| Path | What |
| --- | --- |
| `crates/passerelle-core` | Everything that matters: proxy and native passthrough (`proxy`), hosts and adapters (`hosts`, `providers`, `oauth`), catalog and `/model` projection (`catalog`, `projection`), tier rows and ranking (`tiers`, `ranking`), Claude Code settings (`settings`), the service (`daemon`, `control`), install, doctor, the mod (`claude_mod`). |
| `crates/passerelle` | The `passerelle` command line (serve, state, install, doctor, hosts, models, picker, tiers, auth, mod…). |
| `app` | The window (Tauri 2, static HTML/CSS/JS in `app/ui`, no build step), a thin client of the daemon's control socket. |
| `integrations/claude-code` | The Claude Code mod, embedded in the binary and installed on request. |
| `data` | The ranking the tier rows use (`passerelle.json`, format in `docs/TIERS-CONTRACT.md`) and the ranking skill's state (`state.json`). |
| `.claude/skills/update-model-ranking` | The skill that maintains the model ranking and its dashboard. |
| `dist` | Installer and packaging used by the release. |
| `tools` | README images, version calculation, local install. |
| `docs/internals.md` | How it works: architecture, folders, what is implemented, provider status. |

## Build and try

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
tools/dev-install.sh        # Linux, macOS: build, package and install like a release
```

Linux needs `libwebkit2gtk-4.1-dev` (Debian/Ubuntu) or `webkit2gtk4.1-devel` (Fedora) to build the window.

Run the daemon on a dedicated config (useful for spikes; never touches `~/.claude`):

```sh
export PASSERELLE_CONFIG=/tmp/passerelle/config
export PASSERELLE_STATE=/tmp/passerelle/state
export PASSERELLE_CLAUDE_DIR=/tmp/passerelle/claude
target/debug/passerelle serve
```

In another terminal (same variables), add a host, project its models into Claude Code and route a
tier:

```sh
target/debug/passerelle hosts add openrouter "OpenRouter" --api-key sk-or-...   # the key goes to the local vault
target/debug/passerelle picker preview
target/debug/passerelle picker apply
target/debug/passerelle tiers set haiku or-1/deepseek/deepseek-v3.2:free
target/debug/passerelle-app                                                    # the window, on the same control socket
```

ChatGPT OAuth (experimental, Codex Responses adapter):

```sh
target/debug/passerelle hosts add openai "ChatGPT"
target/debug/passerelle auth openai --host-id <host-id>
```

README images: `python3 tools/make-icons.py` (brand images from `app/ui/logo.svg`) and
`python3 tools/readme-shots.py` (header and screenshots from a preview of `app/ui`; check every
image for personal data before committing it).

## Rules

- **Keys never leave their place.** Never print, log or commit an API key, OAuth token or
  `vault.json`; `.gitignore` blocks the local secret and state files, do not weaken it.
- **Never touch your real `~/.claude` in tests**: point `PASSERELLE_CLAUDE_DIR`,
  `PASSERELLE_CONFIG` and `PASSERELLE_STATE` at test folders.
- **Claude stays native.** Anthropic traffic is forwarded byte for byte on Claude Code's own
  claude.ai login; Claude Passerelle only sets `ANTHROPIC_BASE_URL` and the first-party/hint flags, never
  `ANTHROPIC_API_KEY` or `ANTHROPIC_AUTH_TOKEN`, and backs up `~/.claude/settings.json` before
  changing it.
- The proxy listens on `127.0.0.1`; never bind it to a public interface by default.
- UI strings exist in English and French (`app/ui/i18n.js`, `app/ui/tiers.js`); CI checks it.
- `data/state.json` and `data/passerelle.json` are written by the ranking skill
  (`tools/state.py save`), never by hand; `docs/TIERS-CONTRACT.md` fixes the export's format.

## Pull requests and releases

- The PR title follows [Conventional Commits](https://www.conventionalcommits.org): `feat: …`,
  `fix(app): …`, `docs: …`, `feat!: …` for a breaking change. Squash-merge PRs, so the title
  becomes the commit on `main`; commits pushed to `main` follow the same rule (subject line only).
- CI runs formatting, lint and tests on Linux, macOS and Windows for every PR.
- **Every push to `main` is released.** The version follows the commit subjects since the last
  release: a breaking change bumps the major, `feat` the minor, anything else the patch.
