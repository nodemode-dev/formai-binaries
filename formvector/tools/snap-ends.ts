// Where a drawn line starts or ends on another line: one Snap setting for every drawing tool, the place itself, and
// the small box that shows it. A Vector Brush stroke counts by its centre line, not by its outline. The Blob Brush has a
// setting of its own, off at first: it paints over the edges of its own shapes, and each of their points would pull at it.
import { segments } from '../engine/geometry';
import type { Doc, Engine, Pt, VNode } from '../engine';
import type { StrokeNode } from '../engine/types';
import { loadSettings, saveSettings } from '../extras/settings';
import { brushIn } from '../extras/vbrush/node';
import { SNAP_LEVELS, SNAP_REACH, type SnapLevel } from '../extras/vbrush/snap';
import type { OptionSpec, ToolContext } from './registry';

const KEY = 'formvector.drawSnap';
export const drawSnap = loadSettings(KEY, { level: 'low' as string, blob: 'off' as string });
const own = (e: Engine): 'level' | 'blob' => (e.tool === 'blob' ? 'blob' : 'level');

export function snapOption(e: Engine): OptionSpec {
  return { kind: 'select', label: 'Snap', choices: SNAP_LEVELS.map(([id, label]) => ({ id, label })), get: () => (drawSnap[own(e)] in SNAP_REACH ? drawSnap[own(e)] : 'low'), set: (v) => { drawSnap[own(e)] = v; saveSettings(KEY, drawSnap); e.emit('options', null); } };
}

export const snapReach = (ctx: ToolContext): number => (SNAP_REACH[drawSnap[own(ctx.engine)] as SnapLevel] ?? SNAP_REACH.low) / ctx.view().zoom;

interface Geo { box: [number, number, number, number]; spots: number[]; segs: Float64Array }
const geos = new WeakMap<VNode, Geo | null>();
const docs = new WeakMap<Doc, Geo[]>();

function strokeSegs(s: StrokeNode, out: number[]): void {
  const n = Math.floor(s.pts.length / 3), closed = !!s.closed && n > 2;
  const at = (i: number, k: number): number => s.pts[(closed ? (i + n) % n : Math.max(0, Math.min(n - 1, i))) * 3 + k];
  // the drawn centre line is a Catmull-Rom curve through the samples (smoothLine); these are the same curves as cubics
  for (let i = 0; i < (closed ? n : n - 1); i++) {
    for (let j = 0; j < 4; j++) for (let k = 0; k < 2; k++) {
      const a = at(i, k), b = at(i + 1, k);
      out.push(j === 0 ? a : j === 3 ? b : j === 1 ? a + (b - at(i - 1, k)) / 6 : b - (at(i + 2, k) - a) / 6);
    }
  }
}

function geoOf(n: VNode): Geo | null {
  const hit = geos.get(n);
  if (hit !== undefined) return hit;
  const spots: number[] = [], segs: number[] = [], s = brushIn(n);
  if (s) {
    if (!s.guide && s.pts.length >= 3) {
      if (!s.closed) spots.push(s.pts[0], s.pts[1], s.pts[s.pts.length - 3], s.pts[s.pts.length - 2]);
      strokeSegs(s, segs);
    }
  } else if (n.kind === 'path' && !n.guide) {
    for (const sp of n.d) {
      for (const a of sp.pts) spots.push(a.x, a.y);
      for (const g of segments(sp)) for (const q of g) segs.push(q.x, q.y);
    }
  }
  let geo: Geo | null = null;
  if (spots.length || segs.length) {
    const box: Geo['box'] = [Infinity, Infinity, -Infinity, -Infinity];
    for (const list of [spots, segs]) for (let i = 0; i < list.length; i += 2) {
      box[0] = Math.min(box[0], list[i]); box[1] = Math.min(box[1], list[i + 1]);
      box[2] = Math.max(box[2], list[i]); box[3] = Math.max(box[3], list[i + 1]);
    }
    geo = { box, spots, segs: Float64Array.from(segs) };
  }
  geos.set(n, geo);
  return geo;
}

function geosOf(doc: Doc): Geo[] {
  const hit = docs.get(doc);
  if (hit) return hit;
  const out: Geo[] = [];
  const visit = (n: VNode): void => {
    if (n.hidden || n.locked) return;
    if (n.kind === 'layer' || n.kind === 'group' || n.kind === 'compound') { n.children.forEach(visit); return; }
    const g = geoOf(n);
    if (g) out.push(g);
  };
  doc.layers.forEach(visit);
  docs.set(doc, out);
  return out;
}

function onSeg(s: Float64Array, o: number, p: Pt): Pt {
  const at = (t: number): Pt => {
    const u = 1 - t, a = u * u * u, b = 3 * u * u * t, c = 3 * u * t * t, d = t * t * t;
    return { x: a * s[o] + b * s[o + 2] + c * s[o + 4] + d * s[o + 6], y: a * s[o + 1] + b * s[o + 3] + c * s[o + 5] + d * s[o + 7] };
  };
  const dist = (t: number): number => { const q = at(t); return Math.hypot(q.x - p.x, q.y - p.y); };
  let bt = 0, bd = Infinity;
  for (let i = 0; i <= 12; i++) { const d = dist(i / 12); if (d < bd) { bd = d; bt = i / 12; } }
  let a = Math.max(0, bt - 1 / 12), b = Math.min(1, bt + 1 / 12);
  for (let k = 0; k < 24; k++) { const m = a + (b - a) / 3, n = b - (b - a) / 3; if (dist(m) < dist(n)) b = n; else a = m; }
  return at((a + b) / 2);
}

export function nearestEnd(doc: Doc, p: Pt, reach: number): Pt | null {
  if (reach <= 0) return null;
  const near = geosOf(doc).filter(({ box: b }) => p.x >= b[0] - reach && p.x <= b[2] + reach && p.y >= b[1] - reach && p.y <= b[3] + reach);
  let best: Pt | null = null, bd = reach;
  for (const { spots } of near) for (let i = 0; i < spots.length; i += 2) {
    const d = Math.hypot(spots[i] - p.x, spots[i + 1] - p.y);
    if (d <= bd) { bd = d; best = { x: spots[i], y: spots[i + 1] }; }
  }
  if (best) return best;
  for (const { segs: s } of near) for (let o = 0; o < s.length; o += 8) {
    if (Math.min(s[o], s[o + 2], s[o + 4], s[o + 6]) > p.x + bd || Math.max(s[o], s[o + 2], s[o + 4], s[o + 6]) < p.x - bd) continue;
    if (Math.min(s[o + 1], s[o + 3], s[o + 5], s[o + 7]) > p.y + bd || Math.max(s[o + 1], s[o + 3], s[o + 5], s[o + 7]) < p.y - bd) continue;
    const q = onSeg(s, o, p), d = Math.hypot(q.x - p.x, q.y - p.y);
    if (d <= bd) { bd = d; best = q; }
  }
  return best;
}

export function snapAt(ctx: ToolContext, p: Pt): { p: Pt; on: boolean } {
  const doc = ctx.engine.doc, q = doc ? nearestEnd(doc, p, snapReach(ctx)) : null;
  return q ? { p: q, on: true } : { p, on: false };
}

/** Where a line begun at `start` ends when let go at `p`: on its own start (with `close`), else on another line.
 *  `left` says the line has been farther from its start than the reach, so a short line is not pulled back onto it. */
export function snapLineEnd(ctx: ToolContext, start: Pt, p: Pt, left: boolean, close: boolean): { p: Pt; on: boolean; own: boolean } {
  if (!left) return { p, on: false, own: false };
  if (close && Math.hypot(p.x - start.x, p.y - start.y) <= snapReach(ctx) && snapReach(ctx) > 0) return { p: start, on: true, own: true };
  return { ...snapAt(ctx, p), own: false };
}

export function drawSnapMark(ctx: ToolContext, g: CanvasRenderingContext2D, at: Pt | null): void {
  if (!at || !snapReach(ctx)) return;
  const v = ctx.view(), s = v.toScreen(at), dpr = v.dpr || 1, px = (n: number): number => Math.round(n * dpr) / dpr;
  const line = Math.max(1, Math.round(dpr)) / dpr, r = px(3.5), x = px(s.x) - r, y = px(s.y) - r, w = 2 * r;
  const ring = (grow: number, color: string): void => { g.fillStyle = color; g.beginPath(); g.rect(x - grow, y - grow, w + 2 * grow, w + 2 * grow); g.rect(x - grow + line, y - grow + line, w + 2 * grow - 2 * line, w + 2 * grow - 2 * line); g.fill('evenodd'); };
  g.save();
  g.globalAlpha = 1;
  ring(line, '#ffffff');
  ring(0, '#1c1c1c');
  ring(-line, '#ffffff');
  g.restore();
}
