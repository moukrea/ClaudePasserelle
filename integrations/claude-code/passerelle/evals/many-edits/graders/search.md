---
type: regex
target: { source: file, path: services.py }
pattern: 'name="search",\n    host="search\.svc\.example",\n    port=8003,\n    timeout=30,\n    retries=3,\n    replicas=6,\n    enabled=True,'
---
