#!/usr/bin/env bash
# Build Passerelle from this checkout and install it like a release (Linux).
#
# The daemon installs itself, the app, the user service and the Claude Code integration
# (`passerelle install`); it backs up ~/.claude/settings.json before touching it.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v cargo >/dev/null 2>&1 || { echo "cargo is required: https://rustup.rs" >&2; exit 1; }
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
case "$(uname -s)" in
  Linux)
    nice cargo build --release -p passerelle -p passerelle-app
    dist/package.sh linux target/release "$out"
    PASSERELLE_ARCHIVE="$out/passerelle-linux-x86_64.tar.gz" sh dist/install.sh ;;
  *)
    echo "The user service is only implemented on Linux. Elsewhere: cargo build --release, then" >&2
    echo "run target/release/passerelle serve and target/release/passerelle install --no-service." >&2
    exit 2 ;;
esac
