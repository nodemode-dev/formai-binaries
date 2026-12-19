// Ported from FormMorpheus 0.91.0 engine/vector-brush.ts, engine/vector-path.ts (simplify) and engine/steady.ts.
export type Ring = Array<[number, number]>;
export type S = [number, number, number];

export const VEC_THIN = 0.85;

export interface StrokeGeom { pts: number[]; size: number; thin?: number; taper?: [number, number]; closed?: boolean }

export interface BrushPreset { id: string; label: string; thin: number; taper: [number, number] }

export const BRUSH_PRESETS: BrushPreset[] = [
  { id: 'ink', label: 'Ink', thin: 0.85, taper: [0.12, 0.22] },
  { id: 'brush', label: 'Brush', thin: 0.95, taper: [0.25, 0.35] },
  { id: 'pencil', label: 'Pencil', thin: 0.35, taper: [0.04, 0.06] },
  { id: 'marker', label: 'Marker', thin: 0, taper: [0, 0] },
];

export function radiusAt(s: StrokeGeom, p: number): number {
  const thin = s.thin ?? VEC_THIN;
  return Math.max(0.25, (s.size / 2) * (1 - thin + thin * Math.max(0, Math.min(4, p))));
}

export function samples(s: StrokeGeom): S[] {
  const out: S[] = [];
  for (let i = 0; i + 2 < s.pts.length; i += 3) out.push([s.pts[i], s.pts[i + 1], s.pts[i + 2]]);
  return out;
}

export function smoothLine(pts: S[], step: number, closed: boolean): S[] {
  const n = pts.length;
  if (n < 2) return pts.slice();
  if (n === 2) {
    const [a, b] = pts, k = Math.max(1, Math.min(400, Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / Math.max(0.5, step))));
    return Array.from({ length: k + 1 }, (_, j): S => { const t = j / k; return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]; });
  }
  const at = (i: number): S => (closed ? pts[((i % n) + n) % n] : pts[Math.max(0, Math.min(n - 1, i))]);
  const out: S[] = [];
  const last = closed ? n : n - 1;
  for (let i = 0; i < last; i++) {
    const p0 = at(i - 1), p1 = at(i), p2 = at(i + 1), p3 = at(i + 2);
    const len = Math.hypot(p2[0] - p1[0], p2[1] - p1[1]);
    const k = Math.max(1, Math.min(200, Math.ceil(len / Math.max(0.5, step))));
    for (let j = 0; j < k; j++) {
      const t = j / k, t2 = t * t, t3 = t2 * t;
      const cr = (a: number, b: number, c: number, d: number): number => 0.5 * (2 * b + (-a + c) * t + (2 * a - 5 * b + 4 * c - d) * t2 + (-a + 3 * b - 3 * c + d) * t3);
      out.push([cr(p0[0], p1[0], p2[0], p3[0]), cr(p0[1], p1[1], p2[1], p3[1]), p1[2] + (p2[2] - p1[2]) * t]);
    }
  }
  if (!closed) out.push(pts[n - 1]);
  return out;
}

function taperFactor(u: number, taper: [number, number] | undefined): number {
  if (!taper) return 1;
  let f = 1;
  if (taper[0] > 0 && u < taper[0]) f *= Math.sin((u / taper[0]) * (Math.PI / 2));
  if (taper[1] > 0 && u > 1 - taper[1]) f *= Math.sin(((1 - u) / taper[1]) * (Math.PI / 2));
  return Math.max(0.04, f);
}

export function strokeRings(s: StrokeGeom): Ring[] {
  const raw = samples(s);
  if (!raw.length) return [];
  const circle = (cx: number, cy: number, r: number): Ring => Array.from({ length: 24 }, (_, k): [number, number] => [cx + r * Math.cos((k / 24) * Math.PI * 2), cy + r * Math.sin((k / 24) * Math.PI * 2)]);
  if (raw.length === 1) { const [x, y, p] = raw[0]; return [circle(x, y, radiusAt(s, p))]; }
  const closed = !!s.closed && raw.length > 2;
  const pts = smoothLine(raw, Math.max(0.75, s.size * 0.2), closed);
  const n = pts.length;
  const cum: number[] = [0];
  for (let i = 1; i < n; i++) cum.push(cum[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  const total = cum[n - 1] || 1;
  const rad = pts.map((p, i) => radiusAt(s, p[2]) * (closed ? 1 : taperFactor(cum[i] / total, s.taper)));
  return outlineAlong(pts, rad, closed);
}

export function outlineAlong(pts: S[] | Array<[number, number]>, rad: number[], closed: boolean, radR: number[] = rad): Ring[] {
  const n = pts.length;
  if (!n) return [];
  const left: Ring = [], right: Ring = [], dirs: Array<[number, number]> = [];
  for (let i = 0; i < n; i++) {
    const a = closed ? pts[(i - 1 + n) % n] : pts[Math.max(0, i - 1)];
    const b = closed ? pts[(i + 1) % n] : pts[Math.min(n - 1, i + 1)];
    let dx = b[0] - a[0], dy = b[1] - a[1];
    const l = Math.hypot(dx, dy) || 1;
    dx /= l; dy /= l;
    dirs.push([dx, dy]);
    left.push([pts[i][0] - dy * rad[i], pts[i][1] + dx * rad[i]]);
    right.push([pts[i][0] + dy * radR[i], pts[i][1] - dx * radR[i]]);
  }
  if (closed) return [left, right.reverse()];
  const cap = (i: number, from: number): Ring => {
    const out: Ring = [];
    for (let k = 1; k < 8; k++) { const ang = from - (k * Math.PI) / 8; out.push([pts[i][0] + rad[i] * Math.cos(ang), pts[i][1] + rad[i] * Math.sin(ang)]); }
    return out;
  };
  const [edx, edy] = dirs[n - 1], [sdx, sdy] = dirs[0];
  return [[...left, ...cap(n - 1, Math.atan2(edx, -edy)), ...right.reverse(), ...cap(0, Math.atan2(-sdx, sdy))]];
}

export function finishStroke(pts: number[], size: number, tol: number, close: boolean): { pts: number[]; closed: boolean } {
  const n = Math.floor(pts.length / 3);
  if (n < 3) return { pts: pts.slice(), closed: false };
  const P = (i: number): S => [pts[i * 3], pts[i * 3 + 1], pts[i * 3 + 2] * size];
  const keep = new Uint8Array(n);
  keep[0] = 1; keep[n - 1] = 1;
  const stack: Array<[number, number]> = [[0, n - 1]];
  const t2 = tol * tol;
  while (stack.length) {
    const [a, b] = stack.pop() as [number, number];
    const A = P(a), B = P(b);
    const d = [B[0] - A[0], B[1] - A[1], B[2] - A[2]], l2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let worst = -1, at = -1;
    for (let i = a + 1; i < b; i++) {
      const Q = P(i);
      const u = l2 ? Math.max(0, Math.min(1, ((Q[0] - A[0]) * d[0] + (Q[1] - A[1]) * d[1] + (Q[2] - A[2]) * d[2]) / l2)) : 0;
      const e = (Q[0] - A[0] - u * d[0]) ** 2 + (Q[1] - A[1] - u * d[1]) ** 2 + (Q[2] - A[2] - u * d[2]) ** 2;
      if (e > worst) { worst = e; at = i; }
    }
    if (worst > t2 && at > 0) { keep[at] = 1; stack.push([a, at], [at, b]); }
  }
  let out: number[] = [];
  for (let i = 0; i < n; i++) if (keep[i]) out.push(pts[i * 3], pts[i * 3 + 1], pts[i * 3 + 2]);
  let closed = false;
  if (close) {
    const m = out.length / 3;
    let len = 0;
    for (let i = 3; i < out.length; i += 3) len += Math.hypot(out[i] - out[i - 3], out[i + 1] - out[i - 2]);
    const gap = Math.hypot(out[out.length - 3] - out[0], out[out.length - 2] - out[1]);
    if (m >= 4 && len > size * 6 && gap < Math.max(size * 1.5, len * 0.06)) {
      closed = true;
      if (gap < size * 0.5) out = out.slice(0, -3);
    }
  }
  return { pts: out, closed };
}

export function centreRing(s: StrokeGeom): Ring {
  return smoothLine(samples(s), Math.max(1, s.size * 0.3), true).map(([x, y]): [number, number] => [x, y]);
}

export function simplify(pts: Ring, tol: number, closed = false): Ring {
  if (pts.length < 4) return pts.slice();
  const keep = new Uint8Array(pts.length);
  keep[0] = 1; keep[pts.length - 1] = 1;
  const stack: Array<[number, number]> = [[0, pts.length - 1]];
  const t2 = tol * tol;
  while (stack.length) {
    const [a, b] = stack.pop() as [number, number];
    const [ax, ay] = pts[a], [bx, by] = pts[b];
    const dx = bx - ax, dy = by - ay, l2 = dx * dx + dy * dy;
    let worst = -1, at = -1;
    for (let i = a + 1; i < b; i++) {
      const [px, py] = pts[i];
      let d2: number;
      if (!l2) d2 = (px - ax) ** 2 + (py - ay) ** 2;
      else {
        const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / l2));
        d2 = (px - ax - t * dx) ** 2 + (py - ay - t * dy) ** 2;
      }
      if (d2 > worst) { worst = d2; at = i; }
    }
    if (worst > t2 && at > 0) { keep[at] = 1; stack.push([a, at], [at, b]); }
  }
  const out = pts.filter((_, i) => keep[i]);
  return closed && out.length > 3 && out[0][0] === out[out.length - 1][0] && out[0][1] === out[out.length - 1][1] ? out.slice(0, -1) : out;
}

export type SteadyMode = 'smooth' | 'rope' | 'off';

export function steadyStep(at: { x: number; y: number }, x: number, y: number, strength: number, mode: SteadyMode, px: number): void {
  const s = Math.max(0, Math.min(1, strength));
  if (mode === 'rope') {
    const rope = s * 36 * px, dx = x - at.x, dy = y - at.y, dist = Math.hypot(dx, dy);
    if (dist > rope) { at.x += (dx / dist) * (dist - rope); at.y += (dy / dist) * (dist - rope); }
    return;
  }
  const k = mode === 'off' ? 1 : 1 - s * 0.85;
  at.x += (x - at.x) * k;
  at.y += (y - at.y) * k;
}

export function brushShape(preset: string, taperPct: number): { thin: number; taper?: [number, number] } {
  const p = BRUSH_PRESETS.find((x) => x.id === preset) ?? BRUSH_PRESETS[0];
  const want = taperPct / 100, top = Math.max(p.taper[0], p.taper[1]);
  const taper: [number, number] = top > 0 ? [p.taper[0] * (want / top), p.taper[1] * (want / top)] : [want * 0.6, want];
  return { thin: p.thin, ...(want > 0 ? { taper } : {}) };
}
