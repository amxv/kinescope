"""Scores recordings of a page in a headless Chrome. The page flashes at times that it reports itself.

    python3 bench/browser.py [SCENE ...] [--list]     # quiet, spinner, scroll, full, still
    python3 bench/browser.py --smoke                  # only that it works and that names are right
"""
import http.server, json, os, pathlib, queue, shutil, subprocess, sys, tempfile, threading, time, urllib.request

root = pathlib.Path(__file__).resolve().parent.parent
kine = os.environ.get("KINE", root / "target/release/kine")
chrome = os.environ.get("CHROME") or next(filter(None, map(shutil.which, ("google-chrome", "chromium", "chrome"))), None)
if not chrome:
    sys.exit("set CHROME to a Chromium browser")
folder = pathlib.Path(tempfile.mkdtemp(prefix="kine-browser-"))
truth, go = queue.Queue(), threading.Event()

PAGE = """<!doctype html><title>Notes</title><meta charset=utf-8>
<style>body{margin:0;font:14px sans-serif;height:4000px;background:#fff}#spin{position:fixed;left:900px;top:60px;width:40px;height:40px;background:#c33}
#full{position:fixed;inset:0}.menu{position:fixed;left:320px;top:120px;width:240px;height:180px;background:#dde;padding:0}.off{visibility:hidden}[role=menuitem]:hover{background:#99c}</style>
<div id=text></div><div id=full hidden></div><div id=spin hidden></div>
<button id=options style="position:fixed;left:320px;top:60px;width:120px;height:40px">Options</button>
<div class="menu card" role=menu aria-label=Options><div role=menuitem>Copy</div><div role=menuitem>Delete</div></div>
<script>
const [scene, ms, count] = location.search.slice(1).split(',');
text.innerHTML = Array.from({length: 180}, (_, i) => `<p>Row ${i}, some words that fill the page ${i * 7919}</p>`).join('');
spin.hidden = scene != 'spinner'; full.hidden = scene != 'full';
const paint = () => new Promise(done => requestAnimationFrame(done)), sleep = t => new Promise(done => setTimeout(done, t));
let moving = true;
(async () => { while (moving) { const t = await paint();
  if (scene == 'spinner') spin.style.transform = `rotate(${t / 3}deg)`;
  if (scene == 'scroll') scrollTo(0, t / 2 % 2000);
  if (scene == 'full') full.style.background = `linear-gradient(${t / 5}deg, #f06, #06f, #0f6)`; } })();
// A bug: the button itself is gone for two frames after a click.
if (scene == 'gone') options.onclick = async () => { options.style.visibility = 'hidden'; await paint(); await paint(); options.style.visibility = ''; };
(async () => {
  await fetch('/go'); const menu = document.querySelector('.menu'), seen = [];
  for (let i = 0; i < +count; i++) {
    await sleep(350 + Math.random() * 200); await paint();
    menu.classList.add('off'); const from = performance.now();
    while (performance.now() - from < ms - 9) await paint();
    menu.classList.remove('off'); seen.push([(performance.timeOrigin + from) / 1000, performance.now() - from]);
  }
  if (!+count) await sleep(3000);
  moving = false; await sleep(500); await fetch('/done', {method: 'POST', body: JSON.stringify(seen)});
})();
</script>"""


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/go":
            go.wait()
        if self.path == "/start":
            go.set()
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"" if self.path in ("/go", "/start") else PAGE.encode())

    def do_POST(self):
        truth.put(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
        self.send_response(200)
        self.end_headers()

    def log_message(self, *_):
        pass


site = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
site.daemon_threads = True
threading.Thread(target=site.serve_forever, daemon=True).start()
browser = subprocess.Popen(
    [chrome, "--headless=new", "--no-first-run", "--no-sandbox", "--window-size=1280,800", f"--user-data-dir={folder}/profile", "--remote-debugging-port=0", "about:blank"],
    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
)
told = folder / "profile/DevToolsActivePort"
while not told.exists() or not told.read_text().strip():
    time.sleep(0.1)
port = told.read_text().split()[0]


def record(scene, ms, count, *more):
    go.clear()
    tab = json.load(urllib.request.urlopen(urllib.request.Request(
        f"http://127.0.0.1:{port}/json/new?http://127.0.0.1:{site.server_port}/?{scene},{ms},{count}", method="PUT")))
    time.sleep(1)
    clip = folder / f"{scene}-{ms}"
    recorder = subprocess.Popen([kine, "record", clip, "--browser", port, "--page", f"?{scene},{ms}", "--events", *more], stdout=subprocess.PIPE, text=True)
    first = recorder.stdout.readline()
    assert '"ready"' in first, first
    go.set()
    seen = truth.get(timeout=90)
    recorder.terminate()
    assert recorder.wait() == 0
    urllib.request.urlopen(f"http://127.0.0.1:{port}/json/close/{tab['id']}")
    return clip, json.loads((clip / "timeline.json").read_text()), seen


try:
    if "--smoke" in sys.argv:
        clip, t, seen = record("quiet", 50, 4)
        assert len(t["flickers"]) == 4, t["flickers"]
        assert {f["on"] for f in t["flickers"]} == {'menu "Options" (div.menu.card)'}, t["flickers"]
        assert "menuitem \"Copy\"" in subprocess.run([kine, "page", clip], check=True, capture_output=True, text=True).stdout
        subprocess.run([kine, "frame", clip, "--at", "0.1", folder / "frame.png"], check=True)
        # `kine check` runs a command that makes the page start: it flashes, moves as a whole, or does nothing.
        start = [sys.executable, "-c", f"import urllib.request as r; r.urlopen('http://127.0.0.1:{site.server_port}/start')"]
        # A button that only looks pressed is no flicker, one that is gone for a moment is.
        press = [sys.executable, root / "bench/click.py", port, "PAGE", "380", "80", "60"]
        # What lights up as the pointer passes can be either.
        by = [sys.executable, root / "bench/click.py", port, "PAGE", "380", "128", "60", "pass"]
        for scene, count, command, status, presses, hovers in (
            ("quiet", 1, start, 3, 0, 0), ("full", 4, start, 4, 0, 0), ("still", 0, start, 4, 0, 0), ("still", 0, ["false"], 1, 0, 0),
            ("still", 0, press, 0, 1, 0), ("gone", 0, press, 3, 0, 0), ("still", 0, by, 4, 0, 1),
        ):
            go.clear()
            tab = json.load(urllib.request.urlopen(urllib.request.Request(
                f"http://127.0.0.1:{port}/json/new?http://127.0.0.1:{site.server_port}/?{scene},50,{count}", method="PUT")))
            time.sleep(1)
            clip = pathlib.Path(tempfile.mkdtemp(dir=folder)) / "clip"
            done = subprocess.run([kine, "check", "--browser", port, "--page", f"?{scene},50", clip, "--", *(tab["id"] if c == "PAGE" else c for c in command)],
                                  capture_output=True, text=True)
            assert done.returncode == status, (scene, command, done)
            t = json.loads((clip / "timeline.json").read_text())
            assert (len(t.get("presses", [])), len(t.get("hovers", []))) == (presses, hovers), (scene, command, done)
            urllib.request.urlopen(f"http://127.0.0.1:{port}/json/close/{tab['id']}")
        print("recording a page works")
        sys.exit()
    wanted = [a for a in sys.argv[1:] if not a.startswith("--")]
    for scene in ("quiet", "spinner", "scroll", "full"):
        if wanted and scene not in wanted:
            continue
        for ms in (100, 50, 33, 17):
            _, t, seen = record(scene, ms, 30)
            used, errors, silent = set(), [], 0
            for at, length in seen:
                for i, f in enumerate(t["flickers"]):
                    a = f["area"]
                    if i not in used and abs(t["started_at"] + f["at"] - at) < 0.15 and a["x"] <= 440 < a["x"] + a["w"] and a["y"] <= 200 < a["y"] + a["h"]:
                        used.add(i)
                        errors.append(abs(f["seconds"] * 1000 - length))
                        break
                else:
                    # A flash may be missed only where kine says that it could be.
                    moment = at - t["started_at"]
                    silent += not any(u["start"] <= moment <= u["end"] for u in t.get("unclear", []))
            named = sum('"Options"' in t["flickers"][i].get("on", "") for i in used)
            print(f"{scene:>8} {ms:>3} ms: found {len(used)}/{len(seen)}, named {named}, missed without a word {silent}, false {len(t['flickers']) - len(used)}, "
                  f"length off by at most {max(errors, default=0):.0f} ms, {t['frames'] / t['seconds']:.0f} frames/s, cpu {t['cpu_seconds'] / t['seconds'] * 100:.1f}%", flush=True)
            if "--list" in sys.argv:
                print(*[f for i, f in enumerate(t["flickers"]) if i not in used][:6], sep="\n")
    if not wanted or "still" in wanted:
        _, t, _ = record("still", 0, 0)
        print(f"   still: false {len(t['flickers'])}, unclear {len(t.get('unclear', []))}, {t['frames']} frames, cpu {t['cpu_seconds'] / t['seconds'] * 100:.1f}%")
finally:
    browser.terminate()
    browser.wait()
    shutil.rmtree(folder, ignore_errors=True)
