set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set positional-arguments

default:
    @just --list

fmt:
    cargo fmt

check:
    cargo fmt -- --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo clippy --locked --bins --tests --target aarch64-apple-darwin -- -D warnings
    cargo test --locked
    python3 scripts/licenses.py --check

# Record a virtual display and check that a known flash is found and a quiet screen is not blamed.
smoke:
    cargo build --locked --release --bins --examples
    xvfb-run -a -s "-screen 0 1280x800x24" python3 bench/smoke.py

# Record a page in a headless Chrome and check that flashes are found and named.
smoke-browser:
    cargo build --locked --release --bins
    python3 bench/browser.py --smoke

# Score flicker detection against flashes whose times are known.
accuracy *args:
    cargo build --locked --release --bins --examples
    xvfb-run -a -s "-screen 0 1280x800x24" python3 bench/accuracy.py "$@"

# Write the notices of every linked crate. Run it after a change of Cargo.lock or the toolchain.
licenses:
    python3 scripts/licenses.py

# Cross-compile a macOS binary for testing on a Mac. See the script for its setup.
build-macos *args:
    scripts/build-macos.sh "$@"

# Build the release archives and their checksums into dist/.
package:
    scripts/package.sh

docs-dev:
    cd docs && bun run dev

docs-check:
    cd docs && bun run test:vercel && bun run check && bun run build
