---
type: regex
target: { source: file, path: app/db/rows.py }
pattern: '\bfetch_rows\b(?!_count)'
match: not_contains
---
