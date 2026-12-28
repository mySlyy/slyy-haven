#!/usr/bin/env bash
# Fail if a release binary or app exceeds its byte budget. Prints size and headroom.
# usage: scripts/size-check.sh <binary or .app> <limit-bytes>
set -euo pipefail
item="$1"; limit="$2"
size=$(find "$item" -type f -exec cat {} + | wc -c | tr -d ' ')
echo "size: $item = $size bytes ($((size / 1024)) KB), limit $((limit / 1024)) KB, headroom $(((limit - size) / 1024)) KB"
if [ "$size" -gt "$limit" ]; then
  echo "::error::$item is $size bytes, over the $limit byte budget"
  exit 1
fi
