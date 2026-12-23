// What kine does, small enough for a web page: compare pictures in tiles, keep a frame only if a
// tile changed, and notice tiles that return to exactly what they were. The rules that tell a
// flicker from things that move are in src/analyze.rs and far longer.
import { HEIGHT, SHARP, TILE, WIDTH } from "./scene";

export interface Area { x: number; y: number; w: number; h: number }
export interface Frame { at: number }
export interface Flicker { at: number; seconds: number; area: Area }
export interface Activity { start: number; end: number; frames: number; area: Area }

const COLUMNS = WIDTH / TILE;
const ROWS = HEIGHT / TILE;
const SHORT = 0.15;
const QUIET = 0.3;

function around(tiles: number[]): Area {
  const xs = tiles.map((t) => t % COLUMNS), ys = tiles.map((t) => Math.floor(t / COLUMNS));
  const x = Math.min(...xs), y = Math.min(...ys);
  return { x: x * TILE, y: y * TILE, w: (Math.max(...xs) - x + 1) * TILE, h: (Math.max(...ys) - y + 1) * TILE };
}

function join(a: Area, b: Area): Area {
  const x = Math.min(a.x, b.x), y = Math.min(a.y, b.y);
  return { x, y, w: Math.max(a.x + a.w, b.x + b.w) - x, h: Math.max(a.y + a.h, b.y + b.h) - y };
}

export class Recorder {
  frames = 0;
  private now = new Uint32Array(COLUMNS * ROWS);
  private before = new Uint32Array(COLUMNS * ROWS);
  private since = new Float64Array(COLUMNS * ROWS);
  private open?: Activity;

  /** Returns the frame to keep, if anything changed, and the flicker that it ended. */
  see(canvas: HTMLCanvasElement, at: number): { frame?: Frame; flicker?: Flicker } {
    const pixels = new Uint32Array(
      canvas.getContext("2d", { willReadFrequently: true })!.getImageData(0, 0, canvas.width, canvas.height).data.buffer
    );
    const size = TILE * SHARP;
    const changed: number[] = [], returned: number[] = [];
    let seconds = 0;
    for (let tile = 0; tile < this.now.length; tile++) {
      const left = (tile % COLUMNS) * size, top = Math.floor(tile / COLUMNS) * size;
      let hash = 2166136261;
      for (let y = top; y < top + size; y++) {
        for (let i = y * canvas.width + left, end = i + size; i < end; i++) hash = Math.imul(hash ^ pixels[i]!, 16777619);
      }
      hash >>>= 0;
      if (hash === this.now[tile]) continue;
      changed.push(tile);
      const stayed = at - this.since[tile]!;
      if (hash === this.before[tile] && stayed <= SHORT) {
        returned.push(tile);
        seconds = Math.max(seconds, stayed);
      }
      this.before[tile] = this.now[tile]!;
      this.now[tile] = hash;
      this.since[tile] = at;
    }
    if (changed.length === 0) return {};
    const area = around(changed);
    this.frames++;
    if (this.open) this.open = { start: this.open.start, end: at, frames: this.open.frames + 1, area: join(this.open.area, area) };
    else this.open = { start: at, end: at, frames: 1, area };
    return {
      frame: { at },
      flicker: returned.length > 0 ? { at: at - seconds, seconds, area: around(returned) } : undefined
    };
  }

  /** The activity that just ended, once nothing has changed for a while. */
  settled(at: number): Activity | undefined {
    if (!this.open || at - this.open.end < QUIET) return;
    const done = this.open;
    this.open = undefined;
    return done;
  }
}
