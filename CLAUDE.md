# Claude Passerelle

Rust daemon + Tauri app routing Claude Code to foreign providers (see README.md).

## Model ranking skill

The repo also hosts the `update-model-ranking` project skill, which maintains the dashboard "Classement des modèles pour l’agentique en CLI": which LLMs can drive a coding agent in a CLI, where to get them, at what price, free or included in which plan, through which official CLI, and how they rank. Its data is meant to feed Passerelle (providers, free tiers, plans, CLIs).

- Everything the skill needs lives in `.claude/skills/update-model-ranking/` (scripts, config, page template, reports, scratch `work/`, gitignored). Use the skill for any refresh of the ranking, change to its method or page, or to recreate the artifact.
- At the repo root, the skill only owns `.env` (secrets, gitignored; template `.env.example`) `data/state.json` (persisted output, rewritten by every run through `tools/state.py save`; never edit it by hand) and `data/passerelle.json` (the slim export the daemon fetches from GitHub, written by the same save; its format is fixed by `docs/TIERS-CONTRACT.md`).
- The result is a standalone web page served by `tools/serve.py` (Python standard library); it is pushed to a claude.ai artifact only on request.
- Language: the dashboard is bilingual (French/English switch on the page); talk to the user and write the run report in their language (French or English); code, comments and skill files in English.

## Commits

Conventional Commits, subject line only, and only when asked.
