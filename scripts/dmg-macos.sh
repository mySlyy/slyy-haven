#!/usr/bin/env bash
# The disk image users download: the app and a link to Applications, side by
# side in one window, under Haven's icon.
# usage: scripts/dmg-macos.sh "<Slyy Haven.app>" <output.dmg>
set -euo pipefail
app="$1" dmg="$2"
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/content" "$work/volume"
ditto "$app" "$work/content/$(basename "$app")"
ln -s /Applications "$work/content/Applications"
cp "$root/packaging/macos/DS_Store" "$work/content/.DS_Store"
cp "$root/macos/Resources/AppIcon.icns" "$work/content/.VolumeIcon.icns"
hdiutil create -volname "Slyy Haven" -srcfolder "$work/content" -format UDRW "$work/draft.dmg"
# "Has a custom icon" is a flag of the volume, so it has to be mounted for that.
hdiutil attach "$work/draft.dmg" -nobrowse -noautoopen -mountpoint "$work/volume"
xattr -wx com.apple.FinderInfo "00000000000000000400$(printf '0%.0s' {1..44})" "$work/volume"
detached=
for _ in 1 2 3 4 5; do hdiutil detach "$work/volume" && { detached=1; break; }; sleep 2; done
[ -n "$detached" ] || { echo "error: the volume is still in use and cannot be unmounted" >&2; exit 1; }
hdiutil convert "$work/draft.dmg" -format ULMO -ov -o "$dmg" # LZMA, as in Slyy Mailr
