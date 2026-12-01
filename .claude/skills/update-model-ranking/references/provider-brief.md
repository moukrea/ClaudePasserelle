# Provider research brief (shared by all provider agents)

Use today's date. Many models and plans postdate your training data: rely ONLY on pages you fetch now.
Never run git (the home directory is a git repo that would hijack it). Only write the one output file named in your task.

## Goal
For each provider assigned to you, collect from OFFICIAL sources only (the provider's own pricing page,
docs, model list, plan/terms page, official blog/changelog). No third-party aggregators, no news sites,
no Reddit. Keep every URL you used.

For each provider:
1. Models available through its own API that support tool/function calling (text models only; skip image,
   audio/speech, embedding, rerank, moderation/guard/classifier models).
2. API price per model in USD per million tokens (input, output). If the official price is in another
   currency (CNY, EUR), give the original amount + currency and leave the USD fields null. Use the standard
   (non-batch, non-cached, smallest context tier) price; mention tiers in price_note.
3. Free offer: free API tier and its quotas/rate limits, free models, trial credits.
4. Subscription plans aimed at coding/agents (e.g. "Coding Plan", "Pro/Max", "Go", "Zen"): price, which
   models they cover (exact list, or "all"), and whether the plan may be used from a third-party CLI or
   coding agent (OpenCode, Claude Code, Cline, Kilo, Crush, Aider...) - quote the terms or docs that say so.
   cli_ok = "oui" (explicitly allowed / documented integration with third-party tools), "non"
   (restricted to the provider's own apps or forbidden), "partiel" (only some tools), or "Non relevé".

NEVER invent a price, model, quota or plan. Unknown -> null (numbers) or "Non relevé" (text).
If a page could not be fetched or is ambiguous, say so in `unverified`.

## Output: one JSON file (UTF-8) at the path given in your task

```json
{
  "collected_at": "YYYY-MM-DD",
  "providers": [
    {
      "provider_key": "short-lowercase-key",
      "provider": "Display name",
      "pricing_url": "https://...",
      "models": [
        {
          "model": "Official display name",
          "api_id": "id used in the API",
          "tools": true,
          "input_usd": 1.25, "output_usd": 10.0,
          "price_original": "e.g. ¥2 / ¥8 per M (if not USD) or null",
          "price_note": "tiers / caveats or null",
          "free": "none | free | free-tier",
          "free_note": "quota / rate limits or null",
          "released": "YYYY-MM-DD or null",
          "context_tokens": 1000000,
          "max_output_tokens": null,
          "source": "https://..."
        }
      ],
      "free_tier": { "exists": true, "details": "...", "source": "https://..." },
      "plans": [
        {
          "plan": "Plan name",
          "price": "e.g. 20 $/mois (as published, keep currency)",
          "covers": ["Official model names"] ,
          "covers_all": false,
          "covers_note": "quota / limits / exclusions",
          "cli_ok": "oui | non | partiel | Non relevé",
          "cli_note": "short quote or paraphrase of the terms",
          "source": "https://..."
        }
      ]
    }
  ],
  "unverified": ["anything uncertain, unreachable or contradictory"]
}
```

Prefer current models; list superseded models only if still served by the API (mark in price_note
"ancienne génération"). Keep the reply you return to the caller short (a few lines): the file path,
counts, and the main gaps. The file is what matters.

For cross-checking names, the OpenRouter tool-capable catalogue ids are in
work/research/openrouter_ids.txt (do not copy prices from it: OpenRouter is not the
provider's official price). The previous run's file for your group is in
work/research/<group>.json: start from it, re-verify every value on the official pages,
and list in `unverified` what could not be re-checked.

## Writing rules the compiler relies on
- `context_tokens` / `max_output_tokens`: the limits this provider actually serves (they reveal reduced offers); null when not published.
- Keep the field names above exactly. Text fields are in French (the skill translates them for the English page through `config/i18n_en.json`); keep figures and dates exactly as the source gives them.
- `free`: "free" = free model (OpenCode free variants, Reflection beta); "free-tier" = recurring free
  quota of a paid model (Google AI Studio, Groq) or a one-time trial credit (providers listed under
  `trial_only` in config/overrides.json are treated as trial, not free).
- `price_note`: write "ancienne génération" or "deprecated" for superseded models, and dated changes as
  "jusqu'au JJ/MM/AAAA" / "à partir du JJ/MM/AAAA". For OpenCode, keep "canonical: <org>/<model>" from
  the live models endpoint, and start Go-only models with "Uniquement via OpenCode Go".
- `plans[].covers`: exact model names, "idem <other plan>", or a family ("Opus") when the provider only
  names families. Write "(non listés)" when the provider does not list the covered models.
