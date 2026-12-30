#!/usr/bin/env bash
# The programs of Slyy Haven as they ship: havend, the app's window, and the
# installer that other Slyy apps carry.
#
# The standard library is compiled along with the Rust programs, for size and without
# the texts of panics, so that only what they use gets into the file: half the bytes
# of a plain `cargo build --release`, which works as well. The compiler is a stable
# release. Cargo lets it do this only with RUSTC_BOOTSTRAP and may change how, so the
# version is pinned: raise it on purpose, together with a look at the size.
# usage: scripts/build-macos.sh
set -euo pipefail
cd "$(dirname "$0")/.."
toolchain=1.99.0
target=aarch64-apple-darwin
# Tables that only debuggers and programs loading this one would read.
unused="-no_function_starts -no_exported_symbols"

rustup toolchain install "$toolchain" --profile minimal --component rust-src --target "$target"
for program in havend haven-installer; do
  RUSTC_BOOTSTRAP=1 MACOSX_DEPLOYMENT_TARGET=13.0 \
    RUSTFLAGS="-Zunstable-options -Cpanic=immediate-abort -Zlocation-detail=none -Clink-arg=-Wl,-fixup_chains,${unused// /,}" \
    cargo "+$toolchain" build --release --locked -p "$program" --target "$target" \
    -Zbuild-std=std,panic_abort -Zbuild-std-features=optimize_for_size
done

# shellcheck disable=SC2086 # one -Xlinker for each flag
swift build -c release --package-path macos --product SlyyHaven --arch arm64 \
  -Xswiftc -Osize -Xswiftc -gnone $(printf -- '-Xlinker %s ' $unused)
