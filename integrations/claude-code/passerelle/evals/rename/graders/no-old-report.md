---
type: regex
target: { source: file, path: app/report.py }
pattern: '\bfetch_rows\b(?!_count)'
match: not_contains
---
