#!/usr/bin/env bash
# Have Apple notarize an app or disk image and attach the ticket, so that it
# opens on a Mac without internet as well.
# usage: scripts/notarize.sh <app or dmg>
# env:   NOTARY_KEY (base64 .p8), NOTARY_KEY_ID, NOTARY_ISSUER
set -euo pipefail
target="$1"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
(umask 077; base64 --decode <<< "$NOTARY_KEY" > "$work/key.p8")
auth=(--key "$work/key.p8" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER")

upload="$target"
if [ -d "$target" ]; then
  upload="$work/upload.zip"
  ditto -c -k --keepParent "$target" "$upload"
fi
xcrun notarytool submit "$upload" "${auth[@]}" --wait --timeout 30m --output-format json > "$work/result.json" || true
field() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get(sys.argv[2],""))' "$work/result.json" "$1"; }
status="$(field status)"
echo "notarization of $(basename "$target"): $status"
if [ "$status" != "Accepted" ]; then
  xcrun notarytool log "$(field id)" "${auth[@]}" || true
  echo "::error::notarization: $status"
  exit 1
fi
xcrun stapler staple "$target"
xcrun stapler validate "$target"
