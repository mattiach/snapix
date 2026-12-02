// The screen: the desktop, Snapix's capture overlay, its editor and the pointer.
import type { ReactNode } from "react";
import { AbsoluteFill, Img, interpolate, useCurrentFrame } from "remotion";
import icon from "../../../assets/icon/snapix.png";
import wall from "../../photos/1.jpg";
import { BAR, CANVAS, CHROME, CLIENT, IMAGE, PANEL, type Rect, REGION, SCALE, STYLED, TASKBAR, TOOLBAR, toolbar, WALL, WINDOW } from "./geometry";
import { ART, at, pointer, pressed, type Tool } from "./script";
import { clamp, ease, pop, ui } from "./theme";
import { Button, Combo, Glass, Grid, Rule, Slider, Swatch } from "./ui/egui";
import { Grip, Icon } from "./ui/icons";

const mix = (a: Rect, b: Rect, t: number): Rect => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, w: a.w + (b.w - a.w) * t, h: a.h + (b.h - a.h) * t });

// ---------------------------------------------------------------- desktop

export const Desktop = () => (
  <AbsoluteFill>
    <div style={{ background: `url(${wall}) 0 ${WALL.top}px / ${WALL.w}px ${WALL.h}px`, inset: 0, position: "absolute" }} />
    <div
      style={{
        alignItems: "center",
        background: "rgb(28 28 28 / 0.94)",
        borderTop: "1px solid rgb(255 255 255 / 0.08)",
        bottom: 0,
        color: "#fff",
        display: "flex",
        font: '18px/1.35 "Segoe UI", sans-serif',
        height: TASKBAR,
        justifyContent: "flex-end",
        left: 0,
        paddingRight: 24,
        position: "absolute",
        right: 0,
        textAlign: "right",
      }}
    >
      <Img src={icon} style={{ height: 36, left: 942, position: "absolute", top: 18, width: 36 }} />
      18:56
      <br />
      07/04/2025
    </div>
  </AbsoluteFill>
);

/** The part of the wallpaper the capture took, drawn at `w` × `h`. */
const Capture = ({ w, h, radius = 0 }: { readonly w: number; readonly h: number; readonly radius?: number }) => {
  const k = w / REGION.w;
  return (
    <div
      style={{
        background: `url(${wall}) ${-REGION.x * k}px ${-(REGION.y - WALL.top) * k}px / ${WALL.w * k}px ${WALL.h * k}px`,
        borderRadius: radius,
        height: h,
        width: w,
      }}
    />
  );
};

// ---------------------------------------------------------------- capture overlay (app/src/overlay.rs)

export const Overlay = () => {
  const f = useCurrentFrame();
  const s = at(f);
  if (!s.overlay) return null;
  const sel = s.selection;
  const DIM = "rgb(0 0 0 / 0.43)";
  return (
    <AbsoluteFill style={{ fontFamily: ui.font }}>
      {sel && sel.w > 1 ? (
        <>
          <div
            style={{
              border: `solid ${DIM}`,
              borderWidth: `${sel.y}px ${1920 - sel.x - sel.w}px ${1080 - sel.y - sel.h}px ${sel.x}px`,
              inset: 0,
              position: "absolute",
            }}
          />
          <div style={{ height: sel.h, left: sel.x, outline: `2px solid ${ui.accent}`, outlineOffset: -2, position: "absolute", top: sel.y, width: sel.w }} />
          <div
            style={{
              background: "rgb(0 0 0 / 0.75)",
              borderRadius: 9,
              color: "#fff",
              fontSize: 19.5,
              left: sel.x,
              padding: "4px 10px",
              position: "absolute",
              top: sel.y - 46,
            }}
          >
            {Math.round(sel.w)} × {Math.round(sel.h)}
          </div>
        </>
      ) : (
        <div style={{ background: DIM, inset: 0, position: "absolute" }} />
      )}
      <div style={{ left: "50%", position: "absolute", scale: SCALE, top: 24, transformOrigin: "50% 0", translate: "-50% 0" }}>
        <Glass style={{ alignItems: "center", borderRadius: 13, display: "flex", gap: 6, padding: "6px 8px", position: "relative" }}>
          <Button on>Region</Button>
          <Button style={{ background: "none" }}>Window</Button>
          <Button style={{ background: "none" }}>Screen</Button>
          <i style={{ alignSelf: "stretch", background: ui.rule, margin: "2px 2px", width: 1 }} />
          <Button>All screens</Button>
          <Button>Cancel</Button>
        </Glass>
      </div>
    </AbsoluteFill>
  );
};

// ---------------------------------------------------------------- editor (app/src/editor)

const Toolbar = ({ tool, beautify, copied }: { readonly tool: Tool; readonly beautify: boolean; readonly copied: boolean }) => (
  <Glass style={{ borderRadius: 13, color: ui.ink, height: TOOLBAR.h, left: TOOLBAR.x, top: TOOLBAR.y, width: TOOLBAR.w }}>
    {toolbar.map((it) => {
      const base = { height: 26, left: it.x - 1, position: "absolute", top: 5, width: it.w } as const;
      if (it.id === "grip") return <div key={it.id} style={{ ...base, padding: "7px 3px" }}><Grip h={12} w={8} /></div>;
      if (it.id.startsWith("sep")) return <i key={it.id} style={{ ...base, background: ui.rule, height: 22, left: it.x + 4 - 1, top: 7, width: 1 }} />;
      const on = it.id === "edit" ? !beautify : it.id === "beautify" ? beautify : it.id === "copy" ? copied : !beautify && it.id === tool;
      if (it.label)
        return (
          <span
            key={it.id}
            style={{
              ...base,
              alignItems: "center",
              background: on || it.id === "export" ? ui.accent : "none",
              borderRadius: 8,
              color: on || it.id === "export" ? "#fff" : ui.ink,
              display: "flex",
              height: 24,
              justifyContent: "center",
              top: 6,
            }}
          >
            {it.label}
          </span>
        );
      return (
        <span
          key={it.id}
          style={{
            ...base,
            alignItems: "center",
            background: on ? ui.accent : "none",
            borderRadius: 7,
            color: on ? "#fff" : ui.ink,
            display: "flex",
            justifyContent: "center",
            opacity: it.id === "redo" ? 0.35 : 1,
          }}
        >
          {it.icon && <Icon name={it.icon} />}
        </span>
      );
    })}
  </Glass>
);

const inspector: Record<Tool, { title: string; rows: readonly (readonly [string, ReactNode])[] }> = {
  select: { title: "Inspector", rows: [] },
  arrow: {
    title: "Arrow",
    rows: [
      ["Outline", <Swatch color={ui.red} key="c" />],
      ["Width", <Slider key="w" label="4.0 px" v={0.08} />],
      ["Opacity", <Slider key="o" label="100 %" v={1} />],
    ],
  },
  text: {
    title: "Text",
    rows: [
      ["Colour", <Swatch color={ui.red} key="c" />],
      ["Background", <Swatch color="#fff" key="b" />],
      ["Font", <Combo key="f">Lato</Combo>],
      ["Size", <Slider key="s" label="32 px" v={0.35} />],
    ],
  },
  counter: {
    title: "Counter",
    rows: [
      ["Colour", <Swatch color={ui.red} key="c" />],
      ["Number colour", <Swatch color="#fff" key="n" />],
      ["Opacity", <Slider key="o" label="100 %" v={1} />],
    ],
  },
  spotlight: {
    title: "Spotlight",
    rows: [
      ["Dim with", <Swatch color="#000" key="c" />],
      ["Opacity", <Slider key="o" label="55 %" v={0.55} />],
    ],
  },
};

const Inspector = ({ tool, opacity }: { readonly tool: Tool; readonly opacity: number }) => {
  const { title, rows } = inspector[tool];
  return (
    <Glass style={{ opacity, padding: 6, right: 12, top: 56, width: 250 }}>
      <div style={{ alignItems: "center", display: "flex", gap: 10, height: 24, paddingLeft: 2 }}>
        <Grip h={14} w={8} />
        Inspector
      </div>
      <Rule />
      <div style={{ color: "#fff", fontSize: 15 }}>{title}</div>
      <Rule />
      {rows.length ? (
        <Grid rows={rows} />
      ) : (
        <div style={{ color: ui.weak, fontSize: 12, lineHeight: 1.3 }}>Pick a tool, or click an object to select it. Shift+click adds to the selection.</div>
      )}
    </Glass>
  );
};

const BeautifyPanel = ({ q, auto }: { readonly q: number; readonly auto: number }) => {
  const a = (x: string, y: string) => (auto > 0.5 ? y : x);
  return (
    <Glass style={{ height: PANEL.h, left: PANEL.x, opacity: q, padding: 6, top: PANEL.y, translate: `${-40 * (1 - q)}px 0`, width: PANEL.w }}>
      <div style={{ alignItems: "center", display: "flex", gap: 10, height: 24, paddingLeft: 2 }}>
        <Grip h={14} w={8} />
        Beautify
      </div>
      <Rule />
      <div style={{ alignItems: "center", display: "flex", gap: 6 }}>
        <span style={{ background: ui.w22, borderRadius: 4, display: "grid", fontSize: 12, height: 16, placeItems: "center", width: 16 }}>✔</span>
        Apply when copying and saving
      </div>
      <div style={{ margin: "8px 0" }}>
        <Button>Auto-style</Button>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 8, paddingLeft: 12 }}>
        <Grid
          rows={[
            ["Background", <Combo key="b">Gradient</Combo>],
            ["Colours", <span key="c" style={{ display: "flex", gap: 6 }}><Swatch color={a("#7c4dff", "#6b2a17")} /><Swatch color={a("#00b0ff", "#d8925e")} /></span>],
            ["Padding", <Slider key="p" label="64" v={0.16} width={90} />],
            ["Corners", <Slider key="r" label="12" v={0.15} width={90} />],
            ["Proportions", <Combo key="a">16:9</Combo>],
            ["Window frame", <Combo key="f">Dark</Combo>],
            ["Shadow", <Slider key="s" label="40" v={0.27} width={90} />],
          ]}
        />
      </div>
    </Glass>
  );
};

/** The annotations over the capture, in its own points. */
const Art = () => {
  const f = useCurrentFrame();
  const s = at(f);
  const { a, b } = ART.arrow;
  const tip = { x: a.x + (b.x - a.x) * s.arrow, y: a.y + (b.y - a.y) * s.arrow };
  const ang = Math.atan2(tip.y - a.y, tip.x - a.x);
  const len = Math.min(14, Math.hypot(tip.x - a.x, tip.y - a.y));
  const head = [0.5, -0.5].map((d) => `${tip.x - len * Math.cos(ang + d)},${tip.y - len * Math.sin(ang + d)}`);
  const sp = ART.spot;
  const sx = sp.a.x;
  const sy = sp.a.y;
  const sw = (sp.b.x - sp.a.x) * Math.max(0, s.spot);
  const sh = (sp.b.y - sp.a.y) * Math.max(0, s.spot);
  return (
    <svg height={IMAGE.h} style={{ inset: 0, overflow: "visible", position: "absolute" }} width={IMAGE.w}>
      {s.spot >= 0 && (
        <path d={`M0 0H${IMAGE.w}V${IMAGE.h}H0Z M${sx} ${sy}V${sy + sh}H${sx + sw}V${sy}Z`} fill="#000" fillOpacity={0.55} fillRule="evenodd" />
      )}
      {s.arrow >= 0 && (
        <g fill="none" stroke={ui.red} strokeLinecap="round" strokeLinejoin="round" strokeWidth={2.7}>
          <line x1={a.x} x2={tip.x} y1={a.y} y2={tip.y} />
          {len > 2 && <polyline points={`${head[0]} ${tip.x},${tip.y} ${head[1]}`} />}
        </g>
      )}
      {s.text !== null && (
        <foreignObject height={60} width={400} x={ART.text.x} y={ART.text.y}>
          <span style={{ background: "#fff", borderRadius: 3, color: ui.red, display: "inline-block", font: "700 21px/1.25 Lato", padding: "2px 6px" }}>
            {s.text}
            <span style={{ borderLeft: `1.5px solid ${s.caret ? ui.red : "transparent"}`, marginLeft: 1 }} />
          </span>
        </foreignObject>
      )}
      {ART.counters.map((c, i) => {
        const k = s.counters[i];
        if (k <= 0) return null;
        const r = 14.7 * pop(k);
        return (
          <g key={c.x}>
            <circle cx={c.x} cy={c.y} fill={ui.red} r={r} />
            <text fill="#fff" fontFamily="Lato" fontSize={r * 1.15} fontWeight={700} textAnchor="middle" x={c.x} y={c.y + r * 0.4}>
              {i + 1}
            </text>
          </g>
        );
      })}
    </svg>
  );
};

export const Editor = () => {
  const f = useCurrentFrame();
  const s = at(f);
  if (s.editor <= 0) return null;
  const e = s.editor;
  const b = s.beautify;
  // the capture travels from where it was taken to its place in the editor, then into Beautify's canvas
  const fromRegion: Rect = { x: (REGION.x - WINDOW.x) / SCALE, y: (REGION.y - WINDOW.y) / SCALE - CHROME, w: IMAGE.w, h: IMAGE.h };
  const r = mix(mix(fromRegion, IMAGE, e), STYLED, b);
  const k = r.w / IMAGE.w;
  const chrome = interpolate(e, [0.2, 1], [0, 1], clamp);
  return (
    <div style={{ height: WINDOW.h / SCALE, left: WINDOW.x, position: "absolute", scale: SCALE, top: WINDOW.y, transformOrigin: "0 0", width: WINDOW.w / SCALE }}>
      <div
        style={{
          background: ui.canvas,
          borderRadius: 8,
          boxShadow: "0 24px 80px rgb(0 0 0 / 0.6), 0 0 0 1px rgb(255 255 255 / 0.08)",
          inset: 0,
          opacity: chrome,
          overflow: "hidden",
          position: "absolute",
          scale: 0.98 + 0.02 * chrome,
        }}
      >
        <div style={{ alignItems: "center", background: "#202020", color: "#fff", display: "flex", font: '12px "Segoe UI", sans-serif', gap: 10, height: 32, paddingLeft: 12 }}>
          <Img src={icon} style={{ height: 16, width: 16 }} />
          Snapix
          <span style={{ display: "flex", font: '10px "Segoe Fluent Icons", "Segoe MDL2 Assets"', marginLeft: "auto" }}>
            {["", "", ""].map((g) => (
              <span key={g} style={{ display: "grid", height: 32, placeItems: "center", width: 46 }}>{g}</span>
            ))}
          </span>
        </div>
        <div style={{ background: "#fff", color: "#000", display: "flex", font: '12px/20px "Segoe UI", sans-serif', height: 20, paddingLeft: 2 }}>
          {["File", "Edit", "View", "Settings"].map((m) => (
            <span key={m} style={{ padding: "0 7px" }}>{m}</span>
          ))}
        </div>
      </div>
      <div style={{ color: ui.ink, font: `14px/1.2 ${ui.font}`, height: CLIENT.h, left: 0, position: "absolute", top: CHROME, width: CLIENT.w }}>
        {/* Beautify's canvas: the gradient, then Auto-style's colours taken from the capture */}
        <div style={{ height: CANVAS.h, left: CANVAS.x, opacity: b, position: "absolute", top: CANVAS.y, width: CANVAS.w }}>
          <div style={{ background: "linear-gradient(135deg, #7c4dff, #00b0ff)", inset: 0, position: "absolute" }} />
          <div style={{ background: "linear-gradient(135deg, #6b2a17, #d8925e)", inset: 0, opacity: s.auto, position: "absolute" }} />
        </div>
        <div
          style={{
            borderRadius: 6 * b,
            boxShadow: `0 ${10 * b}px ${28 * b}px rgb(0 0 0 / ${0.45 * b})`,
            height: r.h + BAR * b,
            left: r.x,
            overflow: "hidden",
            position: "absolute",
            top: r.y - BAR * b,
            width: r.w,
          }}
        >
          <div style={{ alignItems: "center", background: "rgb(40 40 46)", display: "flex", gap: 6, height: BAR * b, paddingLeft: 7 }}>
            {[0, 1, 2].map((i) => (
              <i key={i} style={{ background: "rgb(96 96 104)", borderRadius: "50%", height: 6 * b, width: 6 * b }} />
            ))}
          </div>
          <div style={{ position: "relative" }}>
            <Capture h={r.h} w={r.w} />
            <div style={{ left: 0, position: "absolute", scale: k, top: 0, transformOrigin: "0 0" }}>
              <Art />
            </div>
          </div>
        </div>
        <div style={{ opacity: chrome }}>
          <Toolbar beautify={s.panel > 0} copied={s.copied} tool={s.tool} />
          <Inspector opacity={1 - s.panel} tool={s.tool} />
          {s.panel > 0 && <BeautifyPanel auto={s.auto} q={s.panel} />}
        </div>
      </div>
    </div>
  );
};

// ---------------------------------------------------------------- the pointer

export const Pointer = () => {
  const f = useCurrentFrame();
  const s = at(f);
  const { x, y } = pointer(f);
  const down = pressed(f);
  if (s.end > 0.5) return null;
  if (s.overlay)
    return (
      <svg height={40} style={{ left: x - 20, position: "absolute", top: y - 20 }} width={40}>
        <g stroke="#000" strokeWidth={4}>
          <line x1={20} x2={20} y1={2} y2={38} />
          <line x1={2} x2={38} y1={20} y2={20} />
        </g>
        <g stroke="#fff" strokeWidth={2}>
          <line x1={20} x2={20} y1={2} y2={38} />
          <line x1={2} x2={38} y1={20} y2={20} />
        </g>
      </svg>
    );
  return (
    <svg height={42} style={{ left: x - 2, position: "absolute", scale: down ? 0.9 : 1, top: y - 2, transformOrigin: "2px 2px" }} viewBox="0 0 20 28" width={30}>
      <path d="M2 2 L2 22 L7 17.5 L10.5 25.5 L14 24 L10.5 16 L17 16 Z" fill="#fff" stroke="#000" strokeLinejoin="round" strokeWidth={1.4} />
    </svg>
  );
};

/** A soft ring where the button goes down: the eye finds each click. */
export const Clicks = () => {
  const f = useCurrentFrame();
  const { x, y } = pointer(f);
  let since = Infinity;
  for (let d = 0; d < 14; d++) if (pressed(f - d) && !pressed(f - d - 1)) since = Math.min(since, d);
  if (since === Infinity || at(f).overlay) return null;
  const t = interpolate(since, [0, 13], [0, 1], { ...clamp, easing: ease });
  return (
    <div
      style={{
        border: "3px solid rgb(255 255 255 / 0.9)",
        borderRadius: "50%",
        height: 70 * t + 10,
        left: x - (70 * t + 10) / 2,
        opacity: 1 - t,
        position: "absolute",
        top: y - (70 * t + 10) / 2,
        width: 70 * t + 10,
      }}
    />
  );
};
