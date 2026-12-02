// The toolbar icons of app/src/ui/icons.rs, redrawn as SVG on the same unit grid (15 pt box:
// a 28×26 button shrunk by 6.5 / 5.5).
const S = 15;
type Pt = readonly [number, number];
const pts = (p: readonly Pt[], mirror = false) =>
  p.map(([x, y]) => `${((mirror ? 1 - x : x) * S).toFixed(2)},${(y * S).toFixed(2)}`).join(" ");
const Poly = ({ p, mirror }: { readonly p: readonly Pt[]; readonly mirror?: boolean }) => <polyline points={pts(p, mirror)} />;

/** Arrow head at the end of a polyline: two strokes 0.5 rad off its direction. */
const Head = ({ p, len, mirror }: { readonly p: readonly Pt[]; readonly len: number; readonly mirror?: boolean }) => {
  const at = ([x, y]: Pt) => [(mirror ? 1 - x : x) * S, y * S];
  const [tx, ty] = at(p[p.length - 1]);
  const [px, py] = at(p[p.length - 2]);
  const n = Math.hypot(tx - px, ty - py);
  const d = [((tx - px) / n) * len * S, ((ty - py) / n) * len * S];
  return (
    <>
      {[0.5, -0.5].map((a) => {
        const b = [d[0] * Math.cos(a) - d[1] * Math.sin(a), d[0] * Math.sin(a) + d[1] * Math.cos(a)];
        return <line key={a} x1={tx} x2={tx - b[0]} y1={ty} y2={ty - b[1]} />;
      })}
    </>
  );
};
const arc = (cx: number, cy: number, r: number, from: number, to: number): Pt[] =>
  Array.from({ length: 25 }, (_, i) => {
    const a = ((from + ((to - from) * i) / 24) * Math.PI) / 180;
    return [cx + r * Math.cos(a), cy + r * Math.sin(a)] as const;
  });
const Dot = ({ x, y, r }: { readonly x: number; readonly y: number; readonly r: number }) => <circle cx={x * S} cy={y * S} fill="currentColor" r={r} stroke="none" />;
const turn = arc(0.5, 0.78, 0.52, -165, -18);
const diagonal: Pt[] = [[0.08, 0.92], [0.92, 0.08]];

const shapes = {
  select: <polygon points={pts([[0.22, 0.02], [0.22, 0.86], [0.42, 0.66], [0.56, 0.98], [0.7, 0.92], [0.57, 0.61], [0.84, 0.61]])} />,
  crop: (
    <>
      <Poly p={[[0.24, 0], [0.24, 0.76], [1, 0.76]]} />
      <Poly p={[[0, 0.24], [0.76, 0.24], [0.76, 1]]} />
    </>
  ),
  rect: <rect height={0.68 * S} rx={2} width={0.92 * S} x={0.04 * S} y={0.16 * S} />,
  ellipse: <ellipse cx={S / 2} cy={S / 2} rx={0.48 * S} ry={0.36 * S} />,
  line: <Poly p={diagonal} />,
  arrow: (
    <>
      <Poly p={diagonal} />
      <Head len={0.42} p={diagonal} />
    </>
  ),
  pen: <Poly p={Array.from({ length: 21 }, (_, i) => [0.04 + (0.92 * i) / 20, 0.5 - 0.32 * Math.sin((i / 20) * 7.5) * (0.4 + (0.6 * i) / 20)] as const)} />,
  text: (
    <>
      <Poly p={[[0.12, 0.1], [0.88, 0.1]]} />
      <Poly p={[[0.5, 0.1], [0.5, 0.94]]} />
      <Poly p={[[0.34, 0.94], [0.66, 0.94]]} />
    </>
  ),
  counter: (
    <>
      <circle cx={S / 2} cy={S / 2} r={S / 2} />
      <Poly p={[[0.38, 0.36], [0.54, 0.22], [0.54, 0.78]]} />
      <Poly p={[[0.38, 0.78], [0.68, 0.78]]} />
    </>
  ),
  loupe: (
    <>
      <circle cx={0.42 * S} cy={0.42 * S} r={0.34 * S} />
      <Poly p={[[0.68, 0.68], [0.98, 0.98]]} />
    </>
  ),
  spotlight: (
    <>
      <path
        d={`M0 ${0.08 * S}H${S}V${0.92 * S}H0Z M${0.3 * S} ${0.32 * S}V${0.68 * S}H${0.7 * S}V${0.32 * S}Z`}
        fill="currentColor"
        fillOpacity={0.45}
        fillRule="evenodd"
        stroke="none"
      />
      <rect height={0.36 * S} rx={1} width={0.4 * S} x={0.3 * S} y={0.32 * S} />
    </>
  ),
  redact: (
    <>
      {[255, 150, 70].flatMap((a, i) =>
        [255, 170, 90].map((b, j) => (
          <rect
            fill="currentColor"
            fillOpacity={((a / 255) * b) / 255}
            height={0.28 * S}
            key={`${i}${j}`}
            rx={1.5}
            stroke="none"
            width={0.28 * S}
            x={(0.02 + 0.34 * j) * S}
            y={(0.02 + 0.34 * i) * S}
          />
        ))
      )}
    </>
  ),
  adjust: (
    <>
      {([[0.15, 0.3], [0.5, 0.72], [0.85, 0.45]] as const).map(([y, k]) => (
        <g key={y}>
          <Poly p={[[0, y], [1, y]]} />
          <Dot r={2.6} x={k} y={y} />
        </g>
      ))}
    </>
  ),
  image: (
    <>
      <rect height={0.8 * S - 1.5} rx={1.5} width={S - 1.5} x={0.75} y={0.1 * S + 0.75} />
      <Poly p={[[0.08, 0.8], [0.4, 0.42], [0.62, 0.66], [0.75, 0.52], [0.92, 0.8]]} />
      <Dot r={1.8} x={0.72} y={0.3} />
    </>
  ),
  undo: (
    <>
      <Poly mirror p={turn} />
      <Head len={0.36} mirror p={turn.slice(-3)} />
    </>
  ),
  redo: (
    <>
      <Poly p={turn} />
      <Head len={0.36} p={turn.slice(-3)} />
    </>
  ),
  copy: (
    <>
      <rect height={0.7 * S} rx={2} width={0.62 * S} x={0.34 * S} y={0.3 * S} />
      <Poly p={[[0.66, 0.16], [0.66, 0], [0.04, 0], [0.04, 0.7], [0.2, 0.7]]} />
    </>
  ),
};

export type IconName = keyof typeof shapes;

export const Icon = ({ name }: { readonly name: IconName }) => (
  <svg
    fill="none"
    height={S}
    stroke="currentColor"
    strokeLinecap="round"
    strokeLinejoin="round"
    strokeWidth={1.6}
    style={{ overflow: "visible" }}
    viewBox={`0 0 ${S} ${S}`}
    width={S}
  >
    {shapes[name]}
  </svg>
);

/** Two columns of three dots: the drag handle of the toolbar and of every panel. */
export const Grip = ({ w, h }: { readonly w: number; readonly h: number }) => (
  <svg height={h} style={{ display: "block" }} width={w}>
    {[0.3, 0.7].flatMap((x) => [0.15, 0.5, 0.85].map((y) => <circle cx={x * w} cy={y * h} fill="currentColor" key={`${x}${y}`} r={1.6} />))}
  </svg>
);
