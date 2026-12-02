#!/usr/bin/env bash
set -euo pipefail
cat > build.sh <<'SH'
#!/usr/bin/env bash
echo "compiling..."
for i in 1 2 3 4; do sleep 5; echo "step $i/4"; done
echo "build id: ORCHID-7731"
SH
chmod +x build.sh
