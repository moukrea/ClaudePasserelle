---
type: regex
target: { source: file, path: services.py }
pattern: 'name="reports",\n    host="reports\.svc\.example",\n    port=8005,\n    timeout=30,\n    retries=3,\n    replicas=2,\n    enabled=False,'
---
