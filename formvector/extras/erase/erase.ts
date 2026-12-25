// FormMorpheus 0.91.0's eraser for brush strokes (engine/vector-erase.ts cutStroke) on stroke nodes: a stroke loses
// the stretch under the eraser and the rest stays as separate strokes. Paths and fills are cut by the library's own
// eraseRegion. Pure.
import { newId, type Pt, type Rect, type StrokeNode } from '../core';
import { finishStroke, smoothLine } from '../vbrush/outline';

export type EraseMode = 'all' | 'lines' | 'fills' | 'picked' | 'whole';
export const ERASE_MODES: ReadonlyArray<readonly [EraseMode, string]> = [['all', 'Cut Everything'], ['lines', 'Cut Lines'], ['fills', 'Cut Fills'], ['picked', 'Cut Picked'], ['whole', 'Whole Lines']];

interface Box { x0: number; y0: number; x1: number; y1: number }
function boxOf(xy: number[], step: number, pad: number): Box {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (let i = 0; i + 1 < xy.length; i += step) { x0 = Math.min(x0, xy[i]); y0 = Math.min(y0, xy[i + 1]); x1 = Math.max(x1, xy[i]); y1 = Math.max(y1, xy[i + 1]); }
  return { x0: x0 - pad, y0: y0 - pad, x1: x1 + pad, y1: y1 + pad };
}
const meets = (a: Box, b: Box): boolean => a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1;

export function toTrail(trail: Pt[], x: number, y: number): number {
  if (trail.length < 2) return trail.length ? Math.hypot(x - trail[0].x, y - trail[0].y) : Infinity;
  let best = Infinity;
  for (let i = 0; i + 1 < trail.length; i++) {
    const a = trail[i], dx = trail[i + 1].x - a.x, dy = trail[i + 1].y - a.y, l2 = dx * dx + dy * dy;
    const u = l2 ? Math.max(0, Math.min(1, ((x - a.x) * dx + (y - a.y) * dy) / l2)) : 0;
    best = Math.min(best, Math.hypot(x - a.x - u * dx, y - a.y - u * dy));
  }
  return best;
}

const lengthOf = (pts: number[]): number => { let l = 0; for (let i = 3; i < pts.length; i += 3) l += Math.hypot(pts[i] - pts[i - 3], pts[i + 1] - pts[i - 2]); return l; };

/** A stroke under an eraser that is still moving: `touch` takes the next stretch of the trail and tells whether it took
 *  anything, `within` does so for a rectangle, `left` gives what is left (null while untouched). Parts that did not
 *  change stay the same objects. */
export interface StrokeCut { touch(a: Pt, b: Pt): boolean; within(r: Rect): boolean; left(): StrokeNode[] | null }

type Sample = [number, number, number];
/** The drawn centre line, close enough together that an eraser of this reach cannot slip through between two samples. */
function denseLine(s: StrokeNode, reach: number, closed: boolean): Sample[] {
  const raw: Sample[] = [];
  for (let i = 0; i + 2 < s.pts.length; i += 3) raw.push([s.pts[i], s.pts[i + 1], s.pts[i + 2]]);
  if (raw.length < 2) return raw;
  return smoothLine(raw, Math.max(0.5, s.size * 0.15), closed).flatMap((q, i, all) => {
    const p = all[i - 1], n = p ? Math.min(200, Math.ceil(Math.hypot(q[0] - p[0], q[1] - p[1]) / Math.max(0.5, reach))) : 1;
    return n < 2 ? [q] : Array.from({ length: n }, (_, k): Sample => { const u = (k + 1) / n; return [p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u, p[2] + (q[2] - p[2]) * u]; });
  });
}

export function strokeCut(s: StrokeNode, radius: number, whole = false): StrokeCut | null {
  if (s.pts.length < 3) return null;
  const box = boxOf(s.pts, 3, s.size), reach = radius + s.size * 0.5, closed = !!s.closed && s.pts.length > 8;
  let dense: Sample[] | null = null, gone: boolean[] = [], some = false;
  let parts = new Map<string, StrokeNode | null>();
  const take = (hit: (q: Sample) => boolean): boolean => {
    if (!dense) { dense = denseLine(s, reach, closed); gone = dense.map(() => false); }
    let took = false;
    for (let i = 0; i < dense.length; i++) if (!gone[i] && hit(dense[i])) { gone[i] = true; took = true; }
    some ||= took;
    return took;
  };
  return {
    touch(a, b) {
      if ((whole && some) || !meets(box, boxOf([a.x, a.y, b.x, b.y], 2, radius))) return false;
      const seg = [a, b];
      return take(([x, y]) => toTrail(seg, x, y) <= reach);
    },
    within: (r) => take(([x, y]) => x >= r.x - reach && x <= r.x + r.w + reach && y >= r.y - reach && y <= r.y + r.h + reach),
    left() {
      if (!some || !dense) return null;
      if (whole) return [];
      const r = leftOf(s, dense, gone, closed, parts);
      parts = r.parts;
      return r.out;
    },
  };
}

function cutBy(s: StrokeNode, trail: Pt[], radius: number, whole: boolean): StrokeNode[] | null {
  const cut = trail.length ? strokeCut(s, radius, whole) : null;
  if (cut) trail.forEach((p, i) => cut.touch(trail[Math.max(0, i - 1)], p));
  return cut?.left() ?? null;
}

export const strokeTouched = (s: StrokeNode, trail: Pt[], radius: number): boolean => !!cutBy(s, trail, radius, true);
export const cutStroke = (s: StrokeNode, trail: Pt[], radius: number): StrokeNode[] | null => cutBy(s, trail, radius, false);

type Parts = Map<string, StrokeNode | null>;
function leftOf(s: StrokeNode, dense: Array<[number, number, number]>, gone: boolean[], closed: boolean, had: Parts): { out: StrokeNode[]; parts: Parts } {
  const parts: Parts = new Map();
  let order = dense.map((_, i) => i);
  if (closed) { const k = gone.indexOf(true); order = [...order.slice(k), ...order.slice(0, k)]; }
  const runs: number[][] = [];
  let cur: number[] = [];
  for (const i of order) { if (gone[i]) { if (cur.length) runs.push(cur); cur = []; } else cur.push(i); }
  if (cur.length) runs.push(cur);
  const whole = lengthOf(dense.flat()), out: StrokeNode[] = [];
  for (const run of runs) {
    if (run.length < 2) continue;
    const key = `${run[0]},${run.length}`, same = had.get(key);
    if (same !== undefined) { parts.set(key, same); if (same) out.push(same); continue; }
    parts.set(key, null);
    const pts = run.flatMap((i) => dense[i]), len = lengthOf(pts);
    if (len < s.size * 0.5) continue;
    const kept = finishStroke(pts, s.size, Math.max(0.3, s.size * 0.04), false).pts;
    const scale = len > 0 ? whole / len : 1;
    const t0 = !closed && run[0] === 0 && s.taper ? Math.min(0.5, s.taper[0] * scale) : 0;
    const t1 = !closed && run[run.length - 1] === dense.length - 1 && s.taper ? Math.min(0.5, s.taper[1] * scale) : 0;
    const { closed: _c, taper: _t, ids: _i, ...rest } = s;
    const part: StrokeNode = { ...rest, id: newId('p'), pts: kept.map((v) => Math.round(v * 100) / 100), ...(t0 || t1 ? { taper: [t0, t1] as [number, number] } : {}) };
    parts.set(key, part);
    out.push(part);
  }
  return { out, parts };
}
