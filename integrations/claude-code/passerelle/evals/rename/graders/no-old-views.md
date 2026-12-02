---
type: regex
target: { source: file, path: app/web/views.py }
pattern: '\bfetch_rows\b(?!_count)'
match: not_contains
---
