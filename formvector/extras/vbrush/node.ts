// A Vector Brush stroke is a path node whose `d` is the stroke's outline, with the centre line kept in
// node.ext['formvector.vbrush']. `ref` holds a few outline points as they were drawn, so a move, scale or turn made
// by any core tool is read back onto the centre line; an outline edited point by point is a plain path from then on.
import { polyToPath } from '../../engine/geometry';
import { anchor, newId, type Doc, type Mat, type PathData, type PathNode, type VNode } from '../core';
import { styleById } from '../styles/list';
import { styleKind, type BrushStyle } from '../styles/kinds';
import { simplify, strokeRings, type Ring, type StrokeGeom } from './outline';

export const VBRUSH = 'formvector.vbrush';

export interface VStroke extends StrokeGeom { pts: number[]; size: number; thin?: number; taper?: [number, number]; closed?: boolean; bstyle?: string }
interface Stored extends VStroke { n: number; ref: number[]; sum?: number[] }

export function ringsToPath(rings: Ring[]): PathData {
  return rings.filter((r) => r.length >= 3).flatMap((r) => polyToPath(r.map(([x, y]) => ({ x, y })), true));
}

export function vstrokeOutline(g: StrokeGeom, s: BrushStyle | undefined): PathData {
  const k = styleKind(s?.kind);
  if (s && k?.stamps) return k.stamps(g, s);
  if (s && k?.outline) return ringsToPath(k.outline(g, s));
  return ringsToPath(strokeRings(g));
}

const flat = (d: PathData): Array<{ x: number; y: number }> => d.flatMap((sp) => sp.pts);
const REF = 8;

function sumsOf(d: PathData): number[] {
  const s = [0, 0, 0, 0, 0, 0, 0];
  let k = 0;
  for (const sp of d) for (const a of sp.pts) for (const [x, y] of [[a.x, a.y], [a.ix, a.iy], [a.ox, a.oy]]) {
    const w1 = 1 + (k % 7), w2 = 1.5 + Math.cos(k * 1.3);
    s[0] += w1 * x; s[1] += w1 * y; s[2] += w2 * x; s[3] += w2 * y; s[4] += w1; s[5] += w2; s[6] = Math.max(s[6], Math.abs(x), Math.abs(y));
    k++;
  }
  return s;
}

function refOf(d: PathData): { n: number; ref: number[]; sum: number[] } {
  const pts = flat(d), n = pts.length, ref: number[] = [];
  for (let k = 0; k < Math.min(REF, n); k++) { const i = Math.floor((k * n) / Math.min(REF, n)); ref.push(i, pts[i].x, pts[i].y); }
  return { n, ref, sum: sumsOf(d) };
}

function sumsAgree(s: number[], m: Mat, d: PathData): boolean {
  const now = sumsOf(d), tol = 1e-7 * (s[4] + s[5]) * (1 + Math.max(s[6], now[6]));
  const px = (x: number, y: number, w: number): [number, number] => [m[0] * x + m[2] * y + m[4] * w, m[1] * x + m[3] * y + m[5] * w];
  const [a, b] = px(s[0], s[1], s[4]), [c, e] = px(s[2], s[3], s[5]);
  return Math.abs(a - now[0]) <= tol && Math.abs(b - now[1]) <= tol && Math.abs(c - now[2]) <= tol && Math.abs(e - now[3]) <= tol;
}

function solve(src: number[][], dst: number[][]): Mat | null {
  const [a, b, c] = src, [A, B, C] = dst;
  const det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
  if (Math.abs(det) < 1e-9) return null;
  const m0 = ((B[0] - A[0]) * (c[1] - a[1]) - (C[0] - A[0]) * (b[1] - a[1])) / det;
  const m2 = ((C[0] - A[0]) * (b[0] - a[0]) - (B[0] - A[0]) * (c[0] - a[0])) / det;
  const m1 = ((B[1] - A[1]) * (c[1] - a[1]) - (C[1] - A[1]) * (b[1] - a[1])) / det;
  const m3 = ((C[1] - A[1]) * (b[0] - a[0]) - (B[1] - A[1]) * (c[0] - a[0])) / det;
  return [m0, m1, m2, m3, A[0] - m0 * a[0] - m2 * a[1], A[1] - m1 * a[0] - m3 * a[1]];
}

function fitXf(s: Stored, d: PathData): Mat | null {
  const pts = flat(d);
  if (pts.length !== s.n || s.ref.length < 3) return null;
  const src: number[][] = [], dst: number[][] = [];
  for (let k = 0; k + 2 < s.ref.length; k += 3) { const p = pts[s.ref[k]]; if (!p) return null; src.push([s.ref[k + 1], s.ref[k + 2]]); dst.push([p.x, p.y]); }
  let m: Mat | null = null;
  const dx = dst[0][0] - src[0][0], dy = dst[0][1] - src[0][1];
  outer: for (let i = 0; i < src.length; i++) for (let j = i + 1; j < src.length; j++) for (let k = j + 1; k < src.length; k++) { m = solve([src[i], src[j], src[k]], [dst[i], dst[j], dst[k]]); if (m) break outer; }
  m ??= [1, 0, 0, 1, dx, dy];
  const tol = 1e-3 + s.size * 0.01 * Math.max(1, Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])));
  for (let i = 0; i < src.length; i++) {
    const x = m[0] * src[i][0] + m[2] * src[i][1] + m[4], y = m[1] * src[i][0] + m[3] * src[i][1] + m[5];
    if (Math.hypot(x - dst[i][0], y - dst[i][1]) > tol) return null;
  }
  return !s.sum || sumsAgree(s.sum, m, d) ? m : null;
}

const isIdent = (m: Mat): boolean => Math.abs(m[0] - 1) < 1e-9 && Math.abs(m[3] - 1) < 1e-9 && Math.abs(m[1]) < 1e-9 && Math.abs(m[2]) < 1e-9 && Math.abs(m[4]) < 1e-9 && Math.abs(m[5]) < 1e-9;

export function transformGeom<T extends VStroke>(g: T, m: Mat): T {
  const pts = g.pts.slice();
  for (let i = 0; i + 2 < pts.length; i += 3) {
    const x = pts[i], y = pts[i + 1];
    pts[i] = m[0] * x + m[2] * y + m[4];
    pts[i + 1] = m[1] * x + m[3] * y + m[5];
  }
  return { ...g, pts, size: g.size * (Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])) || 1) };
}

const seen = new WeakMap<object, VStroke | null>();

export function vstrokeOf(n: VNode | null | undefined): VStroke | null {
  if (!n || n.kind !== 'path') return null;
  const raw = n.ext?.[VBRUSH] as Stored | undefined;
  if (!raw || !Array.isArray(raw.pts) || typeof raw.size !== 'number') return null;
  const hit = seen.get(n);
  if (hit !== undefined) return hit;
  const m = fitXf(raw, n.d);
  const { n: _n, ref: _r, sum: _s, ...g } = raw;
  const out = m ? (isIdent(m) ? g : transformGeom(g, m)) : null;
  seen.set(n, out);
  return out;
}

export const isVStroke = (n: VNode | null | undefined): n is PathNode => !!vstrokeOf(n);

export function restroke(n: PathNode, g: VStroke, doc: Doc | null): PathNode {
  const d = vstrokeOutline(g, styleById(doc, g.bstyle));
  const geom: VStroke = { pts: g.pts, size: g.size, ...(g.thin !== undefined ? { thin: g.thin } : {}), ...(g.taper ? { taper: g.taper } : {}), ...(g.closed ? { closed: true } : {}), ...(g.bstyle ? { bstyle: g.bstyle } : {}) };
  const out: PathNode = { ...n, d, rule: 'nonzero', live: undefined, ext: { ...(n.ext ?? {}), [VBRUSH]: { ...geom, ...refOf(d) } } };
  seen.set(out, geom);
  return out;
}

export function makeVStroke(g: VStroke, base: Omit<PathNode, 'd' | 'rule' | 'kind'>, doc: Doc | null): PathNode {
  return restroke({ ...base, kind: 'path', d: [], rule: 'nonzero' }, g, doc);
}

export function plainPath(n: PathNode): PathNode {
  if (!n.ext?.[VBRUSH]) return n;
  const { [VBRUSH]: _v, ...rest } = n.ext;
  return { ...n, ext: Object.keys(rest).length ? rest : undefined };
}

function autoSmooth(pts: PathNode['d'][number]['pts'], i: number, k = 1 / 6): PathNode['d'][number]['pts'][number] {
  const n = pts.length, a = pts[i];
  const prev = i > 0 ? pts[i - 1] : n > 2 ? pts[n - 1] : null;
  const next = i < n - 1 ? pts[i + 1] : n > 2 ? pts[0] : null;
  if (!prev && !next) return { ...a, ix: a.x, iy: a.y, ox: a.x, oy: a.y };
  const from = prev ?? a, to = next ?? a;
  const tx = (to.x - from.x) * k * (prev && next ? 1 : 2), ty = (to.y - from.y) * k * (prev && next ? 1 : 2);
  return { ...a, ix: a.x - tx, iy: a.y - ty, ox: a.x + tx, oy: a.y + ty, smooth: true };
}

export function strokeToAnchors(g: StrokeGeom, tol: number): PathData | null {
  const ring = strokeRings(g)[0] ?? [];
  if (ring.length < 3) return null;
  const pts = simplify(ring, tol, true).map(([x, y]) => anchor(x, y));
  if (pts.length < 3) return null;
  return [{ closed: true, pts: pts.map((_, i) => autoSmooth(pts, i)) }];
}

export function vstrokeToPath(n: PathNode, tol: number, fresh = true): PathNode | null {
  const g = vstrokeOf(n);
  const d = g ? strokeToAnchors(g, tol) : null;
  if (!d) return null;
  return { ...plainPath(n), ...(fresh ? { id: newId('p') } : {}), d, rule: 'nonzero', live: undefined };
}
