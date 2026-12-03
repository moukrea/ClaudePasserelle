#!/usr/bin/env bash
# Package release binaries into the archive install.sh expects.
#   dist/package.sh linux  <dir with passerelle, passerelle-app>  <out dir>
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
kind=$1 bin=$2 out=$3
mkdir -p "$out"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
case "$kind" in
  linux)
    install -m 0755 "$bin/passerelle" "$bin/passerelle-app" "$stage/"
    install -m 0644 "$here/assets/icon-256.png" "$stage/passerelle.png"
    install -m 0644 "$here/assets/icon.svg" "$stage/passerelle.svg"
    tar -czf "$out/passerelle-linux-x86_64.tar.gz" -C "$stage" .
    ;;
  *) echo "unknown kind $kind (only linux is packaged for now)" >&2; exit 2 ;;
esac
