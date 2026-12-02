#!/usr/bin/env bash
set -euo pipefail
cat > settings.json <<'JSON'
{
  "name": "orchard",
  "port": 8417,
  "features": { "beta_search": true, "dark_mode": false },
  "owners": ["ana", "bo", "chen"],
  "retention_days": 93
}
JSON
