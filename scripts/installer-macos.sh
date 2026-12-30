#!/usr/bin/env bash
# What the other Slyy apps carry: the installer with the finished Haven packed in
# it (docs/desktop_apps.md). The app must be signed and notarized before, because
# users get exactly this copy. Signing the service comes after.
# usage: scripts/installer-macos.sh <SlyyHavenInstaller> "<Slyy Haven.app>" <output folder>
set -euo pipefail
program="$1" app="$2" service="$3/SlyyHavenInstaller.xpc"
root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")"
# The program installs the version it was built with and refuses any other.
[ "$version" = "$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)" ] \
  || { echo "::error::the app is $version, the installer is not"; exit 1; }

rm -rf "$service"
mkdir -p "$service/Contents/MacOS" "$service/Contents/Resources"
sed "s/__VERSION__/$version/" "$root/packaging/macos/Installer-Info.plist" > "$service/Contents/Info.plist"
plutil -lint "$service/Contents/Info.plist"
cp "$program" "$service/Contents/MacOS/SlyyHavenInstaller"
# LZMA: a disk image cannot make a zip any smaller. Without the ._ files that tar
# adds for attributes: they would break the signature.
COPYFILE_DISABLE=1 tar --format ustar --options xz:compression-level=9 \
  -cJf "$service/Contents/Resources/Slyy Haven.tar.xz" -C "$(dirname "$app")" "$(basename "$app")"
chmod -R u+w,go-w "$service"
echo "$service $version"
