#!/usr/bin/env bash
# Source installer for Passerelle (Linux/macOS).
#
# Builds the daemon and the Tauri app, then lets the daemon install itself,
# the app, the user service and the Claude Code integration. It backs up
# ~/.claude/settings.json before touching it.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo is required: https://rustup.rs" >&2
  exit 1
fi

echo "Building passerelle and passerelle-app (release)…"
cargo build --release -p passerelle -p passerelle-app

echo "Installing the binary, the GUI, the user service and Claude Code settings…"
exec "$ROOT/target/release/passerelle" install
