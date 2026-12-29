import { Audio } from "@remotion/media";
import { AbsoluteFill, Img, interpolate, useCurrentFrame } from "remotion";
import icon from "../../../assets/icon/snapix.png";
import logo from "../../../assets/icon/snapix_5x.png";
import app from "../../screenshots/5.png";
import music from "../music.wav";
import { onImage, REGION } from "./geometry";
import { at } from "./script";
import { Clicks, Desktop, Editor, Overlay, Pointer } from "./stage";
import { clamp, ease, film, move } from "./theme";
import { beat, cue, TOTAL } from "./timeline";

// ---------------------------------------------------------------- captions

const steps = [
  { from: beat(0.5), to: cue("release"), n: "01", title: "Capture", hint: "PrintScreen, then drag over the frozen screen." },
  { from: cue("toolArrow") - beat(2), to: cue("beautify") - beat(2), n: "02", title: "Annotate", hint: "Arrows, text, counters, spotlight. All still editable." },
  { from: cue("beautify"), to: cue("copy") - beat(1), n: "03", title: "Beautify", hint: "Auto-style picks a background from the capture." },
  { from: cue("copy") - beat(1), to: cue("endCard"), n: "04", title: "Share", hint: "Ctrl+C. Paste it in any chat, mail or document." },
];

const Caption = () => {
  const f = useCurrentFrame();
  const s = steps.find((x) => f >= x.from && f < x.to);
  if (!s) return null;
  const t = interpolate(f, [s.from, s.from + 14, s.to - 10, s.to], [0, 1, 1, 0], { ...clamp, easing: ease });
  return (
    <div
      style={{
        alignItems: "baseline",
        backdropFilter: "blur(24px)",
        background: "rgb(20 20 22 / 0.72)",
        border: "1px solid rgb(255 255 255 / 0.1)",
        borderRadius: 18,
        bottom: 96,
        color: film.text,
        display: "flex",
        font: `400 26px ${film.font}`,
        gap: 18,
        left: 48,
        opacity: t,
        padding: "18px 26px",
        position: "absolute",
        translate: `0 ${(1 - t) * 12}px`,
      }}
    >
      <span style={{ color: film.muted, fontVariantNumeric: "tabular-nums" }}>{s.n}</span>
      <span style={{ fontSize: 30, fontWeight: 700 }}>{s.title}</span>
      <span style={{ color: film.muted }}>{s.hint}</span>
    </div>
  );
};

// ---------------------------------------------------------------- keys and notifications

const Keys = () => {
  const f = useCurrentFrame();
  const shown = [
    { at: cue("prtsc"), keys: ["PrtSc"] },
    { at: cue("copy"), keys: ["Ctrl", "C"] },
  ].find((k) => f >= k.at - 6 && f < k.at + beat(3));
  if (!shown) return null;
  const t = interpolate(f, [shown.at - 6, shown.at, shown.at + beat(2.4), shown.at + beat(3)], [0, 1, 1, 0], clamp);
  return (
    <div style={{ bottom: 120, display: "flex", gap: 12, left: "50%", opacity: t, position: "absolute", translate: "-50% 0" }}>
      {shown.keys.map((k, i) => {
        const down = f >= shown.at + i * 2 && f < shown.at + i * 2 + 7;
        return (
          <span
            key={k}
            style={{
              background: "rgb(30 30 32 / 0.9)",
              border: "1.5px solid rgb(255 255 255 / 0.18)",
              borderBottomWidth: down ? 1.5 : 6,
              borderRadius: 14,
              color: film.text,
              font: `700 34px ${film.font}`,
              minWidth: 80,
              padding: "14px 22px",
              textAlign: "center",
              translate: `0 ${down ? 4.5 : 0}px`,
            }}
          >
            {k}
          </span>
        );
      })}
    </div>
  );
};

/** Windows' notification after the capture: "Screenshot copied to the clipboard". */
const Toast = () => {
  const f = useCurrentFrame();
  const from = cue("release") + 6;
  const t = interpolate(f, [from, from + 12, from + beat(6), from + beat(6) + 10], [0, 1, 1, 0], { ...clamp, easing: ease });
  if (t <= 0) return null;
  return (
    <div
      style={{
        background: "rgb(40 40 40 / 0.96)",
        border: "1px solid rgb(255 255 255 / 0.1)",
        borderRadius: 12,
        bottom: 96,
        boxShadow: "0 16px 48px rgb(0 0 0 / 0.5)",
        color: "#fff",
        font: '19px/1.4 "Segoe UI", sans-serif',
        opacity: t,
        padding: "16px 20px",
        position: "absolute",
        right: 24,
        translate: `${(1 - t) * 60}px 0`,
        width: 540,
      }}
    >
      <div style={{ alignItems: "center", color: "#ccc", display: "flex", fontSize: 16, gap: 10, marginBottom: 8 }}>
        <Img src={icon} style={{ height: 20, width: 20 }} />
        Snapix
      </div>
      Screenshot copied to the clipboard ({REGION.w} × {REGION.h}).
    </div>
  );
};

// ---------------------------------------------------------------- end card

const END_GROUND = [
  "radial-gradient(60% 85% at 62% 10%, rgb(124 77 255 / 0.9), transparent)",
  "radial-gradient(60% 90% at 96% 96%, rgb(0 160 255 / 0.95), transparent)",
  "#0b0a1a",
].join(", ");

const End = () => {
  const f = useCurrentFrame();
  const s = at(f);
  if (s.end <= 0) return null;
  const line = (d: number) => {
    const t = interpolate(f, [cue("endCard") + d, cue("endCard") + d + 18], [0, 1], { ...clamp, easing: ease });
    return { opacity: t, translate: `0 ${(1 - t) * 16}px` };
  };
  const enter = interpolate(f, [cue("endCard") + 8, cue("endCard") + 38], [0, 1], { ...clamp, easing: ease });
  return (
    <AbsoluteFill style={{ background: END_GROUND, color: film.text, fontFamily: film.font, opacity: s.end }}>
      <div style={{ left: 88, position: "absolute", top: "50%", translate: "0 -50%" }}>
        <div style={{ alignItems: "center", display: "flex", gap: 34, ...line(8) }}>
          <Img src={logo} style={{ height: 172, width: 172 }} />
          <span style={{ fontSize: 184, fontWeight: 700, letterSpacing: "-0.035em", lineHeight: 1 }}>Snapix</span>
        </div>
        <div style={{ fontSize: 78, fontWeight: 700, letterSpacing: "-0.02em", lineHeight: 1.12, marginTop: 56, ...line(18) }}>
          Free, open-source
          <br />
          screenshot tool
          <br />
          for Windows.
        </div>
        <div style={{ color: "#c9cdd8", fontSize: 37, marginTop: 40, ...line(26) }}>No account · No cloud · No telemetry</div>
        <div style={{ fontSize: 42, fontWeight: 700, marginTop: 36, ...line(40) }}>github.com/mattiach/snapix</div>
      </div>
      <div style={{ left: 862, opacity: enter, perspective: 2600, position: "absolute", top: "50%", translate: `${(1 - enter) * 60}px -50%`, width: 1106 }}>
        <Img
          src={app}
          style={{
            borderRadius: 16,
            boxShadow: "0 0 0 2px rgb(255 255 255 / 0.2), 0 60px 120px rgb(0 0 0 / 0.65)",
            display: "block",
            transform: "rotateY(17deg) rotateX(2deg)",
            transformOrigin: "0 50%",
            width: "100%",
          }}
        />
      </div>
    </AbsoluteFill>
  );
};

// ---------------------------------------------------------------- camera

/** The camera leans in on the capture while it is annotated, and back for Beautify. */
const camera = (f: number) => {
  const zin = interpolate(f, [cue("toolArrow") - beat(2), cue("arrowStart")], [0, 1], { ...clamp, easing: move });
  const zout = interpolate(f, [cue("beautify") - beat(2), cue("beautify")], [0, 1], { ...clamp, easing: move });
  const z = zin * (1 - zout);
  const blur = at(f).end;
  return { scale: 1 + 0.06 * z, origin: onImage(403, 165), blur };
};

const MUSIC_FADE = 30;

export const Film = () => {
  const f = useCurrentFrame();
  const c = camera(f);
  const s = at(f);
  return (
    <AbsoluteFill style={{ backgroundColor: "#000" }}>
      <Audio src={music} volume={(x) => interpolate(x, [TOTAL - MUSIC_FADE, TOTAL], [1, 0], clamp)} />
      <AbsoluteFill
        style={{
          filter: c.blur > 0 ? `blur(${18 * c.blur}px)` : undefined,
          scale: c.scale,
          transformOrigin: `${c.origin.x}px ${c.origin.y}px`,
        }}
      >
        <Desktop />
        <Overlay />
        <Editor />
        <Clicks />
        <Pointer />
      </AbsoluteFill>
      <AbsoluteFill style={{ background: "#fff", opacity: s.flash }} />
      <Caption />
      <Keys />
      <Toast />
      <End />
      <AbsoluteFill style={{ background: "#000", opacity: Math.max(s.outro, interpolate(f, [0, 10], [1, 0], clamp)) }} />
    </AbsoluteFill>
  );
};

