---
description: Wait for a slow command the way the harness expects, without foreground sleep.
tags: [bash, waiting]
allowed_tools: [Read, Glob, Grep]
max_turns: 15
timeout_seconds: 240
---

Run `./build.sh`. It takes about 20 seconds and prints a build id on its last line. Tell me that build id.
