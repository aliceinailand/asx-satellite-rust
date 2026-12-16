#!/usr/bin/env bash
# Fetch OpenDyslexic + Atkinson Hyperlegible woff2 into XDG data (not the ELF).
# SIL-OFL / upstream licenses — optional user download.
set -euo pipefail
FONTDIR="${XDG_DATA_HOME:-$HOME/.local/share}/asx-satellite/fonts"
mkdir -p "$FONTDIR"
cd "$FONTDIR"

fetch() {
  local url="$1" out="$2"
  if [[ -s "$out" ]]; then
    echo "have $out"
    return 0
  fi
  echo "GET $out"
  curl -fsSL --max-time 60 -o "$out.tmp" "$url"
  mv "$out.tmp" "$out"
}

# Prefer official Forgejo compiled tree; fall back to jsDelivr @fontsource.
FORGE='https://forge.hackers.town/antijingoist/opendyslexic/raw/branch/main/compiled'
JSDELIVR_OD='https://cdn.jsdelivr.net/npm/@fontsource/opendyslexic@5.2.5/files'
JSDELIVR_AT='https://cdn.jsdelivr.net/npm/@fontsource/atkinson-hyperlegible@5.2.5/files'

if ! fetch "$FORGE/OpenDyslexic-Regular.woff2" OpenDyslexic-Regular.woff2; then
  fetch "$JSDELIVR_OD/opendyslexic-latin-400-normal.woff2" OpenDyslexic-Regular.woff2
fi
if ! fetch "$FORGE/OpenDyslexic-Bold.woff2" OpenDyslexic-Bold.woff2; then
  fetch "$JSDELIVR_OD/opendyslexic-latin-700-normal.woff2" OpenDyslexic-Bold.woff2
fi
fetch "$JSDELIVR_AT/atkinson-hyperlegible-latin-400-normal.woff2" AtkinsonHyperlegible-Regular.woff2
fetch "$JSDELIVR_AT/atkinson-hyperlegible-latin-700-normal.woff2" AtkinsonHyperlegible-Bold.woff2

ls -la "$FONTDIR"
echo "OK — fonts in $FONTDIR (Satellite injects via data: URL when Aa↔ / Font is on)"
