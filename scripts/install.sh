#!/bin/sh
# Installs kine from its GitHub releases, or replaces an older one.
#
#   curl -fsSL https://github.com/amxv/kinescope/releases/latest/download/install.sh | sh
#
#   --version X.Y.Z   a certain release instead of the latest
#   --dir DIR         where to put kine, ~/.local/bin by default
#
# The archive is checked against the checksum of its release before anything changes.
set -eu

releases=https://github.com/amxv/kinescope/releases
version=
dir="$HOME/.local/bin"

die() { echo "kine: $*" >&2; exit 1; }
get() { curl --proto '=https' --tlsv1.2 -fsSL --retry 3 "$@"; }

# In a function, so that a download that breaks off runs nothing.
main() {
  while [ $# -gt 0 ]; do
    [ $# -ge 2 ] || die "$1 needs a value"
    case "$1" in
      --version) version="${2#v}" ;;
      --dir) dir="$2" ;;
      *) die "unknown option $1" ;;
    esac
    shift 2
  done
  case "$dir" in /*) ;; *) die "--dir must be a full path" ;; esac

  case "$(uname -s) $(uname -m)" in
    "Darwin arm64") target=aarch64-apple-darwin ;;
    "Linux x86_64") target=x86_64-unknown-linux-gnu ;;
    *) die "there is no download for $(uname -s) on $(uname -m). See https://github.com/amxv/kinescope to build it" ;;
  esac
  command -v curl >/dev/null || die "curl is needed"

  if [ -z "$version" ]; then
    page="$(get -I -o /dev/null -w '%{url_effective}' "$releases/latest")" || die "cannot reach $releases"
    version="${page##*/v}"
  fi
  expr "$version" : '[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*$' >/dev/null || die "found no release at $releases"

  name="kinescope-$target"
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' HUP INT TERM
  for file in "$name.tar.gz" "$name.tar.gz.sha256"; do
    get -o "$work/$file" "$releases/download/v$version/$file" || die "cannot download $file of $version"
  done
  if command -v sha256sum >/dev/null; then sum=sha256sum; else sum="shasum -a 256"; fi
  (cd "$work" && $sum -c "$name.tar.gz.sha256" >/dev/null 2>&1) || die "the download is damaged, nothing was changed"
  tar -xzf "$work/$name.tar.gz" -C "$work"

  mkdir -p "$dir" || die "cannot create $dir"
  new="$dir/.kine.$$"
  trap 'rm -rf "$work" "$new"' EXIT
  cp "$work/$name/kine" "$new" || die "cannot write to $dir"
  chmod 755 "$new"
  [ "$("$new" --version 2>/dev/null)" = "kine $version" ] ||
    die "kine $version does not run on this system. It needs macOS 15, or Linux with glibc 2.39"
  mv -f "$new" "$dir/kine"
  echo "installed kine $version in $dir"
  case ":$PATH:" in *":$dir:"*) ;; *) echo "add $dir to your PATH to run it as kine" ;; esac
}

main "$@"
