// The few egui widgets the editor shows, drawn as app/src/style.rs sets them up (sizes in points).
import type { CSSProperties, ReactNode } from "react";
import { ui } from "../theme";

export const Glass = ({ style, children }: { readonly style?: CSSProperties; readonly children?: ReactNode }) => (
  <div
    style={{
      background: ui.glass,
      border: `1px solid ${ui.edge}`,
      borderRadius: 14,
      boxShadow: ui.shadow,
      position: "absolute",
      ...style,
    }}
  >
    {children}
  </div>
);

export const Rule = ({ style }: { readonly style?: CSSProperties }) => <div style={{ background: ui.rule, height: 1, margin: "6px 0", ...style }} />;

export const Button = ({ on, children, style }: { readonly on?: boolean; readonly children: ReactNode; readonly style?: CSSProperties }) => (
  <span
    style={{
      alignItems: "center",
      background: on ? ui.accent : ui.w22,
      borderRadius: 8,
      color: on ? "#fff" : ui.ink,
      display: "inline-flex",
      height: 24,
      padding: "0 9px",
      whiteSpace: "nowrap",
      ...style,
    }}
  >
    {children}
  </span>
);

/** egui's Slider: rail filled up to the handle, then the value in a drag box. */
export const Slider = ({ v, label, width = 100 }: { readonly v: number; readonly label: string; readonly width?: number }) => (
  <div style={{ alignItems: "center", display: "flex", gap: 8 }}>
    <div style={{ background: ui.w22, borderRadius: 4, height: 8, position: "relative", width }}>
      <div style={{ background: ui.accent, borderRadius: 4, inset: 0, position: "absolute", width: `${v * 100}%` }} />
      <div
        style={{
          background: "#2a2a30",
          border: `1px solid ${ui.ink}`,
          borderRadius: "50%",
          height: 15,
          left: `${v * 100}%`,
          position: "absolute",
          top: "50%",
          translate: "-50% -50%",
          width: 15,
        }}
      />
    </div>
    <span style={{ background: ui.w22, borderRadius: 8, minWidth: 48, padding: "2px 6px", textAlign: "right" }}>{label}</span>
  </div>
);

export const Swatch = ({ color }: { readonly color: string }) => <span style={{ background: color, borderRadius: 4, display: "inline-block", height: 18, width: 40 }} />;

export const Combo = ({ children }: { readonly children: ReactNode }) => (
  <span style={{ alignItems: "center", background: ui.w22, borderRadius: 8, display: "inline-flex", gap: 10, height: 24, padding: "0 8px" }}>
    {children}
    <span style={{ borderLeft: "5px solid transparent", borderRight: "5px solid transparent", borderTop: `6px solid ${ui.ink}` }} />
  </span>
);

/** A label beside its control, in the panels' two-column grids. */
export const Grid = ({ rows, gap = 10 }: { readonly rows: readonly (readonly [string, ReactNode])[]; readonly gap?: number }) => (
  <div style={{ alignItems: "center", display: "grid", gap: `6px ${gap}px`, gridTemplateColumns: "auto 1fr", whiteSpace: "nowrap" }}>
    {rows.map(([label, control]) => (
      <div key={label} style={{ display: "contents" }}>
        <span>{label}</span>
        <span>{control}</span>
      </div>
    ))}
  </div>
);
