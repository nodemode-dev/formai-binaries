// Brush stroke actions ported from FormMorpheus 0.91.0 (engine/vector-xform.ts, engine/vector-shape-ops.ts,
// engine/vector-erase.ts) onto stroke nodes, and Convert to Stroke, the reverse of Convert to Path. Pure.
import { flattenSub } from '../../engine/geometry';
import { firstStroke } from '../../engine/paint';
import { allNodes, fill, newId, NONE, type Doc, type PathNode, type Pt, type StrokeNode, type VNode } from '../core';
import { finishStroke } from '../vbrush/outline';
import { brushIn, vstrokeOf } from '../vbrush/node';

const r2 = (v: number): number => Math.round(v * 100) / 100;
const count = (s: StrokeNode): number => Math.floor(s.pts.length / 3);
const sample = (s: StrokeNode, i: number): Pt => ({ x: s.pts[i * 3], y: s.pts[i * 3 + 1] });

export function smoothStroke(s: StrokeNode, amount: number): StrokeNode {
  if (s.pts.length < 9) return s;
  const raw: Array<[number, number, number]> = [];
  for (let i = 0; i + 2 < s.pts.length; i += 3) raw.push([s.pts[i], s.pts[i + 1], s.pts[i + 2]]);
  const win = Math.max(1, Math.round(amount * 3));
  const avg = raw.map((_, i) => {
    let x = 0, y = 0, p = 0, n = 0;
    for (let j = Math.max(0, i - win); j <= Math.min(raw.length - 1, i + win); j++) { x += raw[j][0]; y += raw[j][1]; p += raw[j][2]; n++; }
    return [x / n, y / n, p / n] as [number, number, number];
  });
  if (!s.closed) { avg[0] = raw[0]; avg[avg.length - 1] = raw[raw.length - 1]; }
  const done = finishStroke(avg.flat(), s.size, Math.max(0.5, s.size * 0.08 * amount), false);
  const out: StrokeNode = { ...s, pts: done.pts.map(r2) };
  delete out.ids;
  return out;
}

export const widthScaled = (s: StrokeNode, factor: number): StrokeNode => ({ ...s, size: Math.max(0.2, r2(s.size * factor)) });

function reversed(s: StrokeNode): number[] {
  const out: number[] = [];
  for (let i = count(s) - 1; i >= 0; i--) out.push(s.pts[i * 3], s.pts[i * 3 + 1], s.pts[i * 3 + 2]);
  return out;
}

export function weldStrokes(a: StrokeNode, b: StrokeNode): StrokeNode | null {
  const na = count(a), nb = count(b);
  if (na < 1 || nb < 1 || a.closed || b.closed) return null;
  const ends: Array<[boolean, boolean]> = [[false, false], [false, true], [true, false], [true, true]];
  let best = ends[0], bestD = Infinity;
  for (const e of ends) {
    const pa = sample(a, e[0] ? 0 : na - 1), pb = sample(b, e[1] ? nb - 1 : 0), d = Math.hypot(pa.x - pb.x, pa.y - pb.y);
    if (d < bestD) { bestD = d; best = e; }
  }
  const out: StrokeNode = { ...a, id: newId('p'), pts: [...(best[0] ? reversed(a) : a.pts), ...(best[1] ? reversed(b) : b.pts)] };
  delete out.ids;
  return out;
}

export function splitStroke(s: StrokeNode, at: number): [StrokeNode, StrokeNode] | null {
  const n = count(s);
  if (s.closed || at <= 0 || at >= n - 1) return null;
  const part = (pts: number[], ids: string[] | undefined): StrokeNode => { const o: StrokeNode = { ...s, id: newId('p'), pts }; if (ids) o.ids = ids; else delete o.ids; return o; };
  return [part(s.pts.slice(0, (at + 1) * 3), s.ids?.slice(0, at + 1)), part(s.pts.slice(at * 3), s.ids?.slice(at))];
}

export function pathToStroke(n: PathNode, tol = 0.5): StrokeNode | null {
  const sub = n.d.find((sp) => sp.pts.length >= 2);
  if (!sub) return null;
  const line = flattenSub(sub, tol);
  if (line.length < 2) return null;
  const st = firstStroke(n.ap);
  const width = st && st.paint.type !== 'none' ? st.width : 2;
  const paint = st && st.paint.type !== 'none' ? st.paint : n.ap.items.find((i) => i.kind === 'fill' && i.paint.type !== 'none')?.paint ?? NONE;
  const pts: number[] = [], step = Math.max(1, width * 0.5);
  const ring = sub.closed && line.length > 2 && Math.hypot(line[0].x - line[line.length - 1].x, line[0].y - line[line.length - 1].y) > 1e-6 ? [...line, line[0]] : line;
  ring.forEach((p, i) => {
    if (i) { const q = ring[i - 1], k = Math.floor(Math.hypot(p.x - q.x, p.y - q.y) / step); for (let j = 1; j < k; j++) pts.push(r2(q.x + ((p.x - q.x) * j) / k), r2(q.y + ((p.y - q.y) * j) / k), 1); }
    pts.push(r2(p.x), r2(p.y), 1);
  });
  if (sub.closed && pts.length > 6) pts.splice(-3, 3);
  const { kind: _k, d: _d, rule: _r, live: _l, guide: _g, ...base } = n;
  return { ...base, kind: 'stroke', pts, size: Math.max(0.2, width), thin: 0, ...(sub.closed ? { closed: true } : {}), ap: { items: [fill(paint)], effects: [] } };
}

/** The two ends of every open line: brush strokes, and the open parts of paths with a stroke. `len` is the line's length. */
export function lineEnds(doc: Doc): Array<{ p: Pt; id: string; len: number }> {
  const out: Array<{ p: Pt; id: string; len: number }> = [];
  const add = (id: string, pts: Pt[]): void => {
    const len = pts.reduce((sum, p, i) => (i ? sum + Math.hypot(p.x - pts[i - 1].x, p.y - pts[i - 1].y) : 0), 0);
    out.push({ p: pts[0], id, len }, { p: pts[pts.length - 1], id, len });
  };
  for (const node of allNodes(doc)) {
    const n = brushIn(node);
    if (node.hidden) continue;
    if (n) { if (!n.closed && !n.guide && n.pts.length >= 6) add(n.id, Array.from({ length: count(n) }, (_, i) => sample(n, i))); continue; }
    if (!isPlainPath(node) || !node.ap.items.some((i) => i.kind === 'stroke' && i.visible && i.paint.type !== 'none')) continue;
    node.d.forEach((sub, k) => { if (!sub.closed && sub.pts.length > 1) add(`${node.id}:${k}`, sub.pts); });
  }
  return out;
}

function toSegment(a: Pt, b: Pt, p: Pt): number {
  const dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
  const t = l2 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy);
}

export function gapLine(doc: Doc, a: Pt, b: Pt, reach: number): [Pt, Pt] | null {
  const near = lineEnds(doc).filter((e) => toSegment(a, b, e.p) <= reach);
  let best: [number, number] | null = null, bestD = Infinity;
  for (let i = 0; i < near.length; i++) for (let j = i + 1; j < near.length; j++) {
    const d = Math.hypot(near[i].p.x - near[j].p.x, near[i].p.y - near[j].p.y);
    // a line's own two ends are an opening only where the line goes round
    if (d < 0.5 || (near[i].id === near[j].id && near[i].len < 2 * d)) continue;
    if (d < bestD) { bestD = d; best = [i, j]; }
  }
  return best ? [near[best[0]].p, near[best[1]].p] : null;
}

export function makeGap(a: Pt, b: Pt, size: number): StrokeNode {
  return { id: newId('p'), kind: 'stroke', pts: [r2(a.x), r2(a.y), 1, r2(b.x), r2(b.y), 1], size: Math.max(1, size), thin: 0, guide: true, opacity: 1, blend: 'normal', ap: { items: [fill({ type: 'color', color: { kind: 'rgb', r: 0, g: 0, b: 0 } })], effects: [] } };
}

export function strokesIn(doc: Doc, ids: Iterable<string>): Array<{ node: VNode; s: StrokeNode }> {
  const want = new Set(ids), out: Array<{ node: VNode; s: StrokeNode }> = [];
  for (const node of allNodes(doc)) { if (!want.has(node.id)) continue; const s = brushIn(node); if (s) out.push({ node, s }); }
  return out;
}
export const isPlainPath = (n: VNode | null | undefined): n is PathNode => !!n && n.kind === 'path' && !n.guide && !vstrokeOf(n);
