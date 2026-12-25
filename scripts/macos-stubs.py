"""Writes the part of a macOS SDK that linking kine needs, from macos-symbols.txt.

    python3 scripts/macos-stubs.py FOLDER ARCHITECTURE
"""
import json, pathlib, sys

sdk, arch = pathlib.Path(sys.argv[1]), sys.argv[2]
libraries, symbols = {}, None
for line in (pathlib.Path(__file__).parent / "macos-symbols.txt").read_text().splitlines():
    if line.startswith("_"):
        symbols += line.split()
    elif not line.startswith("#"):
        symbols = libraries[line] = []


def stub(path, library, symbols):
    path = sdk / path
    path.parent.mkdir(parents=True, exist_ok=True)
    names = ", ".join(f"'{s}'" for s in symbols)
    exports = f"exports:\n  - targets: [ {arch}-macos ]\n    symbols: [ {names} ]\n" if symbols else ""
    path.write_text(f"--- !tapi-tbd\ntbd-version: 4\ntargets: [ {arch}-macos ]\ninstall-name: '{library}'\n{exports}...\n")


for library, symbols in libraries.items():
    if library.startswith("/"):
        # libSystem.B.dylib is linked as -lSystem.
        stub(f"usr/lib/{pathlib.Path(library).name.split('.')[0]}.tbd", library, symbols)
    else:
        # Foundation alone is at its third version.
        version = "C" if library == "Foundation" else "A"
        stub(f"System/Library/Frameworks/{library}.framework/{library}.tbd",
             f"/System/Library/Frameworks/{library}.framework/Versions/{version}/{library}", symbols)
# These are parts of libSystem.
for part in ("libc", "libm"):
    stub(f"usr/lib/{part}.tbd", "/usr/lib/libSystem.B.dylib", libraries["/usr/lib/libSystem.B.dylib"])
# macOS treats a program by the SDK it names, so this only changes together with a test on a Mac.
(sdk / "SDKSettings.json").write_text(json.dumps({"CanonicalName": "macosx26.0", "Version": "26.0", "MaximumDeploymentTarget": "26.0.99"}))
