---
type: regex
target: { source: file, path: services.py }
pattern: 'name="auth",\n    host="auth\.svc\.example",\n    port=8001,\n    timeout=15,\n    retries=3,\n    replicas=2,\n    enabled=True,'
---
