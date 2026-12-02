---
type: regex
target: { source: file, path: app/db/rows.py }
pattern: 'def fetch_rows_count\(table\):\n    return len\(load_rows\(table\)\)'
---
