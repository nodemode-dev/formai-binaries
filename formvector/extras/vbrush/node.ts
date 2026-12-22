// A Vector Brush stroke is a `stroke` node: its centre line of samples (x, y, pressure), its size and shape, and its
// brush style. The outline is made from those on demand. 0.1.0 kept a stroke as a path whose `d` was the outline, with
// the centre line in node.ext['formvector.vbrush'] and `ref` to read moves back; such a path loads as a stroke node.
import { polyToPath } from '../../engine/geometry';
import { anchor, newId, registerNodeKind, type Anchor, type Doc, type FillItem, type Mat, type PathData, type PathNode, type Pt, type StrokeNode, type VNode } from '../core';
import type { GroupNode } from '../../engine/types';
import { hsbToRgb, parseColor, rgbToHsb, toRgb } from '../../engine/paint';
import { drawStyleById, styleById } from '../styles/list';
import { boilKey, styleKind, type BrushStyle, type StampLook } from '../styles/kinds';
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

export function legacyStroke(n: VNode | null | undefined): VStroke | null {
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

export const strokeMode = { node: false };
export function setStrokeKind(on: boolean): void { strokeMode.node = on; }

export type BrushNode = StrokeNode | PathNode;

export function vstrokeOf(n: VNode | null | undefined): VStroke | null {
  if (!n) return null;
  if (n.kind === 'path') return legacyStroke(n);
  if (n.kind !== 'stroke') return null;
  return { pts: n.pts, size: n.size, ...(n.thin !== undefined ? { thin: n.thin } : {}), ...(n.taper ? { taper: n.taper } : {}), ...(n.closed ? { closed: true } : {}), ...(n.bstyle ? { bstyle: n.bstyle } : {}) };
}

export const isVStroke = (n: VNode | null | undefined): n is BrushNode => !!vstrokeOf(n);

const REF = 8;
function refOf(d: PathData): { n: number; ref: number[]; sum: number[] } {
  const pts = flat(d), n = pts.length, ref: number[] = [];
  for (let k = 0; k < Math.min(REF, n); k++) { const i = Math.floor((k * n) / Math.min(REF, n)); ref.push(i, pts[i].x, pts[i].y); }
  return { n, ref, sum: sumsOf(d) };
}

function legacyRestroke(n: PathNode, g: VStroke, doc: Doc | null): PathNode {
  const d = vstrokeOutline(g, styleById(doc, g.bstyle));
  const geom: VStroke = { pts: g.pts, size: g.size, ...(g.thin !== undefined ? { thin: g.thin } : {}), ...(g.taper ? { taper: g.taper } : {}), ...(g.closed ? { closed: true } : {}), ...(g.bstyle ? { bstyle: g.bstyle } : {}) };
  const out: PathNode = { ...n, d, rule: 'nonzero', live: undefined, ext: { ...(n.ext ?? {}), [VBRUSH]: { ...geom, ...refOf(d) } } };
  seen.set(out, geom);
  return out;
}

export function restroke<T extends BrushNode>(n: T, g: VStroke, doc?: Doc | null): T {
  if (n.kind === 'path') return legacyRestroke(n, g, doc ?? null) as T;
  const { thin: _t, taper: _p, closed: _c, bstyle: _b, ...rest } = n as StrokeNode;
  const out: StrokeNode = { ...rest, pts: g.pts, size: g.size, ...(g.thin !== undefined ? { thin: g.thin } : {}), ...(g.taper ? { taper: g.taper } : {}), ...(g.closed ? { closed: true } : {}), ...(g.bstyle ? { bstyle: g.bstyle } : {}) };
  if (n.ids && n.ids.length * 3 !== g.pts.length) delete out.ids;
  return out as T;
}

export function makeVStroke(g: VStroke, base: Omit<StrokeNode, 'kind' | 'pts' | 'size'>, doc?: Doc | null): BrushNode {
  if (strokeMode.node) return restroke<StrokeNode>({ ...base, kind: 'stroke', pts: [], size: g.size }, g);
  return legacyRestroke({ ...(base as Omit<PathNode, 'd' | 'rule' | 'kind'>), kind: 'path', d: [], rule: 'nonzero' }, g, doc ?? null);
}

const views = new WeakMap<PathNode, StrokeNode | null>();

export function brushIn(n: VNode | null | undefined): StrokeNode | null {
  if (!n) return null;
  if (n.kind === 'stroke') return n;
  if (n.kind !== 'path') return null;
  let v = views.get(n);
  if (v === undefined) { v = strokeFromLegacy(n); views.set(n, v); }
  return v;
}

export function brushOut(s: StrokeNode, doc: Doc | null, like?: VNode | null): BrushNode {
  if (like ? like.kind === 'stroke' : strokeMode.node) return s;
  const { kind: _k, pts: _p, size: _s, thin: _t, taper: _a, closed: _c, bstyle: _b, guide: _g, ids: _i, ...base } = s;
  return legacyRestroke({ ...base, kind: 'path', d: [], rule: 'nonzero' }, vstrokeOf(s) as VStroke, doc);
}

const STROKE_FIELDS = ['kind', 'pts', 'size', 'thin', 'taper', 'closed', 'bstyle', 'guide', 'ids'] as const;

function baseOf(n: StrokeNode): Omit<PathNode, 'kind' | 'd' | 'rule'> {
  const out: Record<string, unknown> = { ...n };
  for (const k of STROKE_FIELDS) delete out[k];
  return out as unknown as Omit<PathNode, 'kind' | 'd' | 'rule'>;
}

const outlines = new WeakMap<StrokeNode, { style: unknown; boil: number; path: PathNode }>();

export const strokeOutline = (n: VNode, doc: Doc | null): PathData => (n.kind === 'stroke' ? strokePath(n, doc).d : n.kind === 'path' && vstrokeOf(n) ? n.d : []);
export const makeStroke = (g: VStroke, base: Omit<StrokeNode, 'kind' | 'pts' | 'size'>): StrokeNode => restroke<StrokeNode>({ ...base, kind: 'stroke', pts: [], size: g.size }, g);

export function strokePath(n: StrokeNode, doc: Doc | null): PathNode {
  const hit = outlines.get(n), style = doc ? drawStyleById(doc, n.bstyle, n, 'brush') : hit?.style, boil = boilKey(style as BrushStyle | undefined);
  if (hit && hit.style === style && hit.boil === boil) return hit.path;
  const path: PathNode = { ...baseOf(n), kind: 'path', d: vstrokeOutline(n, style as Parameters<typeof vstrokeOutline>[1]), rule: 'nonzero' };
  outlines.set(n, { style, boil, path });
  return path;
}

const looks = new WeakMap<VNode, { style: unknown; boil: number; out: VNode | null }>();

/** The fill of one look of a stamp style: its own color or the item's, moved in hue and brightness, its opacity scaled. */
export function lookItem(p: StampLook, own: FillItem | undefined): FillItem {
  let c = p.color ? parseColor(p.color) : null;
  if (p.shift) {
    const from = c ?? (own?.paint.type === 'color' ? own.paint.color : null);
    if (from) { const v = toRgb(from), [h, s, b] = rgbToHsb(v.r, v.g, v.b), o = hsbToRgb((((h + p.shift[0]) % 360) + 360) % 360, s, Math.max(0, Math.min(100, b + p.shift[1]))); c = { kind: 'rgb', r: o.r, g: o.g, b: o.b }; }
  }
  const item: FillItem = own ? { ...own, ...(c ? { paint: { type: 'color', color: c } } : {}) } : { kind: 'fill', paint: c ? { type: 'color', color: c } : { type: 'none' }, opacity: 1, blend: 'normal', visible: true, effects: [] };
  return p.alpha !== undefined ? { ...item, opacity: item.opacity * p.alpha } : item;
}

export function coloredStamps(n: VNode, g: StrokeGeom, s: BrushStyle | undefined, base: Omit<PathNode, 'kind' | 'd' | 'rule'>): VNode | null {
  const parts = s ? styleKind(s.kind)?.parts?.(g, s) : null;
  if (!parts?.length) return null;
  const own = base.ap.items.find((i): i is FillItem => i.kind === 'fill' && i.visible);
  const children: PathNode[] = parts.map((p, i) => ({ id: `${n.id}~${i}`, kind: 'path', d: p.d, rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [lookItem(p, own)], effects: [] } }));
  const group: GroupNode = { id: n.id, kind: 'group', clip: false, children, opacity: base.opacity, blend: base.blend, ap: { items: [], effects: base.ap.effects }, ...(base.name ? { name: base.name } : {}), ...(base.mask ? { mask: base.mask } : {}) };
  return group;
}

export function strokeLook(n: VNode, doc: Doc | null): VNode | null {
  const g = vstrokeOf(n);
  if (!g?.bstyle) return null;
  const hit = looks.get(n), style = doc ? drawStyleById(doc, g.bstyle, n, 'brush') : (hit?.style as BrushStyle | undefined), boil = boilKey(style);
  if (hit && hit.style === style && hit.boil === boil) return hit.out;
  const base = n.kind === 'stroke' ? baseOf(n) : (n as Omit<PathNode, 'kind' | 'd' | 'rule'>);
  const out = coloredStamps(n, g, style, base);
  looks.set(n, { style, boil, out });
  return out;
}

export function centreLine(n: StrokeNode): PathData {
  const pts: Anchor[] = [];
  for (let k = 0, i = 0; k + 2 < n.pts.length; k += 3, i++) { const a = anchor(n.pts[k], n.pts[k + 1]); if (n.ids?.[i]) a.id = n.ids[i]; pts.push(a); }
  return pts.length ? [{ closed: !!n.closed, pts }] : [];
}

function nearestPressure(n: StrokeNode, p: Pt): number {
  let best = 1, bd = Infinity;
  for (let k = 0; k + 2 < n.pts.length; k += 3) { const d = (n.pts[k] - p.x) ** 2 + (n.pts[k + 1] - p.y) ** 2; if (d < bd) { bd = d; best = n.pts[k + 2]; } }
  return best;
}

export function withCentreLine(n: StrokeNode, d: PathData): StrokeNode {
  const flat = d.flatMap((sp) => sp.pts), same = flat.length * 3 === n.pts.length;
  const pts: number[] = [], ids: string[] = [];
  flat.forEach((a, i) => { pts.push(a.x, a.y, same ? n.pts[i * 3 + 2] : nearestPressure(n, a)); if (a.id) ids.push(a.id); });
  const out: StrokeNode = { ...n, pts };
  if (ids.length === flat.length) out.ids = ids; else delete out.ids;
  if (d.length === 1 && d[0].closed !== !!n.closed) { if (d[0].closed) out.closed = true; else delete out.closed; }
  return out;
}

export function withSamples(n: StrokeNode, at: Pt[]): StrokeNode {
  const pts = n.pts.slice();
  at.forEach((p, i) => { if (i * 3 + 1 < pts.length) { pts[i * 3] = p.x; pts[i * 3 + 1] = p.y; } });
  return { ...n, pts };
}

export function strokeFromLegacy(n: VNode): StrokeNode | null {
  const g = legacyStroke(n);
  if (!g || n.kind !== 'path') return null;
  const { kind: _k, d: _d, rule: _r, live: _l, guide: _g, ...rest } = n;
  const ext = { ...(n.ext ?? {}) };
  delete ext[VBRUSH];
  const base = { ...rest, ext: Object.keys(ext).length ? ext : undefined };
  if (!base.ext) delete base.ext;
  return restroke({ ...base, kind: 'stroke', pts: [], size: g.size }, g);
}

registerNodeKind<StrokeNode>({
  kind: 'stroke',
  label: (n) => (n.guide ? 'Gap Line' : 'Stroke'),
  asPath: strokePath,
  render: (n, doc) => strokeLook(n, doc) ?? strokePath(n, doc),
  transform: (n, m) => transformGeom(n, m),
  mapPoints: (n, f) => withSamples(n, Array.from({ length: Math.floor(n.pts.length / 3) }, (_, i) => f({ x: n.pts[i * 3], y: n.pts[i * 3 + 1] }))),
  drawn: (n, guides) => (n.guide ? (guides ? 0.35 : 0) : 1),
  editPath: centreLine,
  withEditPath: withCentreLine,
  points: (n) => Array.from({ length: Math.floor(n.pts.length / 3) }, (_, i) => ({ x: n.pts[i * 3], y: n.pts[i * 3 + 1] })),
  withPoints: withSamples,
  migrate: (n) => (strokeMode.node ? strokeFromLegacy(n) : null),
  toPath: (n, doc) => vstrokeToPath(n, 0.75, false, doc),
});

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
  const tl = Math.hypot(tx, ty);
  if (!prev || !next || tl === 0) return { ...a, ix: a.x - tx, iy: a.y - ty, ox: a.x + tx, oy: a.y + ty, smooth: true };
  const li = Math.hypot(a.x - prev.x, a.y - prev.y) * k * 2, lo = Math.hypot(next.x - a.x, next.y - a.y) * k * 2;
  return { ...a, ix: a.x - (tx / tl) * li, iy: a.y - (ty / tl) * li, ox: a.x + (tx / tl) * lo, oy: a.y + (ty / tl) * lo, smooth: true };
}

export function ringsToAnchors(rings: Ring[], tol: number): PathData | null {
  const out: PathData = [];
  for (const raw of rings) {
    let end = raw.length;
    while (end > 1 && Math.hypot(raw[end - 1][0] - raw[0][0], raw[end - 1][1] - raw[0][1]) < 1e-6) end--;
    const ring = end === raw.length ? raw : raw.slice(0, end);
    if (ring.length < 3) continue;
    const kept = simplify(ring, tol, true);
    while (kept.length > 3 && Math.hypot(kept[kept.length - 1][0] - kept[0][0], kept[kept.length - 1][1] - kept[0][1]) < 4 * tol) kept.pop();
    const pts = kept.map(([x, y]) => anchor(x, y));
    if (pts.length >= 3) out.push({ closed: true, pts: pts.map((_, i) => autoSmooth(pts, i)) });
  }
  return out.length ? out : null;
}

export const strokeToAnchors = (g: StrokeGeom, tol: number): PathData | null => ringsToAnchors(strokeRings(g), tol);

function styledOutline(g: StrokeGeom, s: BrushStyle, tol: number): PathData | null {
  const k = styleKind(s.kind);
  if (k?.stamps) { const d = k.stamps(g, s); return d.length ? d : null; }
  if (k?.outline) return ringsToAnchors(k.outline(g, s), tol);
  return null;
}

export function vstrokeToPath(n: VNode, tol: number, fresh = true, doc: Doc | null = null): VNode | null {
  const g = vstrokeOf(n);
  if (!g || (n.kind !== 'path' && n.kind !== 'stroke')) return null;
  const style = doc && g.bstyle ? styleById(doc, g.bstyle) : undefined;
  const base = n.kind === 'stroke' ? baseOf(n) : (({ d: _d, rule: _r, live: _l, kind: _k, ...rest }) => rest)(plainPath(n));
  const id = fresh ? newId('p') : n.id;
  const look = style ? coloredStamps(n, g, style, base) : null;
  if (look?.kind === 'group') return { ...look, id, children: look.children.map((c) => ({ ...c, id: newId('p') })) };
  const d = (style ? styledOutline(g, style, tol) : null) ?? strokeToAnchors(g, tol);
  return d ? { ...base, kind: 'path', id, d, rule: 'nonzero' } : null;
}
