# Brief: official coding CLIs per provider

Goal: for each provider below, find whether it publishes an **official coding CLI** (a terminal agent for
writing code: Claude Code, Codex CLI, Gemini CLI, Qwen Code, Kimi Code, Mistral Vibe, Copilot CLI,
OpenCode…), and what a user gets **without paying** through it.

Rules
- Official sources only (the provider's own site, docs, pricing page, GitHub organisation, npm/PyPI page
  it links). Keep every URL. No blogs, no aggregators. Unknown → `null`; never guess a name, a command, a
  quota or a model list.
- A provider with no CLI of its own: `"clis": []` (say in `notes` if its docs point to third-party CLIs).
- `free_use`: one short French sentence on what works without a paid plan (free plan, daily quota,
  free models, trial), with the limits the source gives; `null` if nothing is free.
- `free_plan`: when the free use is one of the plans listed for that provider below, its exact name;
  else `null`.
- `free_models_cli_only`: `true` when the provider's free models are usable **only through this CLI**
  (not through the API), `false` otherwise, `null` if unknown.
- `free_models`: model names usable for free through the CLI when the source lists them, else `[]`.
- Do not run git or write files: return the JSON in your final message, nothing else around it.

Output (one object for all your providers):
```json
{"providers": [
  {"provider_key": "google", "clis": [
    {"key": "gemini-cli", "name": "Gemini CLI", "url": "https://…", "install": "npm install -g @google/gemini-cli",
     "open_source": true, "free_use": "…", "free_plan": "Gemini Code Assist for individuals (gratuit)",
     "free_models_cli_only": false, "free_models": ["…"], "source": "https://…"}],
   "notes": null}
]}
```
