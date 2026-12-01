# Unranked-models brief

Use today's date; rely only on pages you fetch now. Never run git. Only write the output file named in your task.

The dashboard ranks models on Artificial Analysis (AA) and agentic-coding benchmarks. The models in your
list have no AA score and no entry on the benchmark leaderboards we use. Find any trustworthy evidence of
their agentic-coding ability. Never invent a number; keep every URL.

For each model, in this order of preference:
1. Independent measures: AA pages for the model (artificialanalysis.ai/models/<slug>, even partial
   evaluations), Terminal-Bench (tbench.ai), SWE-bench (swebench.com), SWE-bench Pro (labs.scale.com),
   DeepSWE (deepswe.datacurve.ai), tau2-bench official leaderboard. Note the exact version.
2. Vendor-reported scores on the vendor's OWN official pages (model card, announcement, docs, Hugging Face
   card published by the vendor): Terminal-Bench (any version), SWE-bench Verified / Pro, DeepSWE, tau2-bench,
   and an AA Intelligence Index value only if the vendor quotes it with its version.
3. Identity: when the provider states that the model is the same model/checkpoint as another one (faster
   serving, alias, pricing tier), record it with the exact quote. Also record when it is clearly a
   different, tuned or smaller variant.
Skip: anonymous/stealth models with no official page (say so), image/audio-only claims, third-party blogs,
aggregators, Reddit, X posts that are not the vendor's official account.

Output JSON:
{"collected_at":"YYYY-MM-DD",
 "models":[{"model":"name as in the list","creator":"...","official_page":"https://... or null",
   "scores":[{"benchmark":"Terminal-Bench","version":"2.1","score":61.2,"harness":"... or null",
              "independent":false,"source":"https://...","note":null}],
   "same_as":{"model":"other model name","quote":"...","source":"https://..."} or null,
   "different_from":{"model":"...","quote":"...","source":"https://..."} or null,
   "context_tokens":null,"notes":"short French note or null"}],
 "unverified":["..."]}
Benchmark names: "Terminal-Bench", "SWE-bench Verified", "SWE-bench Pro", "DeepSWE", "tau2-bench",
"AA Intelligence Index". Scores as percent 0-100 (AA index as published). Reply in 5 lines max.
