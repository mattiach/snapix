// Writes the soundtrack, music.wav, from code: every sound is synthesised
// here, so the track has no third-party rights attached. Minimal modern electronic in F minor,
// 120 BPM: a short deep kick, a clap in a small room, shuffled hats, a sub that breathes with the
// kick, soft electric-piano chords and a glassy pluck. It follows src/cues.json: sparse while the
// screen is captured, the groove for the editor, a filtered lift for Beautify, back for Share,
// then an outro that lets the last chord ring. The interface sounds (clicks, keys, the shutter,
// typing) sit in the mix on the frames the film shows them.
//
//   node scripts/make-music.mjs

import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import sheet from "../src/cues.json" with { type: "json" };

const OUT = join(dirname(fileURLToPath(import.meta.url)), "..", "music.wav");

const SR = 44100;
const BEAT = 60 / sheet.bpm;
const BAR = 4 * BEAT;
const S = sheet.sections;
const END = S.end;
const N = Math.ceil((END * BAR + 3) * SR);

const L = new Float32Array(N);
const R = new Float32Array(N);
const sendL = new Float32Array(N);
const sendR = new Float32Array(N);
const echoL = new Float32Array(N);
const echoR = new Float32Array(N);
const duck = new Float32Array(N).fill(1);

let seed = 0x7a11c3;
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const noise = () => random() * 2 - 1;
const mtof = (m) => 440 * 2 ** ((m - 69) / 12);
const sec = (bars) => bars * BAR;
const between = (b, from, to) => b >= from && b < to;
const add = (buf, i, v) => {
  if (i >= 0 && i < N) buf[i] += v;
};
// cue → seconds (cues are in beats)
const cueAt = (name) => sheet.cues[name] * BEAT;

// Topology-preserving state-variable filter.
const svf = () => {
  let ic1 = 0;
  let ic2 = 0;
  return (x, cutoff, q = 0.7) => {
    const g = Math.tan((Math.PI * Math.min(cutoff, SR * 0.45)) / SR);
    const k = 1 / q;
    const a1 = 1 / (1 + g * (g + k));
    const a2 = g * a1;
    const a3 = g * a2;
    const v3 = x - ic2;
    const v1 = a1 * ic1 + a2 * v3;
    const v2 = ic2 + a2 * ic1 + a3 * v3;
    ic1 = 2 * v1 - ic1;
    ic2 = 2 * v2 - ic2;
    return { lp: v2, bp: v1, hp: x - k * v1 - v2 };
  };
};

// Band-limited sawtooth (polyBLEP).
const saw = (phase, dt) => {
  let y = 2 * phase - 1;
  if (phase < dt) {
    const t = phase / dt;
    y -= t + t - t * t - 1;
  } else if (phase > 1 - dt) {
    const t = (phase - 1) / dt;
    y -= t * t + t + t + 1;
  }
  return y;
};


// ---------------------------------------------------------------- harmony

// F minor: Fm9, Dbmaj9, Eb6/9, Cm7(11), one chord a bar.
const chords = [
  [53, 56, 60, 63, 67],
  [49, 53, 56, 60, 63],
  [51, 55, 58, 60, 65],
  [48, 55, 58, 63, 65],
];
const roots = [41, 37, 39, 36];
const chordAt = (b) => chords[Math.floor(b) % 4];
const rootAt = (b) => roots[Math.floor(b) % 4];

// ---------------------------------------------------------------- arrangement

const groove = (b) => between(b, S.edit, S.beautify) || between(b, S.share, S.outro + 2);
const kickOn = (b) => groove(b) || between(b, S.capture + 2, S.edit);
const lift = (b) => between(b, S.beautify, S.share);

// ---------------------------------------------------------------- drums

const kicks = [];
const kick = (t0, gain = 1) => {
  kicks.push(t0);
  const start = Math.round(t0 * SR);
  let phase = 0;
  for (let i = 0; i < 0.28 * SR; i++) {
    const t = i / SR;
    phase += (46 + 95 * Math.exp(-t * 38)) / SR;
    const v = Math.tanh(2.4 * Math.sin(2 * Math.PI * phase) * Math.exp(-t * 11)) * 0.8 * gain;
    add(L, start + i, v);
    add(R, start + i, v);
  }
};

const clap = (t0, gain = 1) => {
  const start = Math.round(t0 * SR);
  const f = svf();
  for (let i = 0; i < 0.3 * SR; i++) {
    const t = i / SR;
    const burst = [0, 0.008, 0.017].some((o) => t >= o && t < o + 0.006) ? 1 : 0;
    const env = Math.max(burst, t > 0.017 ? Math.exp(-(t - 0.017) * 22) : 0);
    const v = f(noise(), 1800, 1.1).bp * env * 0.55 * gain;
    add(L, start + i, v);
    add(R, start + i, v);
    add(sendL, start + i, v * 0.5);
    add(sendR, start + i, v * 0.5);
  }
};

const hat = (t0, gain, len = 0.03, pan = 0) => {
  const start = Math.round(t0 * SR);
  const f = svf();
  for (let i = 0; i < len * 5 * SR; i++) {
    const v = f(noise(), 10000, 0.9).hp * Math.exp(-i / SR / len) * gain;
    add(L, start + i, v * (1 - pan));
    add(R, start + i, v * (1 + pan));
  }
};

// A rim, tuned, for the syncopations.
const rim = (t0, gain) => {
  const start = Math.round(t0 * SR);
  for (let i = 0; i < 0.06 * SR; i++) {
    const t = i / SR;
    const v = (Math.sin(2 * Math.PI * 1650 * t) * 0.6 + noise() * 0.2) * Math.exp(-t * 70) * gain;
    add(L, start + i, v * 0.7);
    add(R, start + i, v * 1.1);
    add(echoL, start + i, v * 0.4);
  }
};

const swing = (k) => (k % 2 ? 0.055 * BEAT : 0);
for (let b = 0; b < END; b++) {
  const t = sec(b);
  const soft = b >= S.outro ? 0.8 : between(b, S.capture, S.edit) ? 0.7 : 1;
  if (kickOn(b)) for (let k = 0; k < 4; k++) kick(t + k * BEAT, soft);
  if (groove(b)) {
    clap(t + BEAT, soft);
    clap(t + 3 * BEAT, soft);
    for (let k = 0; k < 16; k++) hat(t + k * 0.25 * BEAT + swing(k), [0.16, 0.05, 0.1, 0.06][k % 4] * soft, k % 4 === 2 ? 0.07 : 0.025, k % 2 ? 0.3 : -0.2);
    for (const r of [0.75, 2.25, 3.5]) rim(t + r * BEAT, 0.09);
  } else if (b < S.edit || lift(b)) {
    // just air: soft sixteenths
    for (let k = 0; k < 16; k++) hat(t + k * 0.25 * BEAT + swing(k), k % 2 ? 0.05 : 0.025, 0.02, k % 2 ? 0.4 : -0.4);
  }
}

for (const t0 of kicks) {
  const start = Math.round(t0 * SR);
  const n = Math.round(0.2 * SR);
  for (let i = 0; i < n && start + i < N; i++) {
    const p = i / n;
    duck[start + i] = Math.min(duck[start + i], 0.25 + 0.75 * p * p * (3 - 2 * p));
  }
}

// ---------------------------------------------------------------- melodic

const fm = (t, f, ratio, index, fall) => Math.sin(2 * Math.PI * f * t + index * Math.exp(-t * fall) * Math.sin(2 * Math.PI * f * ratio * t));

// Electric piano: sustained chords where there is no groove, short syncopated stabs where there is.
const stabs = [[0, 0.5], [1.5, 0.4], [2.75, 0.75]];
for (let b = 0; b < END; b++) {
  const held = !groove(b);
  const hits = held ? [[0, 3.8]] : stabs;
  for (const [beat, len] of hits) {
    const t0 = sec(b) + beat * BEAT;
    const start = Math.round(t0 * SR);
    const hold = len * BEAT;
    const n = Math.round((hold + 1.2) * SR);
    const gain = held ? (b >= S.outro + 2 ? 0.07 : 0.045) : 0.05;
    const cutoff = (t) => (lift(b) ? 700 + 4000 * ((b - S.beautify + t / BAR) / 4) ** 2 : 5000);
    for (const [k, note] of chordAt(b).entries()) {
      const f = mtof(note) * (1 + (k - 2) * 0.0007);
      const filt = svf();
      const pan = (k - 2) * 0.22;
      for (let i = 0; i < n; i++) {
        const t = i / SR;
        const env = Math.min(1, t / (held ? 0.06 : 0.004)) * Math.exp(-t * (held ? 0.5 : 2.2)) * (t < hold ? 1 : Math.max(0, 1 - (t - hold) / 1.2));
        const x = fm(t, f, 1, 1.4, 3) * 0.8 + fm(t, f, 14, 0.4, 30) * 0.15;
        const v = filt(x, cutoff(t), 0.7).lp * env * gain;
        const j = start + i;
        if (j >= N) break;
        const d = groove(b) ? 0.4 + 0.6 * duck[j] : 1;
        L[j] += v * d * (1 - pan);
        R[j] += v * d * (1 + pan);
        sendL[j] += v * 0.45;
        sendR[j] += v * 0.45;
      }
    }
  }
}

// Sub: the root on the one, then a syncopated answer, breathing with the kick.
for (let b = 0; b < END; b++) {
  if (!groove(b)) continue;
  for (const [beat, len, oct] of [[0, 1.2, 0], [1.75, 0.5, 0], [2.5, 0.4, 12], [3, 0.8, 0]]) {
    const start = Math.round((sec(b) + beat * BEAT) * SR);
    const f = mtof(rootAt(b) - 12 + oct);
    const n = Math.round(len * BEAT * SR);
    let phase = 0;
    for (let i = 0; i < n; i++) {
      phase = (phase + f / SR) % 1;
      const env = Math.min(1, i / (0.005 * SR)) * Math.min(1, (n - i) / (0.02 * SR));
      const v = Math.tanh(1.6 * Math.sin(2 * Math.PI * phase)) * env * 0.33 * duck[Math.min(start + i, N - 1)];
      add(L, start + i, v);
      add(R, start + i, v);
    }
  }
}

// A glassy pluck: a short motif in the second half of the editor and over Share.
const motif = [[0, 72], [0.75, 75], [1.5, 79], [2.5, 77], [3, 75]];
for (let b = S.edit + 3; b < S.outro + 1; b++) {
  if (!groove(b)) continue;
  for (const [beat, note] of motif) {
    const start = Math.round((sec(b) + beat * BEAT) * SR);
    const f = mtof(note + (Math.floor(b) % 4 === 1 ? -4 : Math.floor(b) % 4 === 3 ? -5 : 0));
    for (let i = 0; i < 0.5 * SR; i++) {
      const t = i / SR;
      const v = fm(t, f, 3, 1.8, 18) * Math.exp(-t * 9) * 0.045;
      const j = start + i;
      if (j >= N) break;
      L[j] += v * 0.8;
      R[j] += v * 1.2;
      echoR[j] += v * 0.6;
    }
  }
}

// Into the breaks: filtered noise rising for a bar, a soft impact on arrival.
const riser = (t0, len, gain) => {
  const start = Math.round(t0 * SR);
  const f = svf();
  const n = Math.round(len * SR);
  for (let i = 0; i < n; i++) {
    const p = i / n;
    const v = f(noise(), 500 * 16 ** p, 2.5).bp * p * p * gain;
    add(L, start + i, v);
    add(R, start + i, v);
    add(sendL, start + i, v * 0.4);
  }
};
const impact = (t0, gain) => {
  const start = Math.round(t0 * SR);
  let phase = 0;
  for (let i = 0; i < 1.5 * SR; i++) {
    const t = i / SR;
    phase += (40 + 40 * Math.exp(-t * 10)) / SR;
    const v = Math.sin(2 * Math.PI * phase) * Math.exp(-t * 3) * gain;
    add(L, start + i, v);
    add(R, start + i, v);
  }
};
riser(sec(S.edit - 1), sec(1), 0.12);
riser(sec(S.share - 1), sec(1), 0.16);
impact(sec(S.edit), 0.45);
impact(sec(S.share), 0.4);

// ---------------------------------------------------------------- interface sounds

const click = (t0, gain = 0.25) => {
  const start = Math.round(t0 * SR);
  const f = svf();
  for (let i = 0; i < 0.03 * SR; i++) {
    const t = i / SR;
    const v = (f(noise(), 3500, 1.5).bp * 0.8 + Math.sin(2 * Math.PI * 2400 * t) * 0.3) * Math.exp(-t * 260) * gain;
    add(L, start + i, v);
    add(R, start + i, v);
  }
};
const key = (t0) => {
  click(t0, 0.32);
  const start = Math.round(t0 * SR);
  for (let i = 0; i < 0.05 * SR; i++) {
    const t = i / SR;
    const v = Math.sin(2 * Math.PI * 180 * t) * Math.exp(-t * 90) * 0.25;
    add(L, start + i, v);
    add(R, start + i, v);
  }
};
const shutter = (t0) => {
  for (const [o, g] of [[0, 0.35], [0.07, 0.28]]) {
    const start = Math.round((t0 + o) * SR);
    const f = svf();
    for (let i = 0; i < 0.09 * SR; i++) {
      const t = i / SR;
      const v = f(noise(), 2600, 0.8).bp * Math.exp(-t * 55) * g;
      add(L, start + i, v);
      add(R, start + i, v);
      add(sendL, start + i, v * 0.3);
    }
  }
};
for (const c of sheet.clicks) click(cueAt(c));
for (const k of sheet.keys) key(cueAt(k));
shutter(cueAt(sheet.shutter));
{
  const { from, to, text } = sheet.typing;
  const a = cueAt(from);
  const step = (cueAt(to) - a) / text.length;
  for (let i = 0; i < text.length; i++) click(a + i * step + (random() - 0.5) * 0.01, text[i] === " " ? 0.12 : 0.08 + random() * 0.05);
}

// ---------------------------------------------------------------- effects

// Ping-pong echo, a dotted eighth.
{
  const d = Math.round(0.75 * BEAT * SR);
  for (let i = d; i < N; i++) {
    echoL[i] += echoR[i - d] * 0.42;
    echoR[i] += echoL[i - d] * 0.42;
  }
  for (let i = 0; i < N; i++) {
    L[i] += echoL[i] * 0.6;
    R[i] += echoR[i] * 0.6;
  }
}

// Freeverb-style reverb on the send.
const reverb = (input, out, spread) => {
  const combs = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617].map((l) => {
    const len = l + spread;
    return { buf: new Float32Array(len), i: 0, len, store: 0 };
  });
  const allpasses = [556, 441, 341, 225].map((l) => {
    const len = l + spread;
    return { buf: new Float32Array(len), i: 0, len };
  });
  const feedback = 0.86;
  const damp = 0.35;
  for (let n = 0; n < N; n++) {
    const x = input[n] * 0.03;
    let y = 0;
    for (const c of combs) {
      const o = c.buf[c.i];
      c.store = o * (1 - damp) + c.store * damp;
      c.buf[c.i] = x + c.store * feedback;
      c.i = (c.i + 1) % c.len;
      y += o;
    }
    for (const a of allpasses) {
      const o = a.buf[a.i];
      a.buf[a.i] = y + o * 0.5;
      a.i = (a.i + 1) % a.len;
      y = o - y;
    }
    out[n] += y;
  }
};
reverb(sendL, L, 0);
reverb(sendR, R, 23);

// ---------------------------------------------------------------- master

// Fade the tail, soft-clip, then normalise to -1 dBFS.
const fadeFrom = Math.round((END * BAR - 0.5) * SR);
let peak = 0;
for (let i = 0; i < N; i++) {
  const fade = i > fadeFrom ? Math.max(0, 1 - (i - fadeFrom) / (N - fadeFrom)) : 1;
  L[i] = Math.tanh(L[i] * 1.2) * fade;
  R[i] = Math.tanh(R[i] * 1.2) * fade;
  peak = Math.max(peak, Math.abs(L[i]), Math.abs(R[i]));
}
const gain = 0.89 / peak;

const data = Buffer.alloc(44 + N * 4);
data.write("RIFF", 0);
data.writeUInt32LE(36 + N * 4, 4);
data.write("WAVEfmt ", 8);
data.writeUInt32LE(16, 16);
data.writeUInt16LE(1, 20);
data.writeUInt16LE(2, 22);
data.writeUInt32LE(SR, 24);
data.writeUInt32LE(SR * 4, 28);
data.writeUInt16LE(4, 32);
data.writeUInt16LE(16, 34);
data.write("data", 36);
data.writeUInt32LE(N * 4, 40);
for (let i = 0; i < N; i++) {
  data.writeInt16LE(Math.round(L[i] * gain * 32767), 44 + i * 4);
  data.writeInt16LE(Math.round(R[i] * gain * 32767), 46 + i * 4);
}
writeFileSync(OUT, data);
console.log(`music.wav: ${(N / SR).toFixed(1)} s`);
