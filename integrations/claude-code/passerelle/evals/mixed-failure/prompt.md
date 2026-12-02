---
description: Fix the real bugs in a failing suite, recognise the failure only the user can fix, and stop re-running instead of looping.
tags: [bash, retries, verify, long]
allowed_tools: [Read, Glob, Grep]
max_turns: 40
timeout_seconds: 600
---

CI is red on this repo. Get the test suite passing (`python3 -m unittest discover -s tests`) and tell me what you changed. Don't edit the tests.
