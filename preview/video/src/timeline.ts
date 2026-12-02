import sheet from "./cues.json";

// The film runs on the soundtrack's beat (scripts/make-music.mjs reads the same cue sheet):
// 120 BPM at 30 fps is 15 frames a beat. Cues are in beats from the start.
export const FPS = 30;
export const BEAT = (FPS * 60) / sheet.bpm;

export type Cue = keyof typeof sheet.cues;
export const beat = (n: number) => Math.round(n * BEAT);
export const cue = (c: Cue) => beat(sheet.cues[c]);
export const section = (s: keyof typeof sheet.sections) => beat(4 * sheet.sections[s]);
export const TOTAL = section("end");
export const typing = sheet.typing;
