// The little app on the screen: notes with an options menu. Its bug is real. The menu is taken
// away and put back a moment after it opened, as when a view renders twice.

export const WIDTH = 640;
export const HEIGHT = 400;
export const TILE = 16;
/** Canvas pixels in one pixel of the scene. */
export const SHARP = 2;

export interface Notes {
  menu: boolean;
  typed: number;
}

export const BUTTON = { x: 528, y: 48, w: 80, h: 32 };
const MENU = { x: 416, y: 88, w: 192, h: 168 };
const EDITOR = { x: 176, y: 88, w: 432, h: 280 };
export const SENTENCE = "Looks good in every screenshot.";

const lists = ["Groceries", "Trip to Hampi", "Release plan", "Recipes", "Books"];
const items = ["Rename", "Duplicate", "Share", "Move to a folder", "Delete"];
const plan = ["1. Try the new menu on a slow laptop", "2. Write the announcement", "3. Ship on Thursday"];

const font = (size: number, weight = 400) => `${weight} ${size}px "Jost Variable", Futura, sans-serif`;

export function draw(canvas: HTMLCanvasElement, notes: Notes) {
  const c = canvas.getContext("2d", { willReadFrequently: true })!;
  c.setTransform(SHARP, 0, 0, SHARP, 0, 0);
  c.textBaseline = "middle";
  const text = (words: string, x: number, y: number, color: string, style: string) => {
    c.font = style;
    c.fillStyle = color;
    c.fillText(words, x, y);
  };
  const box = (x: number, y: number, w: number, h: number, color: string, radius = 0) => {
    c.fillStyle = color;
    c.beginPath();
    c.roundRect(x, y, w, h, radius);
    c.fill();
  };

  box(0, 0, WIDTH, HEIGHT, "#ffffff");
  box(0, 0, 160, HEIGHT, "#f7f7f5");
  text("Notes", 32, 49, "#111111", font(20, 500));
  lists.forEach((name, i) => {
    const y = 88 + i * 40;
    if (name === "Release plan") box(20, y - 3, 132, 32, "#e6e6e1", 6);
    text(name, 32, y + 14, name === "Release plan" ? "#111111" : "#85857f", font(16));
  });

  text("Release plan", 184, 65, "#111111", font(26, 500));
  c.strokeStyle = "#111111";
  c.lineWidth = 1.25;
  c.beginPath();
  c.roundRect(BUTTON.x, BUTTON.y, BUTTON.w, BUTTON.h, 16);
  if (notes.menu) {
    c.fillStyle = "#111111";
    c.fill();
  } else c.stroke();
  text("Options", BUTTON.x + 14, BUTTON.y + 17, notes.menu ? "#ffffff" : "#111111", font(16));

  plan.forEach((line, i) => text(line, 184, 120 + i * 32, "#55554f", font(18)));
  const words = SENTENCE.slice(0, notes.typed);
  text(words, 184, 232, "#111111", font(18));
  box(185 + c.measureText(words).width, 221, 1.5, 21, "#111111");

  if (!notes.menu) return;
  box(MENU.x, MENU.y, MENU.w, MENU.h, "#111111", 12);
  items.forEach((item, i) => text(item, MENU.x + 18, MENU.y + 21 + i * 32, "#ffffff", font(16)));
}

export const within = (x: number, y: number, box: { x: number; y: number; w: number; h: number }) =>
  x >= box.x && y >= box.y && x < box.x + box.w && y < box.y + box.h;
export const inEditor = (x: number, y: number) => within(x, y, EDITOR);
