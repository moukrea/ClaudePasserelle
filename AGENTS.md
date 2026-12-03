# Rules for agents working on Passerelle

CLAUDE.md holds the project instructions (the model ranking skill, its files, languages, commits);
these rules add to it and never override it.

- Write code comments, documentation and commit messages in English. User-facing strings go
  through `app/ui/i18n.js` or `app/ui/tiers.js` (English and French); never hard-code one language.
  The ranking dashboard and its run report follow CLAUDE.md.
- **Keys never leave their place.** Never print, log, commit or send an API key, OAuth token or
  the content of `vault.json` or `.env`. `.gitignore` blocks the local secret and state files; do
  not weaken it.
- **Never touch the real `~/.claude` during tests.** Use isolated folders through
  `PASSERELLE_CLAUDE_DIR`, `PASSERELLE_CONFIG` and `PASSERELLE_STATE`.
- **Claude stays native.** Anthropic traffic is forwarded byte for byte on Claude Code's own
  claude.ai login (cache markers and headers included). Passerelle only writes
  `ANTHROPIC_BASE_URL`, the first-party/hint flags and its `/model` rows into Claude Code's
  settings, backs the file up first, and never sets `ANTHROPIC_API_KEY` or `ANTHROPIC_AUTH_TOKEN`.
- The proxy listens on `127.0.0.1`; never expose it on a public interface by default.
- The daemon owns every tier computation; the GUI only shows what the control methods return
  (`docs/TIERS-CONTRACT.md`). Change the contract and both sides together.
- `data/state.json` and `data/passerelle.json` are written only by the ranking skill
  (`tools/state.py save`); never edit them by hand. `docs/TIERS-CONTRACT.md` fixes the export's
  format.
- Nothing is installed in Claude Code without the person asking (the mod included), and a mod
  they turned off in `/plugin` is never turned back on.
- Provider facts (endpoints, headers, quotas) come from observation and change: record what was
  verified, and when, in `docs/internals.md` or `docs/INTEGRATION-STATUS.md`, and say plainly what
  is untested.
- Commits follow Conventional Commits, subject line only, and only when asked; every push to
  `main` is released (CONTRIBUTING.md).
