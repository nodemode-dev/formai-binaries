import { meshCurves, meshOutline, segsToSub, type MeshSpec } from './envelope';
import { bezPoint, flattenSub, insideFill, nearestOnPath, pathBounds, pointInPolygon } from './geometry';
import { mixColor, toRgb } from './paint';
import type { Color, MeshNode, MeshPoint, PathData, Pt } from './types';

export interface MeshQuad { pts: [Pt, Pt, Pt, Pt]; color: Color; opacity: number }

function edge(a: MeshPoint, ah: Pt, b: MeshPoint, bh: Pt): [Pt, Pt, Pt, Pt] {
  return [{ x: a.x, y: a.y }, { x: a.x + ah.x, y: a.y + ah.y }, { x: b.x + bh.x, y: b.y + bh.y }, { x: b.x, y: b.y }];
}

export function patchEval(m: MeshNode, r: number, c: number): (u: number, v: number) => { p: Pt; color: Color; opacity: number } {
  const w = m.cols + 1;
  const p00 = m.points[r * w + c], p10 = m.points[r * w + c + 1], p01 = m.points[(r + 1) * w + c], p11 = m.points[(r + 1) * w + c + 1];
  const top = edge(p00, p00.h[0], p10, p10.h[1]), bottom = edge(p01, p01.h[0], p11, p11.h[1]);
  const left = edge(p00, p00.h[2], p01, p01.h[3]), right = edge(p10, p10.h[2], p11, p11.h[3]), field = patchField(m, r, c);
  return (u, v) => {
    const t = bezPoint(top, u), b = bezPoint(bottom, u), l = bezPoint(left, v), rr = bezPoint(right, v);
    const x = (1 - v) * t.x + v * b.x + (1 - u) * l.x + u * rr.x - ((1 - u) * (1 - v) * p00.x + u * (1 - v) * p10.x + (1 - u) * v * p01.x + u * v * p11.x);
    const y = (1 - v) * t.y + v * b.y + (1 - u) * l.y + u * rr.y - ((1 - u) * (1 - v) * p00.y + u * (1 - v) * p10.y + (1 - u) * v * p01.y + u * v * p11.y);
    const k = field(u, v);
    return { p: { x, y }, color: { kind: 'rgb', r: k[0], g: k[1], b: k[2] }, opacity: Math.max(0, Math.min(1, k[3])) };
  };
}

const steepness = (before: number, h0: number, after: number, h1: number): number => {
  if (h0 <= 0) return after;
  if (h1 <= 0) return before;
  if (before * after <= 0) return 0;
  const a = 2 * h1 + h0, b = h1 + 2 * h0;
  return (a + b) / (a / before + b / after);
};

function patchField(m: MeshNode, r: number, c: number): (u: number, v: number) => number[] {
  const w = m.cols + 1, memo = new Map<number, number[]>();
  const at = (j: number, i: number): number[] => {
    const k = j * w + i, had = memo.get(k);
    if (had) return had;
    const q = m.points[k], t = toRgb(q.color), out = [t.r, t.g, t.b, q.opacity];
    memo.set(k, out);
    return out;
  };
  const gap = (j0: number, i0: number, j1: number, i1: number): number => {
    if (j0 < 0 || i0 < 0 || j1 > m.rows || i1 > m.cols) return 0;
    const a = m.points[j0 * w + i0], b = m.points[j1 * w + i1];
    return Math.max(1e-6, Math.hypot(a.x - b.x, a.y - b.y));
  };
  const corner = (j: number, i: number): { f: number[]; u: number[]; v: number[] } => {
    const f = at(j, i);
    const along = (dj: number, di: number): number[] => {
      const h0 = gap(j - dj, i - di, j, i), h1 = gap(j, i, j + dj, i + di), a = h0 ? at(j - dj, i - di) : f, b = h1 ? at(j + dj, i + di) : f;
      return f.map((x, k) => steepness(h0 ? (x - a[k]) / h0 : 0, h0, h1 ? (b[k] - x) / h1 : 0, h1));
    };
    return { f, u: along(0, 1), v: along(1, 0) };
  };
  const q00 = corner(r, c), q10 = corner(r, c + 1), q01 = corner(r + 1, c), q11 = corner(r + 1, c + 1);
  const top = gap(r, c, r, c + 1), bottom = gap(r + 1, c, r + 1, c + 1), left = gap(r, c, r + 1, c), right = gap(r, c + 1, r + 1, c + 1);
  return (u, v) => {
    const u1 = u * u * (3 - 2 * u), u0 = 1 - u1, us = u * (1 - u) * (1 - u), ue = -u * u * (1 - u);
    const v1 = v * v * (3 - 2 * v), v0 = 1 - v1, vs = v * (1 - v) * (1 - v), ve = -v * v * (1 - v);
    const out = [0, 0, 0, 0];
    for (let k = 0; k < 4; k++) {
      const x = v0 * (u0 * q00.f[k] + u1 * q10.f[k] + top * (us * q00.u[k] + ue * q10.u[k])) + v1 * (u0 * q01.f[k] + u1 * q11.f[k] + bottom * (us * q01.u[k] + ue * q11.u[k]))
        + vs * (u0 * left * q00.v[k] + u1 * right * q10.v[k]) + ve * (u0 * left * q01.v[k] + u1 * right * q11.v[k]);
      out[k] = Math.max(Math.min(q00.f[k], q10.f[k], q01.f[k], q11.f[k]), Math.min(Math.max(q00.f[k], q10.f[k], q01.f[k], q11.f[k]), x));
    }
    return out;
  };
}

export function patchColor(m: MeshNode, r: number, c: number, u: number, v: number): number[] { return patchField(m, r, c)(u, v); }

const asSpec = (m: MeshNode): MeshSpec => ({ kind: 'mesh', rows: m.rows, cols: m.cols, points: m.points, h: m.points.map((p) => p.h) });
const outlines = new WeakMap<MeshNode, PathData>();
export function meshRim(m: MeshNode): PathData {
  let d = outlines.get(m);
  if (!d) { d = meshOutline(asSpec(m)); outlines.set(m, d); }
  return d;
}
export const meshLines = (m: MeshNode): PathData => meshCurves(asSpec(m)).map((s) => segsToSub([s], false));

const strays = new WeakMap<MeshNode, PathData[]>();
/** The outlines of the patches that reach past the mesh's own rim, as they do when a point or handle is dragged over it. */
export function strayPatches(m: MeshNode): PathData[] {
  const had = strays.get(m);
  if (had) return had;
  const rim = flattenSub(meshRim(m)[0], 0.1), box = pathBounds(meshRim(m)), slack = 1e-3 * Math.max(box.w, box.h), out: PathData[] = [], w = m.cols + 1;
  const outside = (p: Pt): boolean => pointInPolygon(p, rim) === 0 && rim.every((a, i) => {
    const b = rim[(i + 1) % rim.length], dx = b.x - a.x, dy = b.y - a.y, t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy || 1)));
    return Math.hypot(p.x - a.x - dx * t, p.y - a.y - dy * t) > slack;
  });
  for (let r = 0; r < m.rows; r++) for (let c = 0; c < m.cols; c++) {
    const f = patchEval(m, r, c), at = [0, 0.25, 0.5, 0.75, 1];
    if (!at.some((v) => at.some((u) => outside(f(u, v).p)))) continue;
    const P = [m.points[r * w + c], m.points[r * w + c + 1], m.points[(r + 1) * w + c + 1], m.points[(r + 1) * w + c]];
    out.push([segsToSub([edge(P[0], P[0].h[0], P[1], P[1].h[1]), edge(P[1], P[1].h[2], P[2], P[2].h[3]), edge(P[2], P[2].h[1], P[3], P[3].h[0]), edge(P[3], P[3].h[3], P[0], P[0].h[2])], true)]);
  }
  strays.set(m, out);
  return out;
}

export function meshCovers(m: MeshNode, p: Pt, tol: number): boolean {
  const rim = meshRim(m);
  return insideFill(rim, p, 'nonzero') || (nearestOnPath(rim, p)?.d ?? Infinity) <= tol || strayPatches(m).some((d) => insideFill(d, p, 'nonzero'));
}

export function meshQuads(m: MeshNode, level: number): MeshQuad[] {
  const out: MeshQuad[] = [];
  for (let r = 0; r < m.rows; r++) for (let c = 0; c < m.cols; c++) {
    const f = patchEval(m, r, c);
    const grid: Pt[][] = [];
    for (let j = 0; j <= level; j++) { const row: Pt[] = []; for (let i = 0; i <= level; i++) row.push(f(i / level, j / level).p); grid.push(row); }
    for (let j = 0; j < level; j++) for (let i = 0; i < level; i++) {
      const mid = f((i + 0.5) / level, (j + 0.5) / level);
      out.push({ pts: [grid[j][i], grid[j][i + 1], grid[j + 1][i + 1], grid[j + 1][i]], color: mid.color, opacity: mid.opacity });
    }
  }
  return out;
}

function sides(d: PathData, rows: number, cols: number): ((u: number, v: number) => Pt) {
  const b = pathBounds(d);
  const sp = d[0];
  const poly = sp ? flattenSub({ ...sp, closed: true }, Math.min(0.1, Math.max(b.w, b.h) / 2000)) : [];
  if (poly.length < 3) return (u, v) => ({ x: b.x + u * b.w, y: b.y + v * b.h });
  const corners = [{ x: b.x, y: b.y }, { x: b.x + b.w, y: b.y }, { x: b.x + b.w, y: b.y + b.h }, { x: b.x, y: b.y + b.h }];
  const near = corners.map((c) => { let k = 0, bd = Infinity; poly.forEach((p, i) => { const dd = Math.hypot(p.x - c.x, p.y - c.y); if (dd < bd) { bd = dd; k = i; } }); return k; });
  const walk = (a: number, z: number, fwd: boolean): Pt[] => { const out: Pt[] = []; let i = a; for (let g = 0; g <= poly.length; g++) { out.push(poly[i]); if (i === z) break; i = fwd ? (i + 1) % poly.length : (i - 1 + poly.length) % poly.length; } return out; };
  const cw = ((): boolean => { let s = 0; for (let i = 0; i < poly.length; i++) { const p = poly[i], q = poly[(i + 1) % poly.length]; s += p.x * q.y - q.x * p.y; } return s > 0; })();
  const top = walk(near[0], near[1], cw), right = walk(near[1], near[2], cw), bottom = walk(near[3], near[2], !cw), left = walk(near[0], near[3], !cw);
  const runs = new Map([top, right, bottom, left].map((line) => {
    const cum = [0], n = line === top || line === bottom ? cols : rows, stops: number[] = [], bends: Array<{ i: number; turn: number }> = [];
    for (let i = 1; i < line.length; i++) cum.push(cum[i - 1] + Math.hypot(line[i].x - line[i - 1].x, line[i].y - line[i - 1].y));
    const total = cum[cum.length - 1] || 1;
    for (let i = 1; i < line.length - 1; i++) {
      const a = line[i - 1], p = line[i], b = line[i + 1], turn = Math.abs(Math.atan2((p.x - a.x) * (b.y - p.y) - (p.y - a.y) * (b.x - p.x), (p.x - a.x) * (b.x - p.x) + (p.y - a.y) * (b.y - p.y)));
      if (turn > 0.35) bends.push({ i, turn });
    }
    for (const { i } of bends.sort((a, b) => b.turn - a.turn)) {
      const want = Math.round((cum[i] / total) * n), free = [want, want - 1, want + 1].find((k) => k > 0 && k < n && stops[k] === undefined && stops.every((s, j) => (j < k ? s < cum[i] : s > cum[i])));
      if (free !== undefined) stops[free] = cum[i];
    }
    stops[0] = 0; stops[n] = total;
    const marks = Object.keys(stops).map(Number).sort((a, b) => a - b).map((k) => [k / n, stops[k]] as const);
    return [line, { cum, marks }] as const;
  }));
  const at = (line: Pt[], t: number): Pt => {
    if (line.length < 2) return line[0] ?? { x: 0, y: 0 };
    const { cum, marks } = runs.get(line) as { cum: number[]; marks: ReadonlyArray<readonly [number, number]> };
    let g = 0;
    while (g < marks.length - 2 && t > marks[g + 1][0]) g++;
    const want = marks[g][1] + ((t - marks[g][0]) / (marks[g + 1][0] - marks[g][0])) * (marks[g + 1][1] - marks[g][1]);
    let lo = 0, hi = cum.length - 1;
    while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (cum[mid] <= want) lo = mid; else hi = mid; }
    const k = (want - cum[lo]) / (cum[hi] - cum[lo] || 1);
    return { x: line[lo].x + (line[hi].x - line[lo].x) * k, y: line[lo].y + (line[hi].y - line[lo].y) * k };
  };
  const P00 = top[0], P10 = top[top.length - 1], P01 = bottom[0], P11 = bottom[bottom.length - 1];
  return (u, v) => {
    const t = at(top, u), bo = at(bottom, u), l = at(left, v), r = at(right, v);
    return { x: (1 - v) * t.x + v * bo.x + (1 - u) * l.x + u * r.x - ((1 - u) * (1 - v) * P00.x + u * (1 - v) * P10.x + (1 - u) * v * P01.x + u * v * P11.x), y: (1 - v) * t.y + v * bo.y + (1 - u) * l.y + u * r.y - ((1 - u) * (1 - v) * P00.y + u * (1 - v) * P10.y + (1 - u) * v * P01.y + u * v * P11.y) };
  };
}

/** The start handle of the cubic through a curve's points at 0, 1/3, 2/3 and 1; exact when the curve is a cubic. */
function handleThrough(at: (t: number) => Pt): Pt {
  const a = at(0), b = at(1 / 3), c = at(2 / 3), d = at(1);
  return { x: (18 * b.x - 11 * a.x - 9 * c.x + 2 * d.x) / 6, y: (18 * b.y - 11 * a.y - 9 * c.y + 2 * d.y) / 6 };
}

export function buildMesh(d: PathData, rows: number, cols: number, color: Color, highlight: 'flat' | 'center' | 'edge' = 'flat'): Pick<MeshNode, 'rows' | 'cols' | 'points'> {
  const f = sides(d, rows, cols), pts: MeshPoint[] = [], du = 1 / cols, dv = 1 / rows;
  const white: Color = { kind: 'rgb', r: 255, g: 255, b: 255 };
  for (let j = 0; j <= rows; j++) for (let i = 0; i <= cols; i++) {
    const u = i / cols, v = j / rows, p = f(u, v);
    const h = (uu: number, vv: number): Pt => handleThrough((t) => f(Math.max(0, Math.min(1, u + (uu - u) * t)), Math.max(0, Math.min(1, v + (vv - v) * t))));
    const centerness = 1 - Math.min(1, Math.hypot(u - 0.5, v - 0.5) * 2);
    const col = highlight === 'center' ? mixColor(color, white, centerness * 0.85) : highlight === 'edge' ? mixColor(color, white, (1 - centerness) * 0.85) : color;
    pts.push({ x: p.x, y: p.y, color: col, opacity: 1, h: [i < cols ? h(u + du, v) : { x: 0, y: 0 }, i > 0 ? h(u - du, v) : { x: 0, y: 0 }, j < rows ? h(u, v + dv) : { x: 0, y: 0 }, j > 0 ? h(u, v - dv) : { x: 0, y: 0 }] });
  }
  return { rows, cols, points: pts };
}

export function meshPointAt(m: MeshNode, p: Pt, tol: number): number {
  let best = -1, bd = tol;
  m.points.forEach((q, i) => { const d = Math.hypot(q.x - p.x, q.y - p.y); if (d <= bd) { bd = d; best = i; } });
  return best;
}

export function removeMeshLines(m: MeshNode, idx: number): MeshNode {
  const w = m.cols + 1, r = Math.floor(idx / w), c = idx % w;
  const dropRow = r > 0 && r < m.rows, dropCol = c > 0 && c < m.cols;
  if (!dropRow && !dropCol) return m;
  const rows = Array.from({ length: m.rows + 1 }, (_, j) => j).filter((j) => !(dropRow && j === r));
  const cols = Array.from({ length: m.cols + 1 }, (_, i) => i).filter((i) => !(dropCol && i === c));
  const at = (j: number, i: number): MeshPoint => m.points[j * w + i];
  const pts: MeshPoint[] = [];
  rows.forEach((j, jj) => cols.forEach((i, ii) => {
    const q = at(j, i), h = [...q.h] as MeshPoint['h'];
    const toward = (o: MeshPoint, old: Pt): Pt => {
      const len = Math.hypot(o.x - q.x, o.y - q.y) / 3, ol = Math.hypot(old.x, old.y);
      return ol > 1e-6 ? { x: (old.x / ol) * len, y: (old.y / ol) * len } : { x: (o.x - q.x) / 3, y: (o.y - q.y) / 3 };
    };
    if (ii + 1 < cols.length && cols[ii + 1] !== i + 1) h[0] = toward(at(j, cols[ii + 1]), q.h[0]);
    if (ii > 0 && cols[ii - 1] !== i - 1) h[1] = toward(at(j, cols[ii - 1]), q.h[1]);
    if (jj + 1 < rows.length && rows[jj + 1] !== j + 1) h[2] = toward(at(rows[jj + 1], i), q.h[2]);
    if (jj > 0 && rows[jj - 1] !== j - 1) h[3] = toward(at(rows[jj - 1], i), q.h[3]);
    pts.push({ ...q, h });
  }));
  return { ...m, rows: rows.length - 1, cols: cols.length - 1, points: pts };
}

export function addMeshLine(m: MeshNode, p: Pt): MeshNode {
  let at = { r: 0, c: 0, u: 0, v: 0, d: Infinity };
  for (let r = 0; r < m.rows; r++) for (let c = 0; c < m.cols; c++) {
    const f = patchEval(m, r, c);
    let bu = 0, bv = 0, bd = Infinity;
    const look = (u0: number, v0: number, step: number, n: number): void => {
      for (let j = -n; j <= n; j++) for (let i = -n; i <= n; i++) {
        const u = Math.max(0, Math.min(1, u0 + i * step)), v = Math.max(0, Math.min(1, v0 + j * step)), q = f(u, v).p, d = Math.hypot(q.x - p.x, q.y - p.y);
        if (d < bd) { bd = d; bu = u; bv = v; }
      }
    };
    look(0.5, 0.5, 1 / 16, 8);
    for (let step = 1 / 32; step > 1e-4; step /= 2) look(bu, bv, step, 1);
    if (bd < at.d - 1e-6) at = { r, c, u: bu, v: bv, d: bd };
  }
  if (at.d <= 6) {
    const { r, c, u: bu, v: bv } = at;
    const U = (c + bu) / m.cols, V = (r + bv) / m.rows;
    const sample = (u: number, v: number): { p: Pt; color: Color; opacity: number } => {
      const cc = Math.min(m.cols - 1, Math.floor(u * m.cols)), rr = Math.min(m.rows - 1, Math.floor(v * m.rows));
      return patchEval(m, rr, cc)(u * m.cols - cc, v * m.rows - rr);
    };
    const us: number[] = [], vs: number[] = [];
    for (let i = 0; i <= m.cols; i++) us.push(i / m.cols);
    for (let j = 0; j <= m.rows; j++) vs.push(j / m.rows);
    if (bu > 0.02 && bu < 0.98) us.splice(c + 1, 0, U);
    if (bv > 0.02 && bv < 0.98) vs.splice(r + 1, 0, V);
    const cols = us.length - 1, rows = vs.length - 1, pts: MeshPoint[] = [];
    for (let j = 0; j <= rows; j++) for (let i = 0; i <= cols; i++) {
      const s = sample(us[i], vs[j]);
      const hu = (k: number): Pt => (k < 0 || k > cols ? { x: 0, y: 0 } : handleThrough((t) => sample(us[i] + (us[k] - us[i]) * t, vs[j]).p));
      const hv = (k: number): Pt => (k < 0 || k > rows ? { x: 0, y: 0 } : handleThrough((t) => sample(us[i], vs[j] + (vs[k] - vs[j]) * t).p));
      pts.push({ x: s.p.x, y: s.p.y, color: s.color, opacity: s.opacity, h: [hu(i + 1), hu(i - 1), hv(j + 1), hv(j - 1)] });
    }
    return { ...m, rows, cols, points: pts };
  }
  return m;
}
