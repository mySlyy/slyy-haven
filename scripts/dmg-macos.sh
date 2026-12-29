#!/usr/bin/env bash
# The disk image users download: the app and a link to Applications, side by
# side in one window. HFS+ because an empty APFS volume is already larger.
# usage: scripts/dmg-macos.sh "<Slyy Haven.app>" <output.dmg>
set -euo pipefail
app="$1" dmg="$2"
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/content"
ditto "$app" "$work/content/$(basename "$app")"
ln -s /Applications "$work/content/Applications"
cp "$root/packaging/macos/DS_Store" "$work/content/.DS_Store"
# LZMA, as in Slyy Mailr
hdiutil create -volname "Slyy Haven" -srcfolder "$work/content" -fs HFS+ -format ULMO -ov "$dmg"
