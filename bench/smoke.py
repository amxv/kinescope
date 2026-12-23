"""The quickest proof that recording works: one clip with flashes, one without. Needs a display."""

import json
import pathlib
import subprocess
import tempfile

root = pathlib.Path(__file__).resolve().parent.parent
kine, pattern = root / "target/release/kine", root / "target/release/examples/pattern"


def run(*args, expect=0):
    done = subprocess.run([kine, *map(str, args)], capture_output=True, text=True)
    assert done.returncode == expect, f"kine {args} ended with {done.returncode}: {done.stdout}{done.stderr}"
    return done.stdout


with tempfile.TemporaryDirectory(prefix="kine-smoke-") as folder:
    folder = pathlib.Path(folder)
    recorder = subprocess.Popen([kine, "record", folder / "flash", "--events"], stdout=subprocess.PIPE, text=True)
    assert json.loads(recorder.stdout.readline())["event"] == "ready"
    subprocess.run([pattern, "flash", "5", "50"], check=True, capture_output=True)
    recorder.terminate()
    assert json.loads(recorder.stdout.read())["event"] == "complete"
    assert len(json.loads(run("show", folder / "flash", "--json"))["flickers"]) == 5
    run("assert", folder / "flash", "--no-flicker", expect=3)
    run("sheet", folder / "flash", folder / "sheet.png")
    run("frame", folder / "flash", "--at", "1", folder / "frame.png")
    assert (folder / "frame.png").read_bytes()[:4] == b"\x89PNG"

    run("record", folder / "quiet", "--until-still", "1")
    run("assert", folder / "quiet", "--no-flicker", "--settles-within", "0.1")
print("recording works")
