// Tone curves: control points in the unit square and the table a filter looks values up in. Pure maths.

export interface Curve { pts: number[] }

const N = 256;
export const MAX_NODES = 4;
const lutCache = new WeakMap<Curve, Float32Array>();

/** Clean control points: sorted, ends pinned to x = 0 and x = 1, values 0..1, at most MAX_NODES between. */
export function cleanPoints(pts: number[]): number[] {
  const p: { x: number; y: number }[] = [];
  for (let i = 0; i + 1 < pts.length; i += 2) {
    const x = pts[i], y = pts[i + 1];
    if (Number.isFinite(x) && Number.isFinite(y)) p.push({ x: Math.min(1, Math.max(0, x)), y: Math.min(1, Math.max(0, y)) });
  }
  p.sort((a, b) => a.x - b.x);
  const first = p.length && p[0].x <= 0.001 ? p[0].y : 0;
  const last = p.length && p[p.length - 1].x >= 0.999 ? p[p.length - 1].y : 1;
  const mid = p.filter((q) => q.x > 0.001 && q.x < 0.999);
  const keep: { x: number; y: number }[] = [];
  for (const q of mid) if (!keep.length || q.x - keep[keep.length - 1].x > 0.01) keep.push(q);
  while (keep.length > MAX_NODES) keep.splice(Math.floor(keep.length / 2), 1);
  const out: number[] = [0, first];
  for (const q of keep) out.push(q.x, q.y);
  out.push(1, last);
  return out;
}

/** A 257-entry table of the curve (monotone cubic through its nodes, so it never overshoots). */
export function curveLut(c: Curve): Float32Array {
  let lut = lutCache.get(c);
  if (lut && (lut as unknown as { k?: string }).k === c.pts.join(',')) return lut;
  const pts = cleanPoints(c.pts);
  const n = pts.length / 2;
  const xs: number[] = [], ys: number[] = [];
  for (let i = 0; i < n; i++) { xs.push(pts[i * 2]); ys.push(pts[i * 2 + 1]); }
  const dx: number[] = [], m: number[] = [], t: number[] = new Array(n).fill(0);
  for (let i = 0; i < n - 1; i++) { dx.push(xs[i + 1] - xs[i]); m.push((ys[i + 1] - ys[i]) / dx[i]); }
  t[0] = m[0]; t[n - 1] = m[n - 2];
  for (let i = 1; i < n - 1; i++) t[i] = m[i - 1] * m[i] <= 0 ? 0 : (m[i - 1] + m[i]) / 2;
  for (let i = 0; i < n - 1; i++) {
    if (m[i] === 0) { t[i] = 0; t[i + 1] = 0; continue; }
    const a = t[i] / m[i], b = t[i + 1] / m[i], s = a * a + b * b;
    if (s > 9) { const k = 3 / Math.sqrt(s); t[i] = k * a * m[i]; t[i + 1] = k * b * m[i]; }
  }
  lut = new Float32Array(N + 1);
  let seg = 0;
  for (let k = 0; k <= N; k++) {
    const x = k / N;
    while (seg < n - 2 && x > xs[seg + 1]) seg++;
    const h = dx[seg], s = Math.min(1, Math.max(0, (x - xs[seg]) / h)), s2 = s * s, s3 = s2 * s;
    const y = (2 * s3 - 3 * s2 + 1) * ys[seg] + (s3 - 2 * s2 + s) * h * t[seg] + (-2 * s3 + 3 * s2) * ys[seg + 1] + (s3 - s2) * h * t[seg + 1];
    lut[k] = Math.min(1, Math.max(0, y));
  }
  (lut as unknown as { k?: string }).k = c.pts.join(',');
  lutCache.set(c, lut);
  return lut;
}

export function curveAt(lut: Float32Array, v: number): number {
  const x = (v < 0 ? 0 : v > 1 ? 1 : v) * N, i = x | 0;
  return i >= N ? lut[N] : lut[i] + (lut[i + 1] - lut[i]) * (x - i);
}

