// What happens when: the state of the demo at a frame, from the cue sheet (src/cues.json).
import { interpolate } from "remotion";
import { onImage, REGION, toolAt, toScreen, PANEL } from "./geometry";
import { clamp, ease, move } from "./theme";
import { beat, cue, section, typing } from "./timeline";

/** The annotations, in the capture's own points. */
export const ART = {
  text: { x: 22, y: 20 },
  arrow: { a: { x: 252, y: 54 }, b: { x: 360, y: 114 } },
  counters: [
    { x: 560, y: 80 },
    { x: 196, y: 252 },
    { x: 716, y: 292 },
  ],
  spot: { a: { x: 336, y: 30 }, b: { x: 800, y: 214 } },
} as const;

const p = (f: number, from: number, to: number, easing = ease) => interpolate(f, [from, to], [0, 1], { ...clamp, easing });

export type Tool = "select" | "arrow" | "text" | "counter" | "spotlight";

export const at = (f: number) => {
  const overlay = f >= cue("prtsc") + 4 && f < cue("release");
  const drag = p(f, cue("dragStart"), cue("dragEnd"), move);
  const editor = p(f, cue("release") + 6, cue("release") + 30);
  const tool: Tool =
    f >= cue("toolSpot") ? "spotlight" : f >= cue("toolCounter") ? "counter" : f >= cue("toolText") ? "text" : f >= cue("toolArrow") ? "arrow" : "select";
  const chars = Math.floor(typing.text.length * p(f, cue("typeStart"), cue("typeEnd"), (t) => t));
  return {
    overlay,
    /** The selection while it is dragged, screen pixels. */
    selection: f >= cue("dragStart") ? { x: REGION.x, y: REGION.y, w: REGION.w * drag, h: REGION.h * drag } : null,
    flash: interpolate(f, [cue("release"), cue("release") + 2, cue("release") + 12], [0, 0.85, 0], clamp),
    editor,
    tool: f >= cue("beautify") ? "select" : tool,
    arrow: f >= cue("arrowStart") ? p(f, cue("arrowStart"), cue("arrowEnd"), move) : -1,
    text: f >= cue("textClick") ? typing.text.slice(0, chars) : null,
    caret: f >= cue("textClick") && f < cue("toolCounter") && Math.floor(f / 8) % 2 === 0,
    counters: ART.counters.map((_, i) => p(f, cue(`counter${i + 1}` as "counter1"), cue(`counter${i + 1}` as "counter1") + 10, (t) => t)),
    spot: f >= cue("spotStart") ? p(f, cue("spotStart"), cue("spotEnd"), move) : -1,
    beautify: p(f, cue("beautify") + 2, cue("beautify") + beat(4), move),
    panel: p(f, cue("beautify"), cue("beautify") + 16),
    auto: p(f, cue("auto") + 2, cue("auto") + beat(2), move),
    copied: f >= cue("copy") && f < cue("copy") + 8,
    end: p(f, cue("endCard"), cue("endCard") + beat(2), move),
    outro: interpolate(f, [section("end") - 24, section("end")], [0, 1], clamp),
  };
};

// ---------------------------------------------------------------- the pointer

type Way = readonly [frame: number, x: number, y: number];
const lerp = (a: { x: number; y: number }, b: { x: number; y: number }, t: number) => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
const autoStyle = toScreen(PANEL.x + 46, PANEL.y + 84);
const ways: Way[] = (
  [
    [0, { x: 1540, y: 760 }],
    [beat(3.5), { x: 1180, y: 640 }],
    [cue("prtsc") + 6, { x: 1180, y: 640 }],
    [cue("dragStart"), { x: REGION.x, y: REGION.y }],
    [cue("dragEnd"), { x: REGION.x + REGION.w, y: REGION.y + REGION.h }],
    [cue("release") + 8, { x: REGION.x + REGION.w, y: REGION.y + REGION.h }],
    [cue("toolArrow") - 2, toolAt("arrow")],
    [cue("toolArrow") + 6, toolAt("arrow")],
    [cue("arrowStart"), onImage(ART.arrow.a.x, ART.arrow.a.y)],
    [cue("arrowEnd"), onImage(ART.arrow.b.x, ART.arrow.b.y)],
    [cue("toolText") - 2, toolAt("text")],
    [cue("toolText") + 6, toolAt("text")],
    [cue("textClick"), onImage(ART.text.x + 6, ART.text.y + 18)],
    [cue("typeEnd"), lerp(onImage(ART.text.x + 6, ART.text.y + 18), onImage(300, 150), 0.2)],
    [cue("toolCounter") - 2, toolAt("counter")],
    [cue("toolCounter") + 6, toolAt("counter")],
    [cue("counter1"), onImage(ART.counters[0].x, ART.counters[0].y)],
    [cue("counter2"), onImage(ART.counters[1].x, ART.counters[1].y)],
    [cue("counter3"), onImage(ART.counters[2].x, ART.counters[2].y)],
    [cue("toolSpot") - 2, toolAt("spotlight")],
    [cue("toolSpot") + 6, toolAt("spotlight")],
    [cue("spotStart"), onImage(ART.spot.a.x, ART.spot.a.y)],
    [cue("spotEnd"), onImage(ART.spot.b.x, ART.spot.b.y)],
    [cue("beautify") - 2, toolAt("beautify")],
    [cue("beautify") + 10, toolAt("beautify")],
    [cue("auto") - 2, autoStyle],
    [cue("auto") + 10, autoStyle],
    [cue("copy") - 4, { x: 1460, y: 860 }],
    [section("end"), { x: 1500, y: 880 }],
  ] as const
).map(([f, q]) => [f, q.x, q.y] as const);

export const pointer = (f: number) => {
  const i = Math.max(0, ways.findIndex(([t]) => t > f) - 1);
  const [t0, x0, y0] = ways[i];
  const [t1, x1, y1] = ways[Math.min(i + 1, ways.length - 1)];
  const t = t1 > t0 ? interpolate(f, [t0, t1], [0, 1], { ...clamp, easing: move }) : 1;
  return { x: x0 + (x1 - x0) * t, y: y0 + (y1 - y0) * t };
};

/** Frames the mouse button is down: the clicks, and the drags from start to end. */
export const pressed = (f: number) => {
  const drags: [number, number][] = [
    [cue("dragStart"), cue("dragEnd") + 4],
    [cue("arrowStart"), cue("arrowEnd")],
    [cue("spotStart"), cue("spotEnd")],
  ];
  const clicks = (["toolArrow", "toolText", "textClick", "toolCounter", "counter1", "counter2", "counter3", "toolSpot", "beautify", "auto"] as const).map(cue);
  return drags.some(([a, b]) => f >= a && f <= b) || clicks.some((c) => f >= c && f < c + 4);
};
