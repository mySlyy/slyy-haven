#!/usr/bin/env bash
# "Slyy Haven.app" from the small daemon (crates/haven-lite) and the small window
# (window/). Signing, the disk image (scripts/dmg-macos.sh) and notarization come
# after, as for the current app. See scripts/build-macos.sh for the compiler flags;
# this daemon needs only `core` and `alloc` of the library.
# usage: HAVEN_TEAM_ID=... scripts/small-macos.sh <output folder>
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
app="$1/Slyy Haven.app"
toolchain=1.99.0
target=aarch64-apple-darwin
export MACOSX_DEPLOYMENT_TARGET=13.0
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)"
[ -n "$version" ] || { echo "::error::no version in Cargo.toml"; exit 1; }
unused="-no_function_starts,-no_exported_symbols"

rustup toolchain install "$toolchain" --profile minimal --component rust-src --target "$target"
# Constants go next to the pointers to them, into a page that is in the file anyway.
(cd "$root" && RUSTC_BOOTSTRAP=1 \
  RUSTFLAGS="-Zunstable-options -Cpanic=immediate-abort -Zlocation-detail=none -Clink-arg=-Wl,-fixup_chains,$unused,-rename_section,__TEXT,__const,__DATA_CONST,__rodata" \
  cargo "+$toolchain" build --release --locked -p haven-lite --target "$target" \
  -Zbuild-std=core,alloc -Zbuild-std-features=optimize_for_size)

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/target/$target/release/havend-lite" "$app/Contents/MacOS/havend"
xcrun clang -arch arm64 -Oz -Wall -Werror -fno-objc-arc "$root/window/main.m" \
  -framework Cocoa -framework ServiceManagement -Wl,-dead_strip,"$unused" -o "$app/Contents/MacOS/SlyyHaven"
strip -rSTx "$app/Contents/MacOS/SlyyHaven"
sed "s/__VERSION__/$version/" "$root/window/Info.plist" > "$app/Contents/Info.plist"
cp -R "$root/window/AppIcon.icns" "$root/window/de.lproj" "$app/Contents/Resources/"
chmod -R u+w,go-w "$app"
plutil -lint "$app/Contents/Info.plist" "$app"/Contents/Resources/*.lproj/*.strings
echo "$app $version"
