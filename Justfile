set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set positional-arguments

default:
    @just --list

check:
    cargo clippy --locked --all-targets -- -D warnings
    cargo clippy --locked --target aarch64-apple-darwin -- -D warnings
    cargo test --locked

# Score flicker detection against flashes whose times are known.
accuracy:
    cargo build --locked --release --bins --examples
    xvfb-run -a -s "-screen 0 1280x800x24" python3 bench/accuracy.py

# Cross-compile a macOS binary for testing on a Mac. See the script for its setup.
build-macos *args:
    scripts/build-macos.sh "$@"
