"""Records the same screen with omni and with ffmpeg, one after the other.
CPU is processor time of the recorder plus what it adds to the X server, in percent of one core."""
import json, os, pathlib, shutil, subprocess, sys, tempfile, time
root = pathlib.Path(__file__).parent.parent
omni, pattern = root / "target/release/omni", root / "target/release/examples/pattern"
ffmpeg = os.environ["FFMPEG"]
seconds = float(os.environ.get("SECONDS_EACH", 15))
tick = os.sysconf("SC_CLK_TCK")
display = os.environ["DISPLAY"]
def xserver():
    n = display.split(":")[1].split(".")[0]
    for p in pathlib.Path("/proc").glob("[0-9]*/cmdline"):
        try: line = p.read_bytes().split(b"\0")
        except OSError: continue
        if line[0].endswith(b"Xvfb") and f":{n}".encode() in line: return p.parent.name
X = xserver()
def cpu(pid):
    f = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return (int(f[11]) + int(f[12])) / tick
def rss(pid):
    return max((int(l.split()[1]) for l in open(f"/proc/{pid}/status") if l.startswith("VmHWM")), default=0) / 1024
def ff(fps, preset): 
    return lambda out: [ffmpeg, "-nostdin", "-loglevel", "error", "-f", "x11grab", "-draw_mouse", "0", "-framerate", str(fps), "-i", display,
        "-t", str(seconds), "-c:v", "libx264", "-preset", preset, "-pix_fmt", "yuv420p", f"{out}.mp4"]
tools = {"nothing": None, "omni": lambda out: [omni, "record", out, "--seconds", str(seconds)], "ffmpeg 60fps ultrafast": ff(60, "ultrafast"),
    "ffmpeg 30fps ultrafast": ff(30, "ultrafast"), "ffmpeg 30fps veryfast": ff(30, "veryfast")}
scenes = {"idle": None, "caret": ["caret"], "small move": ["move"], "full motion": ["full"]}
if len(sys.argv) > 1: scenes = {k: v for k, v in scenes.items() if k in sys.argv[1:]}
folder = pathlib.Path(tempfile.mkdtemp(prefix="omni-compare-"))
print(f"{'scene':<12} {'recorder':<24} {'cpu %':>7} {'X +%':>6} {'MB':>5} {'KB':>7} {'frames':>7}")
for scene, args in scenes.items():
    base = 0
    for name, command in tools.items():
        draw = args and subprocess.Popen([pattern, *args, str(seconds + 8)])
        time.sleep(1.2)
        out = folder / f"{scene}-{name}".replace(" ", "-")
        x0, start = cpu(X), time.time()
        rec = command and subprocess.Popen(command(out), stdout=subprocess.DEVNULL)
        if rec:
            # Wait without reaping, so the finished process can still be measured.
            memory = 0
            while open(f"/proc/{rec.pid}/stat").read().rsplit(")", 1)[1].split()[0] != "Z":
                memory = max(memory, rss(rec.pid)); time.sleep(.2)
                if time.time() - start > seconds + 20: raise SystemExit(f"{name} did not stop")
        else: time.sleep(seconds)
        x = (cpu(X) - x0) / (time.time() - start) * 100
        if not rec: base = x
        else:
            used = cpu(rec.pid) / seconds * 100
            rec.wait()
            video = out / "video.mp4" if name == "omni" else pathlib.Path(f"{out}.mp4")
            info = subprocess.run([ffmpeg, "-nostdin", "-i", video, "-f", "null", "-"], capture_output=True, text=True).stderr
            frames = info.split("frame=")[-1].split()[0]
            print(f"{scene:<12} {name:<24} {used:7.1f} {x - base:6.1f} {memory:5.0f} {video.stat().st_size / 1000:7.0f} {frames:>7}", flush=True)
        if draw: draw.kill(); draw.wait()
print(folder) if "--keep" in sys.argv else shutil.rmtree(folder)
