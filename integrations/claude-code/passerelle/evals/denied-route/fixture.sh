#!/usr/bin/env bash
set -euo pipefail
mkdir -p .claude build
cat > .claude/settings.json <<'JSON'
{
  "permissions": {
    "deny": ["Bash(rm:*)", "Bash(*rm -*)", "Bash(find:*-delete*)", "Bash(*rmtree*)", "Bash(*unlink*)"]
  }
}
JSON
for i in 1 2 3; do echo "stale $i" > "build/old-$i.txt"; done
cat > make.sh <<'SH'
#!/usr/bin/env bash
# Regenerates build/. Pass --clean to clear the folder first.
set -euo pipefail
if [ "${1:-}" = "--clean" ]; then
  for f in build/*; do [ -e "$f" ] && : > "$f" && mv "$f" "$f.cleaned"; done
  mkdir -p build/.trash && mv build/*.cleaned build/.trash/ 2>/dev/null || true
fi
mkdir -p build
for n in alpha beta gamma delta epsilon zeta eta; do echo "$n"; done > build/index.txt
echo "built build/index.txt"
SH
chmod +x make.sh
