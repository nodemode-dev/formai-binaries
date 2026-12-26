import { cornered } from './corners';
import { invert, mul, transformPath } from './geometry';
import type { Mat, PathData } from './types';

/** A line is as wide all round in a document that is shown stretched or slanted. `s` takes the document's space to one
 *  shown as it is, apart from a turn and a size, and `l` takes it back; both keep areas. Drawing the line of `s` times a
 *  path under `l` gives the path where it was, with an even line. `reach` is how much farther a line can go in the
 *  document's space than half its width. */
export interface Pen { s: Mat; l: Mat; reach: number; key: string }

/** The pen for a document shown with the linear part of `m`; null where a line is even already. */
export function penFor(m: readonly number[] | null | undefined): Pen | null {
  if (!m) return null;
  const area = Math.abs(m[0] * m[3] - m[1] * m[2]);
  if (!(area > 1e-12)) return null;
  const a = (m[0] * m[0] + m[1] * m[1]) / area, b = (m[0] * m[2] + m[1] * m[3]) / area, d = (m[2] * m[2] + m[3] * m[3]) / area;
  if (!(Math.abs(a - 1) + Math.abs(b) + Math.abs(d - 1) >= 2e-3) || a + d > 1e8) return null;
  const k = 1 / Math.sqrt(a + d + 2), s: Mat = [(a + 1) * k, b * k, b * k, (d + 1) * k, 0, 0], sum = s[0] + s[3];
  return { s, l: [s[3], -s[1], -s[2], s[0], 0, 0], reach: (sum + Math.sqrt(Math.max(0, sum * sum - 4))) / 2, key: `${s[0].toFixed(6)},${s[1].toFixed(6)},${s[3].toFixed(6)}` };
}

const inside = new WeakMap<Mat, { key: string; pen: Pen }>();
/** The same pen in the space of a symbol instance placed with `xf`. */
export function penInside(pen: Pen, xf: Mat): Pen {
  const hit = inside.get(xf);
  if (hit && hit.key === pen.key) return hit.pen;
  const back = invert(xf), l = mul(back, mul(pen.l, xf));
  const out = { s: mul(back, mul(pen.s, xf)), l, reach: Math.max(1, Math.hypot(l[0], l[1], l[2], l[3])), key: `${pen.key};${xf.join()}` };
  inside.set(xf, { key: pen.key, pen: out });
  return out;
}

const paths = new WeakMap<PathData, { key: string; d: PathData }>();
/** A path in the pen's even space, its live corners made into curves first. */
export function penPath(d: PathData, pen: Pen): PathData {
  const hit = paths.get(d);
  if (hit && hit.key === pen.key) return hit.d;
  const out = transformPath(cornered(d), pen.s);
  paths.set(d, { key: pen.key, d: out });
  return out;
}
