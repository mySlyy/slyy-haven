#!/usr/bin/env bash
# Build "Slyy Haven.app": the tray app (Swift/AppKit) with havend inside and the
# launch agent plist that runs it.
#
# usage: scripts/bundle-macos.sh [--target aarch64-apple-darwin|x86_64-apple-darwin]
#                                [--out DIR] [--no-cargo] [--limit BYTES]
#
#   --target    Rust target; the tray is compiled for the same arch (default: host arch)
#   --out       output directory (default: target/<target>/bundle)
#   --no-cargo  reuse target/<target>/release/havend instead of building it
#   --limit     fail if the installed size (sum of file bytes) exceeds BYTES
#
# HAVEN_TEAM_ID is passed through to cargo (socket path, signature checks).
# The result is ad-hoc signed (havend: ai.slyy.havend, app: ai.slyy.haven);
# release signing re-signs it with a Developer ID (see .github/workflows/ci.yml).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
case "$(uname -m)" in
  arm64 | aarch64) target=aarch64-apple-darwin ;;
  *) target=x86_64-apple-darwin ;;
esac
out=""
cargo_build=1
limit=""
while [ $# -gt 0 ]; do
  case "$1" in
    --target) target="$2"; shift 2 ;;
    --out) out="$2"; shift 2 ;;
    --no-cargo) cargo_build=0; shift ;;
    --limit) limit="$2"; shift 2 ;;
    -h | --help) sed -n '2,15p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

case "$target" in
  aarch64-apple-darwin) swift_target=arm64-apple-macos13.0 ;;
  x86_64-apple-darwin) swift_target=x86_64-apple-macos13.0 ;;
  *) echo "unsupported target: $target" >&2; exit 2 ;;
esac
out="${out:-$root/target/$target/bundle}"
src="$root/macos/HavenTray"
app="$out/Slyy Haven.app"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)"

# 1. havend
if [ "$cargo_build" = 1 ]; then
  (cd "$root" && cargo build --release --target "$target" -p havend)
fi
havend="$root/target/$target/release/havend"
[ -x "$havend" ] || { echo "missing $havend" >&2; exit 1; }

# 2. tray (AppKit, no SwiftUI, no packages)
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Library/LaunchAgents"
if command -v xcrun > /dev/null 2>&1; then swiftc=(xcrun swiftc); else swiftc=(swiftc); fi
"${swiftc[@]}" -Osize -parse-as-library -target "$swift_target" \
  -framework AppKit -framework ServiceManagement \
  -Xlinker -dead_strip \
  -o "$app/Contents/MacOS/HavenTray" "$src"/Sources/*.swift
strip -x "$app/Contents/MacOS/HavenTray"

# 3. assemble
cp "$havend" "$app/Contents/MacOS/havend"
sed "s/__VERSION__/$version/g" "$src/Info.plist" > "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"
cp "$src/ai.slyy.havend.plist" "$app/Contents/Library/LaunchAgents/"
for lproj in "$src"/Resources/*.lproj; do
  mkdir -p "$app/Contents/Resources/$(basename "$lproj")"
  cp "$lproj"/*.strings "$app/Contents/Resources/$(basename "$lproj")/"
done
if command -v plutil > /dev/null 2>&1; then
  plutil -lint "$app/Contents/Info.plist" "$app/Contents/Library/LaunchAgents/ai.slyy.havend.plist" \
    "$app"/Contents/Resources/*.lproj/*.strings
fi

# 4. ad-hoc signature (inner binary first, then the bundle)
if command -v codesign > /dev/null 2>&1; then
  codesign --force --sign - --identifier ai.slyy.havend "$app/Contents/MacOS/havend"
  codesign --force --sign - --identifier ai.slyy.haven "$app"
fi

# 5. size
"$root/scripts/bundle-size.sh" "$app" ${limit:+"$limit"}
