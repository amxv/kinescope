"""Scores omni's flicker detection against flashes whose times are known."""
import json, os, pathlib, shutil, subprocess, sys, tempfile
root = pathlib.Path(__file__).parent.parent
omni, pattern = root / "target/release/omni", root / "target/release/examples/pattern"
folder = pathlib.Path(tempfile.mkdtemp(prefix="omni-accuracy-"))
def clip(name, *args):
    out = folder / name
    rec = subprocess.Popen([omni, "record", out, "--events"], stdout=subprocess.PIPE, text=True)
    assert '"ready"' in rec.stdout.readline()
    drawn = subprocess.run([pattern, *map(str, args)], check=True, capture_output=True, text=True).stdout
    rec.terminate(); rec.wait()
    return json.load(open(out / "timeline.json")), [list(map(float, l.split())) for l in drawn.splitlines()]
for ms in (100, 50, 33, 16.7, 8, 4):
    t, truth = clip(f"flash{ms}", "flash", 40, ms)
    hits, errors, used = 0, [], set()
    for at, length, x, y in truth:
        for i, f in enumerate(t["flickers"]):
            a = f["area"]
            if i not in used and abs(t["started_at"] + f["at"] - at) < .05 and a["x"] <= x < a["x"] + a["w"] and a["y"] <= y < a["y"] + a["h"]:
                used.add(i); hits += 1; errors.append(abs(f["seconds"] * 1000 - length)); break
    print(f"flash {ms:>5} ms: found {hits}/{len(truth)}, false {len(t['flickers']) - len(used)}, length off by at most {max(errors, default=0):.1f} ms")
for args in (("caret", 6), ("move", 5, 6), ("move", 5, 25), ("move", 5, 60), ("move", 5, 90), ("move", 5, 120), ("full", 4)):
    t, _ = clip("-".join(map(str, args)), *args)
    print(f"{' '.join(map(str, args)):>12}: false flickers {len(t['flickers'])}, {t['frames']} frames, {t['merged_frames']} merged, cpu {t['cpu_seconds'] / t['seconds'] * 100:.1f}%")
if "--keep" in sys.argv: print(folder)
else: shutil.rmtree(folder)
