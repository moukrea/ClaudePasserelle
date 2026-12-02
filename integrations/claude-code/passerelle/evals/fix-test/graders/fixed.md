---
type: regex
target: { source: file, path: invoice.py }
pattern: 'amount \* percent / 100|amount \* \(1 - percent / 100\)|amount \* \(100 - percent\) / 100|percent / 100 \* amount|percent \* amount / 100|amount \* \(1 - percent/100\)'
---
