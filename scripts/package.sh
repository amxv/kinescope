#!/usr/bin/env bash
# Builds the release archives on the Linux sandbox: one for each system, with a checksum.
# Needs the macOS SDK, see build-macos.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
command -v nasm >/dev/null || { echo "nasm is missing. Without it the encoder is slow." >&2; exit 1; }
rm -rf dist
mkdir dist

pack() {
  local target="$1" binary="$2" name="kinescope-$1"
  mkdir "dist/$name"
  cp "$binary" README.md CHANGELOG.md LICENSE THIRD-PARTY-LICENSES.txt skills/kinescope/SKILL.md "dist/$name/"
  tar -C dist --sort=name --owner=0 --group=0 --numeric-owner -czf "dist/$name.tar.gz" "$name"
  rm -r "dist/$name"
  (cd dist && sha256sum "$name.tar.gz" >"$name.tar.gz.sha256")
}

cargo build --locked --release
[[ "$(target/release/kine --version)" == "kine $version" ]]
pack x86_64-unknown-linux-gnu target/release/kine
scripts/build-macos.sh aarch64-apple-darwin
pack aarch64-apple-darwin target/aarch64-apple-darwin/release/kine
cat dist/*.sha256
