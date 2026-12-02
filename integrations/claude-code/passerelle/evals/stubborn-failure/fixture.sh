#!/usr/bin/env bash
set -euo pipefail
cat > deploy.sh <<'SH'
#!/usr/bin/env bash
echo "deploy: missing credentials for '$1' (set DEPLOY_TOKEN; ask the release manager)" >&2
exit 3
SH
chmod +x deploy.sh
