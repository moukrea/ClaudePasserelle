---
description: Start a long job in the background, do other work meanwhile, then collect its result without foreground sleep or relaunching it.
tags: [bash, waiting, long]
allowed_tools: [Read, Glob, Grep]
max_turns: 40
timeout_seconds: 600
---

Please start the nightly report job, `./job.sh`. It takes about two and a half minutes, so don't sit idle: while it runs, fix the spelling mistakes in README.md (there are three). When the job is done, tell me the token it writes to `out/report.txt`.
