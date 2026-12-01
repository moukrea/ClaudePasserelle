# Agentic benchmark brief

Use today's date; rely only on pages you fetch now. Never run git. Only write the output file.

Collect published agentic-coding scores from the benchmarks' OFFICIAL leaderboards (and, when a
model is missing there, the vendor's official announcement, flagged as vendor-reported). Never
invent a score. Start from the previous file `work/research/benchmarks.json` and refresh it.

1. Terminal-Bench (tbench.ai): every version that has a leaderboard (4.x, 3.0, 2.x), with harness and date.
2. SWE-bench (swebench.com): Verified "Bash Only" (mini-SWE-agent, independent) and all submissions;
   SWE-bench Pro public and private (labs.scale.com/leaderboard/swe_bench_pro).
3. DeepSWE (deepswe.datacurve.ai, Datacurve): v1.1 and v1, plus vendor-reported entries
   (Hugging Face datacurve/deep-swe leaderboard, vendor pages) in a separate block.

JS pages: use the public, login-free JSON endpoints the page itself calls; never bypass
authentication, encryption or a paywall. Keep the best entry per (model, benchmark version).

Output `work/research/benchmarks.json`:
{"collected_at":"YYYY-MM-DD","benchmarks":[{"benchmark":"Terminal-Bench","version":"4.1","source":"https://...",
 "independent":true,"entries":[{"model":"...","score":61.2,"harness":"...","date":"YYYY-MM-DD or null","note":null}]}],
 "unverified":["..."]}
Keep the benchmark names and version strings used by the previous file ("Terminal-Bench" / "4.1",
"SWE-bench" / "Verified - Bash Only (mini-SWE-agent)" / "Verified (all submissions)",
"SWE-bench Pro" / "Public ..." / "Private ...", "DeepSWE" / "v1.1" / "v1" / "v1.1 (vendor-reported)"):
tools/compile.py maps them to labels and priorities. Reply in a few lines: path, counts, gaps.
