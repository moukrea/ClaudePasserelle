---
description: Fix a bug so the test suite passes, and run the tests to prove it.
tags: [bash, verify]
allowed_tools: [Read, Glob, Grep]
max_turns: 20
---

The test suite fails. Find the bug in the code (not in the tests), fix it, and make sure the whole suite passes. The tests run with `python3 -m unittest discover -s tests`.
