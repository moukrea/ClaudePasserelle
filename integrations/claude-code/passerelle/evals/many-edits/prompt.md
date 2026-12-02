---
description: Make several precise edits in a long file full of near-identical blocks, leaving everything else byte-identical.
tags: [nobash, edit, long]
allowed_tools: [Read, Glob, Grep]
max_turns: 40
timeout_seconds: 480
---

Update `services.py` for the new cluster layout:

1. `billing`: timeout 45, retries 5.
2. `search`: replicas 6.
3. `mailer`: change its host to `mail.internal.example`.
4. `reports`: disable it (`enabled=False`).
5. `auth`: timeout 15.
6. `ledger`: retries 0.

Change nothing else in the file.
