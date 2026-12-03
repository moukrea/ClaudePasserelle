<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/header-dark.png">
    <img src="assets/header-light.png" alt="Passerelle" height="72">
  </picture>
</p>

<p align="center">
  <b>Passerelle is an independent, free and open-source tool. It is not made by Anthropic,<br>
  not affiliated with Anthropic, and not endorsed or sponsored by Anthropic.</b><br>
  <sub>Claude and Claude Code are trademarks of Anthropic.</sub>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshot-dark.png">
    <img src="assets/screenshot-light.png" alt="Passerelle: tier rows that use Claude first, then a ranked list of other models" width="860">
  </picture>
</p>

Passerelle lets Claude Code use models from other providers **without** giving up native Claude:
Claude models keep your claude.ai sign-in, the others show up next to them in `/model`.

- **Claude stays native**: Claude Code keeps its own claude.ai sign-in, and its requests to Claude
  are forwarded to Anthropic byte for byte, prompt cache included.
- **Other providers in `/model`**: OpenRouter, OpenCode Zen, Mistral, OpenAI (API key, or ChatGPT
  sign-in, experimental), Ollama, GitHub Copilot, Grok Build, Antigravity, CodeBuddy Code, any
  OpenAI-compatible endpoint, and more built-in providers from the command line. A model is named
  `passerelle/<provider>/<model id>`, for example `passerelle/openrouter/openai/gpt-6-astra`.
- **Tier rows**: `Passerelle: Opus tier (auto)` and its Fable, Sonnet and Haiku siblings use Claude
  while your quota lasts, then the best model you can reach, at the effort of each request.
- **Free and plan first**: by default a row tries free models, then the ones included in a plan you
  have, then paid ones. A model whose free quota is spent or that is rate-limited is paused until
  it can answer again.
- **Internal requests follow your choice**: when the main model is not Claude, subagents,
  compaction and titles use that model too; you can pick another one for each tier.
- **Safety stays on Claude**: Claude Code's auto-mode classifier keeps using native Claude.
- **Usage at a glance**: every request, Claude or not, with tokens, cache and cost. Prompts are
  never recorded.
- **Two languages**: English and French.

Your API keys and sign-ins stay on your computer, in a private file. The proxy only listens on
`127.0.0.1`, and Passerelle reads your Claude quota from the answers Claude Code already gets: it
never calls Anthropic on its own.

## Install

You need [Claude Code](https://docs.anthropic.com/claude-code) installed.

**macOS and Linux**: open a terminal and run

```sh
curl -fsSL https://github.com/moukrea/passerelle/releases/latest/download/install.sh | sh
```

**Windows**: open PowerShell and run

```powershell
irm https://github.com/moukrea/passerelle/releases/latest/download/install.ps1 | iex
```

The same command updates Passerelle. It installs for your user only (no administrator rights),
starts with your session (a systemd user service on Linux, a LaunchAgent on macOS, the session
start on Windows) and points Claude Code at it: it sets `ANTHROPIC_BASE_URL` in
`~/.claude/settings.json`, after a backup of that file.

> Linux: x86_64, with systemd and WebKitGTK 4.1 (present on most desktops; the installer tells you if it is missing).
> macOS: the app is not notarised by Apple; installing with the command above avoids the warning.
> Do not set `ANTHROPIC_API_KEY` or `ANTHROPIC_AUTH_TOKEN`: Claude Code would stop using its claude.ai sign-in.

## First steps

1. Open **Passerelle**. The **Providers** screen lists Claude Code and every provider you add,
   each with its switch, its state (working, limit reached until a given time, key refused) and
   its credits when the provider reports them.
2. Click **Add a provider** and pick one: the right sign-in follows. OpenCode Zen needs no key,
   OpenRouter needs an API key (its free models are found by themselves), GitHub Copilot and Grok
   Build sign in through your browser.
3. In a new Claude Code session, open `/model`: the tier rows are there. To add a single model,
   switch it on in the **Models** screen, which ranks every model best first.

## Tier rows

A tier row is one entry of `/model` (`passerelle/tier/opus-auto`, shown as
`Passerelle: Opus tier (auto)`) that picks its model at each request:

- **Claude first**: the official Claude model of the tier, on your own sign-in, as long as your
  Claude Code quota lasts.
- **Then a ranked list**: models of comparable strength that your hosts can reach, ordered by
  their score at the effort of the request (**Free and plan first**, **Best score** or
  **Value for money**). A model that fails on quota, rate limit or capacity is paused and the next
  one answers.
- **(auto) or (handpicked)**: an `(auto)` row follows the ranking, minus the models you switch off
  on the **Tiers** screen; a `(handpicked)` row follows the list you build for that tier.
- **Limits remembered**: a provider that refuses on quota or rate limit is set aside until the
  time it gives. When it gives none, Passerelle tries again later, and waits longer each time it is
  refused again. **Test** on the Providers screen tries it at once.
- **Plans you have**: declare them with **My plans** on the **Tiers** page so their models count
  as included; plans proven by a connected account are ticked already. Plans whose terms forbid third-party CLIs stay
  out.

The ranking comes from this repository ([`data/passerelle.json`](data/passerelle.json)): the
daemon fetches it once a day and carries a copy for offline starts.

## The Claude Code mod (optional)

Passerelle can install a mod (a Claude Code plugin) that helps non-Claude models: it gives them
the harness instructions and reflexes Claude learned in training, that is the full system
prompt, a field manual and corrections when errors happen. It changes nothing when you use a
Claude model.

Nothing is installed without your asking: the app offers it at launch, or use
**Settings → Claude Code mod**, or `passerelle mod install`. Claude Code picks it up at its next
start; a mod you turned off in `/plugin` is never turned back on. Its source is in
[`integrations/claude-code/`](integrations/claude-code/).

## The model ranking

The repository also maintains the ranking the tier rows use: a bilingual (French/English)
dashboard of the models that can drive a coding agent in a CLI, with official prices, free
offers, subscription plans, the providers' official CLIs, Artificial Analysis scores and agentic
benchmarks. It is kept up to date by the `update-model-ranking` Claude Code skill
(`.claude/skills/update-model-ranking/`); start Claude Code in this repository and ask
"update the model ranking".

View it (a standalone page rebuilt from `data/state.json` on every request):

```sh
python3 -I .claude/skills/update-model-ranking/tools/serve.py                      # http://localhost:8730/
python3 -I .claude/skills/update-model-ranking/tools/serve.py --export ~/ranking   # static copy to host anywhere
```

## Uninstall

- **Linux**: `passerelle uninstall; rm -f ~/.local/bin/passerelle`
- **macOS**: `passerelle uninstall; rm -rf ~/Applications/Passerelle.app`
- **Windows**: in PowerShell, `passerelle uninstall`, close the app, then
  `Remove-Item -Recurse "$env:LOCALAPPDATA\Programs\Passerelle"`

`passerelle uninstall` stops and removes the service, the app's shortcut and the mod, and takes
Passerelle's keys out of `~/.claude/settings.json`. Your settings and API keys stay in private
folders ([docs/internals.md](docs/internals.md#folders)) until you delete them.

## Questions

- **Is it allowed?** Anthropic does not officially support routing Claude Code to non-Claude
  models: Passerelle is an experimental, local-first tool. Check that your use follows
  [Anthropic's terms](https://www.anthropic.com/legal) and those of each provider you add.
- **Where do my prompts go?** To the provider of the model that answers. Free models can train on
  prompts and are rate-limited; check each provider's terms.
- **Which providers are verified?** See [docs/internals.md](docs/internals.md#providers).
- **Something is wrong?** Run `passerelle doctor`, then
  [open an issue](https://github.com/moukrea/passerelle/issues).
- **Want to help?** See [CONTRIBUTING.md](CONTRIBUTING.md).

MIT licence.
