"""Scores kine's flicker detection against flashes whose times are known."""
import json, os, pathlib, shutil, subprocess, sys, tempfile
root = pathlib.Path(__file__).parent.parent
kine, pattern = root / "target/release/kine", root / "target/release/examples/pattern"
folder = pathlib.Path(tempfile.mkdtemp(prefix="kine-accuracy-"))
only = [a for a in sys.argv[1:] if not a.startswith("--")]
def clip(name, *args):
    out = folder / name
    rec = subprocess.Popen([kine, "record", out, "--events"], stdout=subprocess.PIPE, text=True)
    assert '"ready"' in rec.stdout.readline()
    drawn = subprocess.run([pattern, *map(str, args)], check=True, capture_output=True, text=True).stdout
    rec.terminate(); rec.wait()
    return json.load(open(out / "timeline.json")), [list(map(float, l.split())) for l in drawn.splitlines()]
for kind, ms in [*(("flash", ms) for ms in (100, 50, 33, 16.7, 8, 4)), *((kind, ms) for kind in ("busy", "stars") for ms in (100, 50, 33, 17))]:
    if only and kind not in only: continue
    t, truth = clip(f"{kind}{ms}", kind, 40, ms)
    hits, errors, used = 0, [], set()
    for at, length, x, y in truth:
        for i, f in enumerate(t["flickers"]):
            a = f["area"]
            if i not in used and abs(t["started_at"] + f["at"] - at) < .05 and a["x"] <= x < a["x"] + a["w"] and (y < 0 or a["y"] <= y < a["y"] + a["h"]):
                used.add(i); hits += 1; errors.append(abs(f["seconds"] * 1000 - length)); break
    print(f"{kind} {ms:>5} ms: found {hits}/{len(truth)}, false {len(t['flickers']) - len(used)}, length off by at most {max(errors, default=0):.1f} ms")
for args in (("caret", 6), ("move", 5, 6), ("move", 5, 25), ("move", 5, 60), ("move", 5, 90), ("move", 5, 120), ("slide", 4, 11), ("slide", 4, 30), ("slide", 4, 47), ("scroll", 4, 3), ("scroll", 4, 7), ("scroll", 4, 16), ("scroll", 4, 40), ("text", 4, 20), ("text", 4, 60), ("text", 4, 130), ("text", 4, 300), ("full", 4)):
    if only and args[0] not in only: continue
    t, _ = clip("-".join(map(str, args)), *args)
    print(f"{' '.join(map(str, args)):>12}: false flickers {len(t['flickers'])}, unclear for {sum(u['end'] - u['start'] for u in t.get('unclear', [])):.1f} of {t['seconds']:.1f} s, {t['frames']} frames, {t['merged_frames']} merged, cpu {t['cpu_seconds'] / t['seconds'] * 100:.1f}%")
    if "--list" in sys.argv: print(*t["flickers"][:6], sep="\n")
if "--keep" in sys.argv: print(folder)
else: shutil.rmtree(folder)
