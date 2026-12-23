// Runs the screen at the top of the page and records it.
import { BUTTON, draw, HEIGHT, inEditor, type Notes, SENTENCE, SHARP, WIDTH, within } from "./scene";
import { type Activity, type Area, type Flicker, type Frame, Recorder } from "./recorder";

const find = <T extends Element>(name: string) => document.querySelector<T>(`[data-${name}]`)!;
const canvas = find<HTMLCanvasElement>("screen");
const film = find<HTMLOListElement>("film");
const log = find<HTMLOListElement>("log");
const said = find<HTMLElement>("said");
const menuButton = find<HTMLButtonElement>("menu");
const typeButton = find<HTMLButtonElement>("type");
const kept = find<HTMLElement>("kept");
const grabbed = find<HTMLElement>("grabbed");

const recorder = new Recorder();
const notes: Notes = { menu: false, typed: 0 };
const place = (a: Area) => `${a.w}x${a.h} at ${a.x},${a.y}`;
const CELL = 2;

/** Seconds of recording. It stands still while nobody can see the screen. */
let clock = 0;
let busy = false;
let latest: HTMLLIElement | undefined;

function write(at: number, words: string, kind = "") {
  const line = document.createElement("li");
  const time = document.createElement("time");
  time.textContent = at.toFixed(3);
  const text = document.createElement("span");
  if (kind) text.className = kind;
  text.textContent = words;
  line.append(time, text);
  line.dataset.at = String(at);
  // In the order of time: a stretch of changes is known only once it has ended.
  const later = [...log.children].find((other) => Number((other as HTMLElement).dataset.at) > at);
  log.insertBefore(line, later ?? null);
  while (log.children.length > 9) log.firstElementChild!.remove();
}

function expose(frame: Frame) {
  const cell = document.createElement("li");
  const picture = document.createElement("canvas");
  picture.width = (WIDTH * SHARP) / CELL;
  picture.height = (HEIGHT * SHARP) / CELL;
  picture.getContext("2d")!.drawImage(canvas, 0, 0, picture.width, picture.height);
  const time = document.createElement("time");
  time.textContent = frame.at.toFixed(3);
  cell.append(picture, time);
  film.append(cell);
  while (film.children.length > 60) film.firstElementChild!.remove();
  const strip = film.parentElement!;
  strip.scrollLeft = strip.scrollWidth;
  return cell;
}

function look(at: number, live: boolean) {
  draw(canvas, notes);
  const { frame, flicker } = recorder.see(canvas, at);
  if (!frame) return;
  const cell = expose(frame);
  if (flicker) caught(flicker, latest, live);
  latest = cell;
}

function caught(flicker: Flicker, cell: HTMLLIElement | undefined, live: boolean) {
  cell?.classList.add("is-flicker");
  const words = `FLICKER for ${Math.round(flicker.seconds * 1000)} ms, ${place(flicker.area)}`;
  write(flicker.at, words, "is-found");
  if (live) said.textContent = `kine found it: the menu was gone for ${Math.round(flicker.seconds * 1000)} ms.`;
}

function finish(done: Activity | undefined) {
  if (!done) return;
  const frames = `${done.frames} ${done.frames === 1 ? "frame" : "frames"}`;
  write(done.start, `changed for ${(done.end - done.start).toFixed(2)}s, ${frames}, ${place(done.area)}`);
  write(done.end, "settled", "soft");
}

function count() {
  kept.textContent = recorder.frames.toLocaleString("en");
  grabbed.textContent = Math.floor(clock * 60).toLocaleString("en");
}

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const nextFrame = () => new Promise((done) => requestAnimationFrame(done));

function label() {
  menuButton.textContent = notes.menu ? "Close the menu" : "Open the menu";
  menuButton.setAttribute("aria-pressed", String(notes.menu));
}

async function toggle() {
  if (busy) return;
  busy = true;
  notes.menu = !notes.menu;
  look(clock, true);
  label();
  if (notes.menu) {
    said.textContent = "Did you see it blink?";
    await wait(260);
    await nextFrame();
    notes.menu = false;
    look(clock, true);
    await nextFrame();
    await nextFrame();
    notes.menu = true;
    look(clock, true);
  } else {
    said.textContent = "Closed, without a flicker.";
  }
  busy = false;
}

function type() {
  notes.typed = notes.typed < SENTENCE.length ? notes.typed + 1 : 0;
  look(clock, true);
}

/** What happened before anybody came, so that the film has something on it. */
function rehearse() {
  const at = (time: number, change: Partial<Notes>) => {
    finish(recorder.settled(time));
    Object.assign(notes, change);
    look(time, false);
  };
  at(0, {});
  at(1.208, { menu: true });
  at(1.471, { menu: false });
  at(1.504, { menu: true });
  at(2.746, { menu: false });
  for (let i = 1; i <= 2; i++) at(3.6 + i * 0.137, { typed: i });
  clock = 4.9;
  finish(recorder.settled(clock));
  // On a narrow screen, begin where there is something to see.
  const found = film.querySelector<HTMLElement>(".is-flicker")!, strip = film.parentElement!;
  strip.scrollLeft = found.offsetLeft - (strip.clientWidth - found.offsetWidth) / 2;
}

async function start() {
  await Promise.all(["400 18px", "500 16px", "600 20px"].map((f) => document.fonts.load(`${f} "Jost Variable"`))).catch(() => {});
  rehearse();
  count();
  label();
  for (const button of [menuButton, typeButton]) button.disabled = false;
  menuButton.addEventListener("click", toggle);
  typeButton.addEventListener("click", type);
  canvas.addEventListener("click", (event) => {
    const box = canvas.getBoundingClientRect();
    const x = ((event.clientX - box.left) / box.width) * WIDTH, y = ((event.clientY - box.top) / box.height) * HEIGHT;
    if (notes.menu || within(x, y, BUTTON)) toggle();
    else if (inEditor(x, y)) type();
  });

  let seen = false, last = performance.now(), shown = 0;
  new IntersectionObserver(([entry]) => { seen = entry!.isIntersecting; }).observe(find("recording"));
  const tick = (now: number) => {
    if (seen) clock += Math.min(now - last, 100) / 1000;
    last = now;
    finish(recorder.settled(clock));
    // Numbers that change 60 times a second can't be read.
    if (now - shown > 120) { shown = now; count(); }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

start();
