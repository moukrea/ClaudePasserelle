# Publishing the dashboard artifact (on request)

The deliverable is the standalone page (`tools/serve.py`, see SKILL.md → Publish). Push to the claude.ai artifact only when the user asks.
The same `template/index.html` runs in both: here inside the Dashboard type, there inside `template/standalone/runtime.js`, which implements
only the Dashboard API the page uses (`dash.calc/data/draw/onData/params/setParams/colors`, `claude.use` → null, `d3.max`). A page change that
calls anything else must extend the runtime too, or the standalone page breaks.

The dashboard is an Artifact of the **Dashboard (Data)** type. Its page and datasets live in the
artifact's store, written with the Artifact tool (`write_db`), never with a `file_path` publish.
Paths are relative to the skill directory. Coordinates are in the repo's `data/state.json` (`../../../data/state.json`) → `artifact` (`store_url` is the one write_db/upload_asset take).

## Read first (every time)
1. `Artifact action:"read"` on `artifact.view_url`: it returns the type's instructions; follow them.
2. `read_db get files/index.html` with `out_dir` in the session scratchpad (the Artifact tool refuses to save under `.claude/`). Compare its text with
   the last published build (`template/index.html` with `__DATE_FR__` / `__DATE_EN__` filled, i.e. `work/publish/files_index.json` of the previous run):
   if it differs beyond your own changes, someone edited the page by hand since the last run: merge their edits into the template before writing,
   never overwrite them blindly.
3. `read_db list data/users/me` to see `check`/`runs` before the change.

## Update the existing artifact
1. `python3 -I tools/build_publish.py` → upload `work/publish/{ranking,plans,mesures,clis}.json`,
   one `upload_asset` call each (JSON files can't be batched). Note the four `/_blob/<id>` URLs.
2. `python3 -I tools/build_publish.py --blobs ranking=/_blob/..,plans=/_blob/..,mesures=/_blob/..`
3. One `write_db` batch on `store_url`:
   - `update datasets/ranking` ← work/publish/ds_ranking.json (update, not set: keeps certification fields)
   - `update datasets/plans` ← ds_plans.json, `update datasets/mesures` ← ds_mesures.json,
     `update datasets/clis` ← ds_clis.json (`set` the first time, when the artifact has no `datasets/clis` yet)
   - `set files/index.html` ← files_index.json (template with the run date filled in both languages)
   - `update dash/params` ← dash_params.json only if a new param was added (update merges; never drop keys)
4. Verify (below), then `python3 -I tools/state.py save --blobs ranking=..,plans=..,mesures=..,clis=..`.
   Old blobs can stay; delete one with `delete_asset` only if the user asks.

## Recreate from scratch (new artifact, or the old one is gone)
1. `Artifact` publish with `type_url` = `artifact.type_url`, `title` = `dash.meta.title`,
   `auto_open: "after_first_write"`, nothing else. It returns the new artifact's URL.
2. Upload the four data files to the new URL and build the documents as above.
3. One `write_db` batch: `set dash/meta` ← dash_meta.json, `set dash/params` ← dash_params.json,
   `set datasets/ranking|plans|mesures|clis` (set is fine on a new artifact), `set files/index.html`.
4. `python3 -I tools/state.py save --store-url <new store url> --view-url <new view url> --blobs ...`.
   Users' saved plans live under `data/users/<id>/plans` of the old artifact and do not move: say so.

## Verify
- `read_db list data/users/me` (no out_dir, or one in the session scratchpad): `check.at` must be later than the write.
  `passed` = fine; `failed` = read its `page` list and fix; `checking`/`still_loading` = read again;
  `not_shown` = the user's tab is hidden: say the check is pending.
- `runs` exists only when something is wrong: read it whatever `check` says.
- Never write under `data/users/`; never write `dash/certification` or `dash/settings`.

## Page invariants (template/index.html)
- First line `<meta name="dash-one-writer">`: outside a `dash.draw` a script only listens and sets
  class/style/hidden/open/disabled/checked/selected/value/tabindex/aria-*.
- Row schema of `ranking` (French texts, unchanged): id, order, model, provider, provider_key, access, price, aa43, aa5,
  confidence, facts. `plans`: provider_key, plan, price, covers (ids or "tous"), cli_ok, source, plan_en, price_en.
  `mesures`: id, perf, base, aa502, contexte, reduit, prix_entree, prix_sortie, prix_mixte, prix_source, facts_en, price_en, detail,
  perf_e, detail_e, price_parts, via_cli (`perf_e` / `detail_e`: score and detail per effort level, read through `rkPerfOf` / `rkDetailOf`;
  `via_cli`: key of the CLI a free row needs). `plans` also carries `cli` (the CLI whose free plan it is).
  `clis`: key, name, provider_key, url, install, free_use, free_use_en, free_plan, free_cli_only, source (a fourth dataset: upload
  `clis.json` too and write `datasets/clis` with `set` the first time).
  (`perf` = the Score column, the podium and the top-30 chart; `detail` = JSON text {f: formula, p: measurements, inh} in both
  languages, shown on hovering a score; `aa502` = score of the current AA version, kept for reference;
  `reduit` = reduced offer, which never shares a rank with the full offers).
- `rkSet` always sends every param together: gratuits, masques, plans, plans_actifs, tri, ref, niveau, effort, clis, clis_actifs (`ref` = anthropic | openai, `niveau` = aucun or a tier of that family) (`dash/params` defaults effort = max, clis = '', clis_actifs = oui; add them with an `update` on an artifact created before). The language is not a param:
  it is per viewer (`localStorage` `rk-lang-v1`), applied by toggling the root class `rk--en` (allowed outside a drawing) and redrawing.
- Installed CLIs persist in `data/users/<id>/clis` `{clis, clis_actifs}` with a local copy under `rk-mes-cli-v1`.
- Plans persist in `data/users/<id>/plans` `{plans, plans_actifs}` with a local copy under
  `rk-mes-plans-v1`. Plan keys are `<provider_key>.<slug(plan)>`; a bare provider key (older format)
  resolves to that provider's first plan, so keep the "legacy_first" plan first (config/overrides.json).
- Providers, tabs, colours and the plan panel are built from the data: never hard-code a provider list.
- Ranks are dense with ex aequo (the same model in a row = same rank, a reduced offer apart) in the `ranked` calc;
  the `rows` drawing merges consecutive rows with the same shown rank, price, access and scores into
  one row (it must ignore ranks hidden in the current view); a rank equal to the line above is left blank.
- `equivalents` calc: in-band models sorted by value (`valeur` desc), "repli" rows after, by distance;
  independent of the table's `tri`.
- Keep the visible credits paragraph (`#credits`): Artificial Analysis requires attribution wherever its data is shown.
- Bilingual page: static text as `lang="fr"` / `lang="en"` pairs (as many of each), drawn text through `rkI18n` (same keys in `fr` and `en`),
  English data from `mesures`/`plans` `*_en` fields with the French field as fallback; data values (`access`, `confidence`, `cli_ok`,
  `effective_access`, `statut`) stay French and are only translated for display. `dash/meta.lang` stays `fr`. Code comments in English.
- One-writer: a text known when writing the page is in the HTML; a script writes text only inside a `dash.draw`. The level pills (`#rk-niveau`,
  drawing `niveau`), the provider pills and the plan pickers are drawn; their handlers only call `rkSet` / save the plans, never read the DOM.
  The only listeners outside drawings close the plan lists (they set `hidden` and `aria-expanded`).
- `mesures.price_parts` (JSON {fr, en: [main, condition]}) feeds the two-line price in the table and the tiers.
