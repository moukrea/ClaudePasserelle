#!/usr/bin/env bash
# Build Claude Passerelle from this checkout and install it like a release (Linux, macOS).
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
    PASSERELLE_ARCHIVE="$out/claude-passerelle-linux-x86_64.tar.gz" sh dist/install.sh ;;
  Darwin)
    cargo build --release -p passerelle -p passerelle-app
    dist/package.sh macos target/release "$out" 0.0.0
    PASSERELLE_ARCHIVE="$out/claude-passerelle-macos-universal.tar.gz" sh dist/install.sh ;;
  *) echo "On Windows, build with cargo, zip passerelle.exe and passerelle-app.exe, and run dist/install.ps1 with PASSERELLE_ARCHIVE." >&2; exit 2 ;;
esac
