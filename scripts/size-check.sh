#!/usr/bin/env bash
# Fail if a release binary exceeds its byte budget. Prints size and headroom.
# usage: scripts/size-check.sh <binary> <limit-bytes>
set -euo pipefail
bin="$1"; limit="$2"
size=$(wc -c < "$bin" | tr -d ' ')
echo "size: $bin = $size bytes ($((size / 1024)) KB), limit $((limit / 1024)) KB, headroom $(((limit - size) / 1024)) KB"
if [ "$size" -gt "$limit" ]; then
  echo "::error::$bin is $size bytes, over the $limit byte budget"
  exit 1
fi
