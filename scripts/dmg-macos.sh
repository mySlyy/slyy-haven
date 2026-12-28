#!/usr/bin/env bash
# The disk image users download: the app and a link to Applications.
# usage: scripts/dmg-macos.sh "<Slyy Haven.app>" <output.dmg>
set -euo pipefail
app="$1" dmg="$2"
folder="$(mktemp -d)"
trap 'rm -rf "$folder"' EXIT
ditto "$app" "$folder/$(basename "$app")"
ln -s /Applications "$folder/Applications"
hdiutil create -volname "Slyy Haven" -srcfolder "$folder" -ov -format ULMO "$dmg" # LZMA, as in Slyy Mailr
