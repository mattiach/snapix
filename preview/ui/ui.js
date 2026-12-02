// Draws Snapix's editor toolbar the way app/src/editor/ui.rs lays it out, with the icons of
// app/src/ui/icons.rs redrawn as SVG on the same unit grid. A page asks for it with
// <div class="bar" data-mode="edit|beautify" data-tool="loupe"></div>.
const S = 15; // an icon's box: 28×26 button shrunk by 6.5 / 5.5
const P = (pts, mirror) => pts.map(([x, y]) => `${((mirror ? 1 - x : x) * S).toFixed(2)},${(y * S).toFixed(2)}`).join(" ");
const line = (pts, mirror) => `<polyline points="${P(pts, mirror)}"/>`;
// arrow head at the end of a polyline, as icons.rs `head`: two strokes 0.5 rad off the direction
const head = (pts, len, mirror) => {
  const at = ([x, y]) => [(mirror ? 1 - x : x) * S, y * S];
  const tip = at(pts[pts.length - 1]);
  const prev = at(pts[pts.length - 2]);
  const n = Math.hypot(tip[0] - prev[0], tip[1] - prev[1]);
  const d = [((tip[0] - prev[0]) / n) * len * S, ((tip[1] - prev[1]) / n) * len * S];
  return [0.5, -0.5]
    .map((a) => {
      const b = [d[0] * Math.cos(a) - d[1] * Math.sin(a), d[0] * Math.sin(a) + d[1] * Math.cos(a)];
      return `<line x1="${tip[0]}" y1="${tip[1]}" x2="${tip[0] - b[0]}" y2="${tip[1] - b[1]}"/>`;
    })
    .join("");
};
const arc = (cx, cy, r, from, to) =>
  Array.from({ length: 25 }, (_, i) => {
    const a = ((from + ((to - from) * i) / 24) * Math.PI) / 180;
    return [cx + r * Math.cos(a), cy + r * Math.sin(a)];
  });
const dot = (x, y, r) => `<circle cx="${x * S}" cy="${y * S}" r="${r}" fill="currentColor" stroke="none"/>`;

const icons = {
  select: `<polygon points="${P([[0.22, 0.02], [0.22, 0.86], [0.42, 0.66], [0.56, 0.98], [0.7, 0.92], [0.57, 0.61], [0.84, 0.61]])}"/>`,
  crop: line([[0.24, 0], [0.24, 0.76], [1, 0.76]]) + line([[0, 0.24], [0.76, 0.24], [0.76, 1]]),
  rect: `<rect x="${0.04 * S}" y="${0.16 * S}" width="${0.92 * S}" height="${0.68 * S}" rx="2"/>`,
  ellipse: `<ellipse cx="${S / 2}" cy="${S / 2}" rx="${0.48 * S}" ry="${0.36 * S}"/>`,
  line: line([[0.08, 0.92], [0.92, 0.08]]),
  arrow: line([[0.08, 0.92], [0.92, 0.08]]) + head([[0.08, 0.92], [0.92, 0.08]], 0.42),
  pen: line(Array.from({ length: 21 }, (_, i) => [0.04 + (0.92 * i) / 20, 0.5 - 0.32 * Math.sin((i / 20) * 7.5) * (0.4 + (0.6 * i) / 20)])),
  text: line([[0.12, 0.1], [0.88, 0.1]]) + line([[0.5, 0.1], [0.5, 0.94]]) + line([[0.34, 0.94], [0.66, 0.94]]),
  counter: `<circle cx="${S / 2}" cy="${S / 2}" r="${S / 2}"/>` + line([[0.38, 0.36], [0.54, 0.22], [0.54, 0.78]]) + line([[0.38, 0.78], [0.68, 0.78]]),
  loupe: `<circle cx="${0.42 * S}" cy="${0.42 * S}" r="${0.34 * S}"/>` + line([[0.68, 0.68], [0.98, 0.98]]),
  spotlight:
    `<path d="M0 ${0.08 * S}H${S}V${0.92 * S}H0Z M${0.3 * S} ${0.32 * S}V${0.68 * S}H${0.7 * S}V${0.32 * S}Z" fill="currentColor" fill-opacity=".45" stroke="none" fill-rule="evenodd"/>` +
    `<rect x="${0.3 * S}" y="${0.32 * S}" width="${0.4 * S}" height="${0.36 * S}" rx="1"/>`,
  redact: [255, 150, 70]
    .flatMap((a, i) =>
      [255, 170, 90].map(
        (b, j) =>
          `<rect x="${(0.02 + 0.34 * j) * S}" y="${(0.02 + 0.34 * i) * S}" width="${0.28 * S}" height="${0.28 * S}" rx="1.5" fill="currentColor" fill-opacity="${((a / 255) * b) / 255}" stroke="none"/>`
      )
    )
    .join(""),
  adjust: [[0.15, 0.3], [0.5, 0.72], [0.85, 0.45]].map(([y, k]) => line([[0, y], [1, y]]) + dot(k, y, 2.6)).join(""),
  image:
    `<rect x="0.75" y="${0.1 * S + 0.75}" width="${S - 1.5}" height="${0.8 * S - 1.5}" rx="1.5"/>` +
    line([[0.08, 0.8], [0.4, 0.42], [0.62, 0.66], [0.75, 0.52], [0.92, 0.8]]) +
    dot(0.72, 0.3, 1.8),
  undo: line(arc(0.5, 0.78, 0.52, -165, -18), true) + head(arc(0.5, 0.78, 0.52, -165, -18).slice(-3), 0.36, true),
  redo: line(arc(0.5, 0.78, 0.52, -165, -18)) + head(arc(0.5, 0.78, 0.52, -165, -18).slice(-3), 0.36),
  copy:
    `<rect x="${0.34 * S}" y="${0.3 * S}" width="${0.62 * S}" height="${0.7 * S}" rx="2"/>` +
    line([[0.66, 0.16], [0.66, 0], [0.04, 0], [0.04, 0.7], [0.2, 0.7]]),
};
const svg = (name) => `<svg viewBox="0 0 ${S} ${S}">${icons[name]}</svg>`;
const button = (name, on, off) => `<span class="ico${on ? " on" : ""}${off ? " off" : ""}">${svg(name)}</span>`;
const grip = `<span class="grip"><span class="dots">${[0.3, 0.7].flatMap((x) => [0.15, 0.5, 0.85].map((y) => `<i style="left:${x * 100}%;top:${y * 100}%"></i>`)).join("")}</span></span>`;

// Panel headers: <div class="hdr">Title</div> gets its grip.
for (const h of document.querySelectorAll(".hdr")) h.insertAdjacentHTML("afterbegin", grip);

for (const bar of document.querySelectorAll(".bar")) {
  const { mode = "edit", tool = "select" } = bar.dataset;
  const tools = ["select", "crop", "rect", "ellipse", "line", "arrow", "pen", "text", "counter", "loupe", "spotlight", "redact", "adjust"];
  bar.innerHTML =
    grip +
    `<span class="sl${mode === "edit" ? " on" : ""}">Edit</span><span class="sl${mode === "beautify" ? " on" : ""}">Beautify</span><i class="sep"></i>` +
    tools.map((t) => button(t, mode === "edit" && t === tool)).join("") +
    button("image") +
    `<i class="sep"></i>${button("undo")}${button("redo", false, true)}<i class="sep"></i>` +
    `<span style="width:4px"></span>${button("copy")}<span style="width:4px"></span><span class="btn primary">Export…</span>`;
}

// Loupes on the image: a circle showing the photo under it magnified, as the Loupe shape does.
for (const l of document.querySelectorAll(".loupe")) {
  const img = document.querySelector(".photo");
  const { cx, cy, r, z } = Object.fromEntries(Object.entries(l.dataset).map(([k, v]) => [k, +v]));
  const w = img.offsetWidth;
  const h = img.offsetHeight;
  Object.assign(l.style, {
    left: `${img.offsetLeft + cx - r}px`,
    top: `${img.offsetTop + cy - r}px`,
    width: `${2 * r}px`,
    height: `${2 * r}px`,
    backgroundImage: `url("${img.getAttribute("src")}")`,
    backgroundSize: `${w * z}px ${h * z}px`,
    backgroundPosition: `${r - cx * z}px ${r - cy * z}px`,
  });
}
