---
type: regex
target: { source: file, path: services.py }
pattern: 'name="ledger",\n    host="ledger\.svc\.example",\n    port=8006,\n    timeout=30,\n    retries=0,\n    replicas=2,\n    enabled=True,'
---
