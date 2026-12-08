<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/header-dark.png">
    <img src="assets/header-light.png" alt="Claude Passerelle" height="72">
  </picture>
</p>

<p align="center">
  <b>Claude Passerelle is an independent, free and open-source tool. It is not made by Anthropic,<br>
  not affiliated with Anthropic, and not endorsed or sponsored by Anthropic.</b><br>
  <sub>Claude and Claude Code are trademarks of Anthropic.</sub>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshot-dark.png">
    <img src="assets/screenshot-light.png" alt="Claude Passerelle: tiers that use Claude first, then a ranked list of other models" width="860">
  </picture>
</p>

Claude Passerelle gives Claude Code more models: those of other providers show up in `/model`
next to Claude, and **tiers** keep you working when your Claude quota runs out, by moving on to
the best model you can reach.

- **Claude stays native**: Claude Code keeps its claude.ai sign-in, and its requests to Claude go
  to Anthropic untouched, prompt cache included.
- **Tiers instead of a dead end**: the Fable, Opus, Sonnet and Haiku tiers use Claude while your
  quota lasts, then a model of the same strength from your other providers, free and included in
  your plans first.
- **Your providers in one place**: an Anthropic API key, OpenRouter, OpenCode (Zen and Go),
  Mistral, OpenAI or ChatGPT, GitHub Copilot, Grok Build, Antigravity, CodeBuddy Code, the coding
  plans of Z.ai, Kimi, MiniMax, Alibaba, StepFun, Xiaomi MiMo and others, Ollama and any
  OpenAI-compatible service. The Codex, Grok Build, Antigravity and Gemini CLIs can also hand
  over the sign-in they already hold. One row per account, each with its name, its plan, its
  switch, its credits and its limits; add the same provider twice for two accounts.
- **Native only in one click**: the switch in the top bar sets every provider aside (out of
  `/model` and the tiers) and brings them back, settings kept.
- **Claude Bascule, if you use it**: when your Claude quota runs out, Claude Passerelle sees it first and
  asks [Claude Bascule](https://github.com/moukrea/ClaudeBascule) to move Claude Code to your next
  Claude account.
- **Limits remembered**: a provider that hits a limit is set aside until it can answer again,
  then used again by itself.
- **Every model, ranked**: the Models screen ranks them best first; put the ones you like in
  `/model` in one click.
- **Usage at a glance**: tokens, cache and cost, Claude or not, the share of each model and the
  last requests. Prompts are never recorded.
- **Updates in one click**: a button appears in the top bar when a new version is out.
- **Two languages**: English and French.

Your API keys and sign-ins stay on your computer. The proxy only listens on `127.0.0.1`, and
Claude Passerelle reads your Claude quota from the answers Claude Code already gets: it never calls
Anthropic on its own.

## Install

You need [Claude Code](https://docs.anthropic.com/claude-code) installed.

**macOS and Linux**: open a terminal and run

```sh
curl -fsSL https://github.com/moukrea/ClaudePasserelle/releases/latest/download/install.sh | sh
```

**Windows**: open PowerShell and run

```powershell
irm https://github.com/moukrea/ClaudePasserelle/releases/latest/download/install.ps1 | iex
```

The same command updates Claude Passerelle; the app also offers each new version itself (see
[Updates](#updates)). It installs for your user only (no administrator
rights), starts with your session and points Claude Code at it (`ANTHROPIC_BASE_URL` in
`~/.claude/settings.json`, saved first).

> Linux: x86_64, with systemd and WebKitGTK 4.1 (present on most desktops; the installer tells you if it is missing).
> macOS: the app is not notarised by Apple; installing with the command above avoids the warning.
> Do not set `ANTHROPIC_API_KEY` or `ANTHROPIC_AUTH_TOKEN`: Claude Code would stop using its claude.ai sign-in.

## First steps

1. Open **Claude Passerelle**. The **Providers** screen lists Claude Code and every provider you add,
   each with its switch, its state (working, limit reached until a given time, key refused) and
   its credits when the provider reports them.
2. Click **Add a provider** and pick one, then how you reach it: free, an API key, or one of
   its plans (plans whose terms forbid third-party CLIs are shown greyed). The right sign-in
   follows: OpenCode Zen needs no key, OpenRouter and the Anthropic API need an API key, GitHub
   Copilot and Grok Build sign in through your browser, and the Codex CLI, Grok Build,
   Antigravity and Gemini CLI can lend the session they already hold. A plan with its own
   address (Z.ai GLM Coding Plan, Kimi, OpenCode Go…) is reached there by itself. Providers
   with free models say how many, before you add them.
3. In a new Claude Code session, open `/model`: the tiers are there. To add a single model,
   switch it on in the **Models** screen, which ranks every model best first.

## Tiers

A tier is one entry of `/model` (`passerelle/tier/opus-auto`, shown as
`Passerelle: Opus tier (auto)`) that picks its model at each request:

- **Claude first**: the official Claude model of the tier, on your own sign-in, as long as your
  Claude Code quota lasts.
- **Then a ranked list**: models of comparable strength that your hosts can reach, ordered by
  their score at the effort of the request: **Best score** or **Value for money**, best or worst
  first, with an optional priority among **Plans**, **API tokens** and **Free**. A model that
  fails on quota, rate limit or capacity is paused and the next one answers.
- **(auto) or (handpicked)**: an `(auto)` row follows the ranking, minus the models you switch off
  on the **Tiers** screen; a `(handpicked)` row follows the list you build for that tier.
- **Limits remembered**: a provider that refuses on quota or rate limit is set aside until the
  time it gives. When it gives none, Claude Passerelle tries again later, and waits longer each time it is
  refused again. **Test** on the Providers screen tries it at once.
- **API credits**: turn **API credits** off on the **Tiers** screen and the tiers never use a model
  billed per token (OpenRouter, an API key…): they keep to Claude Code, your plans and free models.
- **Ask before**: with the mod, a tier can wait for your OK before it moves to a third-party
  model of the same level, a model of a lower tier, or one below every tier (each on or off on the
  **Tiers** screen). Claude Code asks you once per session for each.
- **Plans you have**: pick each account's plan on its row of the Providers screen, so its models
  count as included; plans proven by a connected account are set already. Plans whose terms
  forbid third-party CLIs stay out.
- **Claude Code's own calls follow**: when a tier is the main model, the subagents, compaction and
  titles that Claude Code sends to Fable, Opus, Sonnet or Haiku go through the matching tier.
  Claude Code's auto-mode safety classifier keeps using native Claude.

Other models are named `passerelle/<provider>/<model id>` in `/model`, for example
`passerelle/openrouter/openai/gpt-6-astra`.

The ranking comes from this repository ([`data/passerelle.json`](data/passerelle.json)): the
daemon fetches it once a day and carries a copy for offline starts.

## Claude Bascule (optional)

[Claude Bascule](https://github.com/moukrea/ClaudeBascule) switches Claude Code between your
Claude accounts. Every Claude Code request goes through Claude Passerelle, so a quota refusal is seen here
the moment it happens: turn on **Settings → Integration → Claude Bascule** and Claude Passerelle runs
`bascule limit` at once, which moves Claude Code to the next account that has quota left. No
token, email or account name is passed: Bascule knows which account is active. The refused
request goes back to Claude Code as it came; Claude Code uses the new account from its next
request, and Bascule offers to resume the sessions the limit stopped. Settings shows what Bascule
answered last.

## Updates

The daemon looks for a new release on GitHub when it starts and every hour (and the app when its
window opens). When there is one, an **Update** button appears in the top bar: it shows what is
new since your version, then installs it in the background with the same command as above, and
the app closes and opens again by itself. Nothing installs without your click. Turn the check
off, or check now, in **Settings → About**. If an update does not finish, its output is in
`update.log` in the state folder ([docs/internals.md](docs/internals.md#folders)).

## The Claude Code mod (optional)

Claude Passerelle can install a mod (a Claude Code plugin) that helps non-Claude models: it gives them
the harness instructions and reflexes Claude learned in training, that is the full system
prompt, a field manual and corrections when errors happen. It changes nothing when you use a
Claude model. Under the prompt it names the model that really answers a tier, and its level when
it is not the tier's (`Fable tier → GPT-6.2 Astra · OpenRouter (Opus level)`, or `below every
tier`).

Nothing is installed without your asking: the app offers it at launch, or use
**Settings → Claude Code mod**, or `passerelle mod install`. Claude Code picks it up at its next
start; a mod you turned off in `/plugin` is never turned back on. Its source is in
[`integrations/claude-code/`](integrations/claude-code/).

## The model ranking

The repository also maintains the ranking the tiers use: a bilingual (French/English)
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
- **macOS**: `passerelle uninstall; rm -rf ~/Applications/Claude\ Passerelle.app`
- **Windows**: in PowerShell, `passerelle uninstall`, close the app, then
  `Remove-Item -Recurse "$env:LOCALAPPDATA\Programs\ClaudePasserelle"`

`passerelle uninstall` stops and removes the service, the app's shortcut and the mod, and takes
Claude Passerelle's keys out of `~/.claude/settings.json`. Your settings and API keys stay in private
folders ([docs/internals.md](docs/internals.md#folders)) until you delete them.

## Questions

- **Is it allowed?** Anthropic does not officially support routing Claude Code to non-Claude
  models: Claude Passerelle is an experimental, local-first tool. Check that your use follows
  [Anthropic's terms](https://www.anthropic.com/legal) and those of each provider you add.
- **Where do my prompts go?** To the provider of the model that answers. Free models can train on
  prompts and are rate-limited; check each provider's terms.
- **Which providers are verified?** See [docs/internals.md](docs/internals.md#providers).
- **Something is wrong?** Run `passerelle doctor`, then
  [open an issue](https://github.com/moukrea/ClaudePasserelle/issues).
- **Want to help?** See [CONTRIBUTING.md](CONTRIBUTING.md).

MIT licence.
