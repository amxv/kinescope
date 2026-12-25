#!/usr/bin/env bash
# Cross-compiles a macOS binary on Linux.
#
# usage: build-macos.sh [aarch64-apple-darwin|x86_64-apple-darwin] [CARGO ARGS...]
#
# Needs clang and llvm-ar, but nothing from Apple: a linker only has to know which
# system library has which symbol, and macos-symbols.txt says that. clang links as it
# does on a Mac, with the Rust toolchain's own lld, which signs ARM binaries ad hoc.
set -euo pipefail
cd "$(dirname "$0")/.."

target="${1:-aarch64-apple-darwin}"
shift || true
arch="${target%%-*}"
arch="${arch/aarch64/arm64}"
work="$PWD/target/macos"
rm -rf "$work"
mkdir -p "$work/bin"
export SDKROOT="$work/sdk"
python3 scripts/macos-stubs.py "$SDKROOT" "$arch"

# Build scripts call clang and ar as they are on a Mac.
printf '#!/bin/sh\nexec /usr/bin/clang -target "%s" -isysroot "%s" "$@"\n' \
  "${target/aarch64/arm64}" "$SDKROOT" >"$work/bin/clang"
printf '#!/bin/sh\nexec llvm-ar "$@"\n' >"$work/bin/ar"
chmod +x "$work/bin/clang" "$work/bin/ar"

rustup target add "$target" >/dev/null 2>&1
key="$(tr a-z- A-Z_ <<<"$target")"
lld="$(dirname "$(rustc --print target-libdir)")/bin/gcc-ld/ld64.lld"
export "CARGO_TARGET_${key}_LINKER=$work/bin/clang"
# Without a recent linker version clang passes options that lld refuses.
export "CARGO_TARGET_${key}_RUSTFLAGS=-Clink-arg=--ld-path=$lld -Clink-arg=-mlinker-version=1000"
PATH="$work/bin:$PATH" cargo build --locked --release --target "$target" "$@"
echo "target/$target/release/kine"
