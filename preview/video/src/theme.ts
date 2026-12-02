import { loadFont } from "@remotion/fonts";
import { Easing } from "remotion";
import latoBold from "../../../assets/fonts/Lato-Bold.ttf";
import lato from "../../../assets/fonts/Lato-Regular.ttf";
import ubuntu from "../../ui/fonts/Ubuntu-Light.ttf";

// Snapix's own look (app/src/style.rs): egui's dark visuals, one accent, glass panels.
export const ui = {
  accent: "#0a84ff",
  ink: "#ebebf5",
  weak: "#8c8c96",
  glass: "rgb(30 30 34 / 0.86)",
  edge: "rgb(235 235 245 / 0.13)",
  w22: "rgb(235 235 245 / 0.086)",
  rule: "rgb(235 235 245 / 0.16)",
  canvas: "#18181c",
  red: "#e53935",
  shadow: "0 10px 32px rgb(0 0 0 / 0.43)",
  font: '"Ubuntu", sans-serif',
} as const;

// The film's own type, for captions and the end card.
export const film = { text: "#f5f5f7", muted: "#a1a1a6", font: 'Lato, "Segoe UI", sans-serif' } as const;

loadFont({ family: "Lato", url: lato, weight: "400" });
loadFont({ family: "Lato", url: latoBold, weight: "700" });
loadFont({ family: "Ubuntu", url: ubuntu, weight: "400" });

export const ease = Easing.bezier(0.2, 0, 0, 1);
export const move = Easing.bezier(0.45, 0, 0.15, 1);
export const pop = Easing.bezier(0.34, 1.56, 0.64, 1);
export const clamp = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
