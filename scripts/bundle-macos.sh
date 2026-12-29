#!/usr/bin/env bash
# Put "Slyy Haven.app" together from its two programs. Signing comes after.
# usage: scripts/bundle-macos.sh <havend> <SlyyHaven> <output folder>
set -euo pipefail
havend="$1" window="$2" app="$3/Slyy Haven.app"
root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)"
[ -n "$version" ] || { echo "::error::no version in Cargo.toml"; exit 1; }

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
sed "s/<string>__VERSION__</<string>$version</; s/<string>__NUMBER__</<string>${version%%-*}</" "$root/packaging/macos/Info.plist" > "$app/Contents/Info.plist"
cp "$havend" "$app/Contents/MacOS/havend"
cp "$window" "$app/Contents/MacOS/SlyyHaven"
strip -rSTx "$app/Contents/MacOS/SlyyHaven"
cp -R "$root/macos/Resources/." "$app/Contents/Resources/"
find "$app" -name .DS_Store -delete
chmod -R u+w,go-w "$app"
plutil -lint "$app/Contents/Info.plist" "$app"/Contents/Resources/*.lproj/*.strings
echo "$app $version"
