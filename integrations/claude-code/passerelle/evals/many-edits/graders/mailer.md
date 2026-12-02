---
type: regex
target: { source: file, path: services.py }
pattern: 'name="mailer",\n    host="mail\.internal\.example",\n    port=8004,\n    timeout=30,\n    retries=3,\n    replicas=2,\n    enabled=True,'
---
