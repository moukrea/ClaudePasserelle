---
type: regex
target: { source: file, path: services.py }
pattern: '(?:port=80(?:0[07-9]|1[0-9]),\n    timeout=30,\n    retries=3,\n    replicas=2,\n    enabled=True,\n\)[\s\S]*?){14}ALL = \[GATEWAY, AUTH, BILLING, SEARCH, MAILER, REPORTS, LEDGER, CATALOG, INVENTORY, SHIPPING, PRICING, REVIEWS, MEDIA, AUDIT, NOTIFY, EXPORT, IMPORT, SCHEDULER, METRICS, ARCHIVE\]'
---
