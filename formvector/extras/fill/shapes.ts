// Which fill belongs to which line, told from where they lie: a fill whose edge runs along one line of its layer or
// group is that line's fill, so the Selection tool picks the two together and a color goes to the right one of them.
// Told anew each time, so copies, pasted drawings and movies from before this pair up too.
import { visualBounds } from '../../engine/bounds';
import { parentOf } from '../../engine/doc';
import { flattenSub, pointInPolygon, signedArea } from '../../engine/geometry';
import { registerShapeParts } from '../../engine/shape-parts';
import { childrenOf, findNode, type Doc, type PathData, type PathNode, type Pt, type Rect, type VNode } from '../core';
import { isPlainPath } from '../strokes/ops';
import { brushIn } from '../vbrush/node';

const AREA = 'formvector.area', SAMPLES = 96;
/** How much of a fill's edge one line has to cover to be its outline, and to be one of the lines around it. */
const WHOLE = 0.8, PART = 0.03;

/** Marks a fill made inside lines, so that a plain shape drawn under a line of the same outline is not taken for one. */
export const asArea = (n: PathNode): PathNode => ({ ...n, ext: { ...(n.ext ?? {}), [AREA]: 1 } });

const INK = 'formvector.ink';
/** Marks the outline of a drawn line, which is a filled shape: what the Blob Brush paints, and a brush line drawn as a path. */
export const asInk = <T extends VNode>(n: T): T => ({ ...n, ext: { ...(n.ext ?? {}), [INK]: 1 } });
/** Whether a shape is a drawn line's outline. Those of the Blob Brush had only their name to tell them before 0.9.0. */
export const isInk = (n: VNode): boolean => n.kind === 'path' && !n.guide && (!!n.ext?.[INK] || /^Blob$/.test(n.name ?? '')) && !brushIn(n) && paints(n, 'fill') && !paints(n, 'stroke');

interface Line { runs: Array<{ pts: Pt[]; half: number }>; box: Rect; brush: boolean; ink: boolean }
interface Edge { at: Pt[]; box: Rect; area: number; reach: number }

function boxOf(pts: readonly Pt[]): Rect {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const p of pts) { x0 = Math.min(x0, p.x); y0 = Math.min(y0, p.y); x1 = Math.max(x1, p.x); y1 = Math.max(y1, p.y); }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}
const paints = (n: VNode, kind: 'fill' | 'stroke'): boolean => n.ap.items.some((i) => i.kind === kind && i.visible && i.paint.type !== 'none');
const usable = (n: VNode): boolean => !n.hidden && !n.locked;

const lines = new WeakMap<object, { width: number; line: Line }>();

/** The line an object draws: a brush stroke's centre, a path with a stroke, or the outline of a drawn line. */
function lineOf(n: VNode): Line | null {
  const s = brushIn(n), ink = isInk(n);
  if (s ? s.guide || s.pts.length < 6 : !isPlainPath(n) || !(ink || paints(n, 'stroke'))) return null;
  const key: object = s ? s.pts : (n as PathNode).d, width = ink ? 0 : s ? s.size : Math.max(...n.ap.items.map((i) => (i.kind === 'stroke' && i.visible ? i.width : 0)));
  const hit = lines.get(key);
  if (hit?.width === width) return hit.line;
  const runs = s ? [Array.from({ length: Math.floor(s.pts.length / 3) }, (_, i): Pt => ({ x: s.pts[i * 3], y: s.pts[i * 3 + 1] }))] : (n as PathNode).d.map((sub) => flattenSub(sub, 0.5));
  if (s?.closed) runs[0].push(runs[0][0]);
  if (!s) (n as PathNode).d.forEach((sub, i) => { if (sub.closed && runs[i].length) runs[i].push(runs[i][0]); });
  const line: Line = { runs: runs.filter((r) => r.length > 1).map((pts) => ({ pts, half: width / 2 })), box: boxOf(runs.flat()), brush: !!s, ink };
  lines.set(key, { width, line });
  return line;
}

const edges = new WeakMap<PathData, Edge>();

/** The outer edge of an area as points at equal steps. */
export function edgeOf(d: PathData): Edge {
  const hit = edges.get(d);
  if (hit) return hit;
  let ring: Pt[] = [], area = 0;
  for (const sub of d) { const r = flattenSub(sub, 0.5), a = r.length > 2 ? Math.abs(signedArea(r)) : 0; if (a > area) { area = a; ring = r; } }
  const at: Pt[] = [], loop = ring.length ? [...ring, ring[0]] : [];
  let len = 0;
  for (let i = 1; i < loop.length; i++) len += Math.hypot(loop[i].x - loop[i - 1].x, loop[i].y - loop[i - 1].y);
  for (let i = 1, gone = 0, step = len / SAMPLES; i < loop.length && step > 0; i++) {
    const a = loop[i - 1], b = loop[i], l = Math.hypot(b.x - a.x, b.y - a.y);
    while (l > 0 && at.length < SAMPLES && at.length * step <= gone + l) { const t = (at.length * step - gone) / l; at.push({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }); }
    gone += l;
  }
  const box = boxOf(ring), out: Edge = { at, box, area, reach: Math.max(4, 0.015 * Math.max(box.w, box.h)) };
  edges.set(d, out);
  return out;
}

/** How far `p` is from the line's ink, 0 on it. */
function off(l: Line, p: Pt): number {
  if (l.ink && l.runs.reduce((w, { pts }) => w + pointInPolygon(p, pts), 0) !== 0) return 0;
  let best = Infinity;
  for (const { pts, half } of l.runs) for (let i = 1; i < pts.length; i++) {
    const a = pts[i - 1], dx = pts[i].x - a.x, dy = pts[i].y - a.y, l2 = dx * dx + dy * dy;
    const t = l2 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
    best = Math.min(best, Math.max(0, Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy) - half));
  }
  return best;
}

const shares = new WeakMap<Edge, WeakMap<Line, number>>();
/** The part of the edge that lies on the line. */
export function shareOf(e: Edge, l: Line): number {
  let m = shares.get(e);
  if (!m) { m = new WeakMap(); shares.set(e, m); }
  let v = m.get(l);
  if (v === undefined) { v = e.at.length ? e.at.filter((p) => off(l, p) <= e.reach).length / e.at.length : 0; m.set(l, v); }
  return v;
}
const holds = (l: Rect, e: Edge): boolean => { const r = e.reach + 0.2 * Math.max(e.box.w, e.box.h); return e.box.x >= l.x - r && e.box.y >= l.y - r && e.box.x + e.box.w <= l.x + l.w + r && e.box.y + e.box.h <= l.y + l.h + r; };
const meets = (l: Rect, e: Edge): boolean => e.box.x <= l.x + l.w + e.reach && l.x <= e.box.x + e.box.w + e.reach && e.box.y <= l.y + l.h + e.reach && l.y <= e.box.y + e.box.h + e.reach;

/** The one line of `among` that an edge runs along. */
export function outlineOf(d: PathData, among: readonly VNode[], tagged = true): VNode | null {
  const e = edgeOf(d);
  let best: VNode | null = null, most = WHOLE;
  for (const n of among) {
    const l = usable(n) ? lineOf(n) : null;
    if (!l || (!tagged && !l.brush) || !holds(l.box, e)) continue;
    const v = shareOf(e, l);
    if (v >= most) { most = v; best = n; }
  }
  return best;
}

/** The path that takes a new fill as its own: one plain line that runs all round the area, with nothing drawn under it
 *  there that its fill would cover. Line and fill are one object then. */
export function ownerOf(doc: Doc, layer: VNode, d: PathData): PathNode | null {
  const among = childrenOf(layer) ?? [], n = d.length === 1 ? outlineOf(d, among) : null, e = edgeOf(d);
  if (!n || !isPlainPath(n) || n.d.length !== 1 || n.live || paints(n, 'fill')) return null;
  const inside = Math.abs(signedArea(flattenSub(n.d[0], 0.5)));
  if (!(inside > 0.7 * e.area && inside < 1.4 * e.area)) return null;
  const over = (b: Rect): boolean => b.w >= 0 && b.h >= 0 && b.x < e.box.x + e.box.w && e.box.x < b.x + b.w && b.y < e.box.y + e.box.h && e.box.y < b.y + b.h;
  return among.slice(0, among.indexOf(n)).some((x) => !x.hidden && over(visualBounds(doc, x))) ? null : n;
}

const isFill = (n: VNode): n is PathNode => isPlainPath(n) && !brushIn(n) && !isInk(n) && usable(n) && paints(n, 'fill') && !paints(n, 'stroke');
const siblings = (doc: Doc, id: string): readonly VNode[] => { const p = parentOf(doc, id); return (p && childrenOf(p)) ?? []; };
const lineFor = (n: PathNode, among: readonly VNode[]): VNode | null => outlineOf(n.d, among, !!n.ext?.[AREA]);

function whole(doc: Doc, ids: readonly string[]): string[] {
  const out = new Set(ids);
  for (const id of ids) {
    const n = findNode(doc, id);
    if (!n || (n.kind !== 'path' && n.kind !== 'stroke')) continue;
    const among = siblings(doc, id), line = isFill(n) ? lineFor(n, among) : lineOf(n) ? n : null, l = line && lineOf(line);
    if (!line || !l) continue;
    out.add(line.id);
    for (const f of among) if (isFill(f) && holds(l.box, edgeOf(f.d)) && lineFor(f, among) === line) out.add(f.id);
  }
  return [...out];
}

function pairs(doc: Doc, ids: readonly string[]): Array<{ line: string; fill: string }> {
  if (ids.length < 2) return [];
  const set = new Set(ids), out: Array<{ line: string; fill: string }> = [];
  for (const id of ids) {
    const n = findNode(doc, id), line = n && isFill(n) ? lineFor(n, siblings(doc, id)) : null;
    if (line && set.has(line.id)) out.push({ line: line.id, fill: id });
  }
  return out;
}

function around(doc: Doc, id: string): string[] {
  const n = findNode(doc, id);
  if (!n) return [id];
  const among = siblings(doc, id), all = among.flatMap((x) => { const l = usable(x) ? lineOf(x) : null; return l ? [{ x, l }] : []; }), own = lineOf(n);
  const bounds = (f: PathNode): string[] => {
    const e = edgeOf(f.d), near = all.filter(({ l }) => (l.brush || !!f.ext?.[AREA]) && meets(l.box, e)), count = new Map<string, number>();
    for (const p of e.at) {
      let best = '', d = e.reach;
      for (const { x, l } of near) { const v = off(l, p); if (v < d || (v === d && !best)) { d = v; best = x.id; } }
      if (best) count.set(best, (count.get(best) ?? 0) + 1);
    }
    return [...count].filter(([, c]) => c >= PART * e.at.length).map(([x]) => x);
  };
  const fills = isFill(n) ? [n] : own ? among.filter((f): f is PathNode => isFill(f) && meets(own.box, edgeOf(f.d)) && bounds(f).includes(id)) : [];
  return [...new Set([id, ...fills.flatMap((f) => [f.id, ...bounds(f)])])];
}

registerShapeParts({ whole, pairs, around });
