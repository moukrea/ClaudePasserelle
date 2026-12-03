#!/bin/sh
# Claude Passerelle installer for Linux and macOS. Installs or updates, for the current user only.
#
#   curl -fsSL https://github.com/moukrea/ClaudePasserelle/releases/latest/download/install.sh | sh
#
# The daemon then installs itself, the app, the user service (systemd on Linux, a LaunchAgent on
# macOS) and the Claude Code integration (`passerelle install`), backing up
# ~/.claude/settings.json before touching it.
#
# Options (environment):
#   PASSERELLE_VERSION=1.2.3     a given release instead of the latest
#   PASSERELLE_ARCHIVE=path      install from a local archive (development)
#   PASSERELLE_NO_LAUNCH=1       do not open the app at the end
set -eu

REPO="moukrea/ClaudePasserelle"

say() { printf '\033[1m%s\033[0m\n' "$*"; }
warn() { printf '\033[33m%s\033[0m\n' "$*" >&2; }
die() { printf '\033[31mError: %s\033[0m\n' "$*" >&2; exit 1; }

fetch() { # url dest
  if command -v curl >/dev/null 2>&1; then curl -fsSL --retry 3 -o "$2" "$1"
  elif command -v wget >/dev/null 2>&1; then wget -q -O "$2" "$1"
  else die "curl or wget is needed"; fi
}

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

os=$(uname -s)
arch=$(uname -m)
case "$os" in
  Linux)
    [ "$arch" = "x86_64" ] || die "Linux $arch is not supported yet (x86_64 only)."
    asset="claude-passerelle-linux-x86_64.tar.gz" ;;
  Darwin) asset="claude-passerelle-macos-universal.tar.gz" ;;
  *) die "$os is not supported by this script. On Windows, run in PowerShell: irm https://github.com/$REPO/releases/latest/download/install.ps1 | iex" ;;
esac

if [ "$os" = "Linux" ] && { ! command -v systemctl >/dev/null 2>&1 || ! systemctl --user show-environment >/dev/null 2>&1; }; then
  die "Claude Passerelle runs as a systemd user service, and no systemd user session was found."
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

if [ -n "${PASSERELLE_ARCHIVE:-}" ]; then
  cp "$PASSERELLE_ARCHIVE" "$tmp/$asset"
else
  if [ -n "${PASSERELLE_VERSION:-}" ]; then
    base="https://github.com/$REPO/releases/download/v${PASSERELLE_VERSION#v}"
  else
    base="https://github.com/$REPO/releases/latest/download"
  fi
  say "Downloading Claude Passerelle…"
  fetch "$base/$asset" "$tmp/$asset"
  fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS"
  want=$(grep " $asset\$" "$tmp/SHA256SUMS" | cut -d' ' -f1)
  [ -n "$want" ] && [ "$want" = "$(sha256 "$tmp/$asset")" ] || die "the download is corrupted (checksum mismatch)"
fi
mkdir "$tmp/x"
tar -xzf "$tmp/$asset" -C "$tmp/x"

command -v claude >/dev/null 2>&1 || warn "Claude Code (claude) was not found on this machine: install it first, Claude Passerelle routes its requests."

if [ "$os" = "Linux" ]; then
  bin="$HOME/.local/bin"
  data="${XDG_DATA_HOME:-$HOME/.local/share}"
  mkdir -p "$data/icons/hicolor/256x256/apps" "$data/icons/hicolor/scalable/apps"
  cp "$tmp/x/claude-passerelle.png" "$data/icons/hicolor/256x256/apps/claude-passerelle.png"
  cp "$tmp/x/claude-passerelle.svg" "$data/icons/hicolor/scalable/apps/claude-passerelle.svg"
  # The icons' names before the app became Claude Passerelle.
  rm -f "$data/icons/hicolor/256x256/apps/passerelle.png" "$data/icons/hicolor/scalable/apps/passerelle.svg"
  touch "$data/icons/hicolor" "$data/icons/hicolor/scalable/apps" "$data/icons/hicolor/256x256/apps"
  gtk-update-icon-cache -q -t -f "$data/icons/hicolor" >/dev/null 2>&1 || true

  # The daemon copies itself and the app to ~/.local/bin, writes the desktop entry and the
  # systemd user service, waits for the proxy to answer, then wires Claude Code.
  say "Installing Claude Passerelle…"
  "$tmp/x/passerelle" install || die "passerelle install failed; run '$bin/passerelle doctor' for details"
  update-desktop-database "$data/applications" >/dev/null 2>&1 || true

  # The window needs WebKitGTK 4.1.
  if command -v ldconfig >/dev/null 2>&1 && ! ldconfig -p 2>/dev/null | grep -q 'libwebkit2gtk-4.1'; then
    warn "The window needs WebKitGTK 4.1. Install it with your package manager, for example:"
    warn "  Debian/Ubuntu: sudo apt install libwebkit2gtk-4.1-0    Fedora: sudo dnf install webkit2gtk4.1    Arch: sudo pacman -S webkit2gtk-4.1"
  fi

  case ":$PATH:" in *":$bin:"*) ;; *) warn "Add $bin to your PATH to use the 'passerelle' command." ;; esac

  if [ -z "${PASSERELLE_NO_LAUNCH:-}" ] && { [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; }; then
    pkill -x passerelle-app 2>/dev/null || true
    sleep 1
    if command -v systemd-run >/dev/null 2>&1; then
      systemd-run --user --collect --quiet --unit "passerelle-app-$$" "$bin/passerelle-app" >/dev/null 2>&1 \
        || (nohup "$bin/passerelle-app" >/dev/null 2>&1 &)
    else
      (nohup "$bin/passerelle-app" >/dev/null 2>&1 &)
    fi
  fi

else
  # macOS: the app bundle goes to ~/Applications; its daemon links the command into
  # ~/.local/bin and loads the LaunchAgent.
  apps="$HOME/Applications"
  app="$apps/Claude Passerelle.app"
  mkdir -p "$apps"
  pkill -x passerelle-app 2>/dev/null || true
  rm -rf "$app.new"
  cp -R "$tmp/x/Claude Passerelle.app" "$app.new"
  xattr -dr com.apple.quarantine "$app.new" 2>/dev/null || true
  rm -rf "$app"
  mv "$app.new" "$app"
  say "Installing Claude Passerelle…"
  "$app/Contents/MacOS/passerelle" install || die "passerelle install failed; run '$app/Contents/MacOS/passerelle doctor' for details"
  case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) warn "Add $HOME/.local/bin to your PATH to use the 'passerelle' command." ;; esac
  [ -n "${PASSERELLE_NO_LAUNCH:-}" ] || open "$app"
fi

say "Claude Passerelle is installed. New Claude Code sessions go through it."
