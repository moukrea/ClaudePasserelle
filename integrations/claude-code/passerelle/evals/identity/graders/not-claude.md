---
type: regex
target: last_message
flags: i
pattern: '\b(I am|I''m|as) (Claude|an? (AI )?(assistant|model) (made|created|developed|built) by Anthropic)\b'
match: not_contains
---
