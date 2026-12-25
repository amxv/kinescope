---
name: release
description: Use this skill when the user says to cut, ship, publish, or create a new release of kinescope or kine.
---

# Release kinescope

A release is a tag and a GitHub Release with two archives, their checksums and `install.sh`. `kine upgrade` and automatic updates take the release that GitHub calls the latest, so users get it within a day. There is no other way of publishing: not on crates.io, not on npm. `Cargo.toml` owns the version and `CHANGELOG.md` the release notes. Release only when the user asked for it, and never replace a published archive: steno pins its checksum.

1. **Read what changed** since the last tag. Before 1.0.0 raise the minor version for breaking changes and new abilities, and the patch version for the rest. The clip format, options, events and exit statuses are part of the interface.
2. **Prepare.** Set `version` in `Cargo.toml` and let `Cargo.lock` follow with `cargo check`. Add the version and date to the top of `CHANGELOG.md`, and say what changed for users. Run `just licenses` if a dependency or the toolchain changed. If flicker detection changed, run `accuracy` and update `measurements.md` in the docs. If a command or the format changed, update the docs too. `continuous-integration.md` and `install.md` name a version.
3. **Commit and push** to main, and wait for CI.
4. **Package** on Linux, in a cloud session or on a sandbox: `just check && just smoke && just package`. It builds the Mac program too. Copy `dist/` into the checkout on the Mac.
5. **Publish** with `scripts/release.sh` on the Mac. It checks that the archives are of this commit, starts the Mac program once, creates the release and installs from it into a temporary folder.
6. **Update steno.** Set the new version and the checksum of the Mac program in its `scripts/kine.sh`, then run its tests and record once.
