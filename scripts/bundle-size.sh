#!/usr/bin/env bash
# Installed size of an app bundle: sum of all file bytes (what the 1 MB budget
# counts), plus du -sk for reference. Fails above an optional byte limit.
# usage: scripts/bundle-size.sh <App.app> [limit-bytes]
set -euo pipefail
app="$1"; limit="${2:-}"
bytes() { wc -c < "$1" | tr -d ' '; }
for f in "$app/Contents/MacOS/"*; do
  echo "  $(basename "$f"): $(bytes "$f") bytes"
done
total=$(find "$app" -type f -exec cat {} + | wc -c | tr -d ' ')
files=$(find "$app" -type f | wc -l | tr -d ' ')
echo "bundle: $app = $total bytes ($((total / 1024)) KB) in $files files; du -sk: $(du -sk "$app" | cut -f1) KB"
if [ -n "$limit" ]; then
  echo "limit $limit bytes ($((limit / 1024)) KB), headroom $(((limit - total) / 1024)) KB"
  if [ "$total" -gt "$limit" ]; then
    echo "::error::$app is $total bytes, over the $limit byte budget"
    exit 1
  fi
fi
