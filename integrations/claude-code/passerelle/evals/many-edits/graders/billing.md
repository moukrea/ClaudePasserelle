---
type: regex
target: { source: file, path: services.py }
pattern: 'name="billing",\n    host="billing\.svc\.example",\n    port=8002,\n    timeout=45,\n    retries=5,\n    replicas=2,\n    enabled=True,'
---
