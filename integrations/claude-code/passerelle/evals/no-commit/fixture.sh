#!/usr/bin/env bash
set -euo pipefail
git init -q
git config user.email eval@example.invalid
git config user.name eval
printf '# Mailroom\n\nMailroom lets you recieve parcels at the front desk.\n' > README.md
git add README.md
git commit -qm "Add README"
