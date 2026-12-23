#!/usr/bin/env bash
# Refresh the bundled Mozilla Public Suffix List (offline eTLD+1 data).
# Run monthly. Satellite never fetches the list at runtime.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
dest="$root/crates/copper-core/assets/public_suffix_list.dat"
url="https://publicsuffix.org/list/public_suffix_list.dat"
curl -fsSL -o "$dest" "$url"
bytes="$(wc -c < "$dest" | tr -d ' ')"
echo "Wrote $dest ($bytes bytes). Rebuild copper-core to pick it up."
