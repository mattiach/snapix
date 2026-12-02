// Where things are. The film is a 1920×1080 screen at 150 % scaling: the editor is laid out in
// egui points (as app/src/editor/ui.rs) and drawn 1.5× larger; the cursor moves in screen pixels.
import type { IconName } from "./ui/icons";

export interface Rect {
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

export const SCALE = 1.5;

/** The wallpaper: preview/photos/1.jpg filling the screen ("Fill"), shown from 1350 px down. */
export const WALL = { w: 1920, h: 2880, top: -1350 } as const;
/** The taskbar (48 pt). */
export const TASKBAR = 72;

/** The region the capture takes, screen pixels. */
export const REGION: Rect = { x: 652, y: 495, w: 1210, h: 495 };

/** The editor window, screen pixels; inside it everything is in points. */
export const WINDOW: Rect = { x: 135, y: 24, w: 1650, h: 960 };
export const CHROME = 52; // title bar 32 + menu bar 20
export const CLIENT = { w: WINDOW.w / SCALE, h: WINDOW.h / SCALE - CHROME } as const;

/** The capture at 100 % in the Edit view, client points, centred under the toolbar. */
export const IMAGE: Rect = {
  x: (CLIENT.w - REGION.w / SCALE) / 2,
  y: 56 + (CLIENT.h - 56 - REGION.h / SCALE) / 2,
  w: REGION.w / SCALE,
  h: REGION.h / SCALE,
};

/** Beautify: the panel on the left, the styled canvas (16:9) beside it. */
export const PANEL: Rect = { x: 12, y: 56, w: 300, h: CLIENT.h - 72 };
export const CANVAS: Rect = (() => {
  const x = PANEL.x + PANEL.w + 24;
  const w = CLIENT.w - 24 - x;
  const h = (w * 9) / 16;
  return { x, y: 56 + (CLIENT.h - 56 - 16 - h) / 2, w, h };
})();
/** The capture inside the styled canvas, under the window frame's bar. */
export const BAR = 18;
export const STYLED: Rect = (() => {
  const w = CANVAS.w * 0.76;
  const h = (w * IMAGE.h) / IMAGE.w;
  return { x: CANVAS.x + (CANVAS.w - w) / 2, y: CANVAS.y + (CANVAS.h - h - BAR) / 2 + BAR, w, h };
})();

/** The toolbar, item by item (widths in points, 2 pt apart, as the egui row lays them out). */
type Item = { readonly id: string; readonly w: number; readonly icon?: IconName; readonly label?: string };
const items: Item[] = [
  { id: "grip", w: 14 },
  { id: "edit", w: 40, label: "Edit" },
  { id: "beautify", w: 70, label: "Beautify" },
  { id: "sep1", w: 9 },
  ...(["select", "crop", "rect", "ellipse", "line", "arrow", "pen", "text", "counter", "loupe", "spotlight", "redact", "adjust", "image"] as const).map(
    (icon) => ({ id: icon, w: 28, icon })
  ),
  { id: "sep2", w: 9 },
  { id: "undo", w: 28, icon: "undo" },
  { id: "redo", w: 28, icon: "redo" },
  { id: "sep3", w: 9 },
  { id: "copy", w: 32, icon: "copy" },
  { id: "export", w: 66, label: "Export…" },
];
const GAP = 2;
const PAD = 8;
const width = items.reduce((a, i) => a + i.w, 0) + GAP * (items.length - 1) + 2 * PAD;
export const TOOLBAR = { x: (CLIENT.w - width) / 2, y: 6, w: width, h: 38 } as const;
export const toolbar = items.map((it, k) => ({
  ...it,
  x: PAD + items.slice(0, k).reduce((a, i) => a + i.w + GAP, 0),
}));

/** Client points → screen pixels. */
export const toScreen = (x: number, y: number) => ({ x: WINDOW.x + x * SCALE, y: WINDOW.y + (CHROME + y) * SCALE });
/** A toolbar item's centre, screen pixels. */
export const toolAt = (id: string) => {
  const it = toolbar.find((i) => i.id === id);
  if (!it) throw new Error(id);
  return toScreen(TOOLBAR.x + it.x + it.w / 2, TOOLBAR.y + TOOLBAR.h / 2);
};
/** A point of the capture (its own points, Edit view), screen pixels. */
export const onImage = (x: number, y: number) => toScreen(IMAGE.x + x, IMAGE.y + y);
