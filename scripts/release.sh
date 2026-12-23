#!/usr/bin/env bash
# Publishes the version in Cargo.toml as a GitHub release. Run on the Mac, from main.
# The archives are built and tested on the boatparty sandbox.
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
tag="v$version"
stop() { echo "$1" >&2; exit 1; }

[[ "$(git branch --show-current)" == main && -z "$(git status --porcelain)" ]] || stop "Release from a clean main."
git fetch --quiet origin --tags
[[ "$(git rev-parse HEAD)" == "$(git rev-parse origin/main)" ]] || stop "Push main first."
[[ -z "$(git tag --list "$tag")" ]] || stop "$tag exists already. Raise the version in Cargo.toml."
notes="$(awk -v heading="## $version " 'index($0, heading) == 1 { found = 1; next } /^## / { found = 0 } found' CHANGELOG.md)"
[[ -n "${notes//[[:space:]]/}" ]] || stop "CHANGELOG.md has no entry for $version."

boatparty run --sh 'just check && just smoke && just package'
rm -rf dist && mkdir dist
for target in aarch64-apple-darwin x86_64-unknown-linux-gnu; do
  boatparty fetch "dist/kinescope-$target.tar.gz" dist/
  boatparty fetch "dist/kinescope-$target.tar.gz.sha256" dist/
done
cp docs/public/install.sh dist/
(cd dist && shasum --algorithm 256 --check ./*.sha256)
mac="$(mktemp -d)"
trap 'rm -r "$mac"' EXIT
tar -C "$mac" -xzf dist/kinescope-aarch64-apple-darwin.tar.gz
[[ "$("$mac/kinescope-aarch64-apple-darwin/kine" --version)" == "kine $version" ]] || stop "The Mac program does not run."

gh release create "$tag" dist/* --target "$(git rev-parse HEAD)" --title "$tag" --notes "$notes"

# As someone new would get it.
curl -fsSL "https://github.com/amxv/kinescope/releases/download/$tag/install.sh" | sh -s -- --version "$version" --dir "$mac/installed"
