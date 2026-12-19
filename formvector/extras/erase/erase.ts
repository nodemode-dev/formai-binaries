// FormMorpheus 0.91.0's eraser for brush strokes (engine/vector-erase.ts cutStroke) on stroke nodes: a stroke loses
// the stretch under the eraser and the rest stays as separate strokes. Paths and fills are cut by the library's own
// eraseRegion. Pure.
import { newId, type Pt, type StrokeNode } from '../core';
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

export function strokeTouched(s: StrokeNode, trail: Pt[], radius: number): boolean {
  if (!meets(boxOf(s.pts, 3, s.size), boxOf(trail.flatMap((p) => [p.x, p.y]), 2, radius))) return false;
  for (let i = 0; i + 2 < s.pts.length; i += 3) if (toTrail(trail, s.pts[i], s.pts[i + 1]) <= radius + s.size * 0.5) return true;
  return false;
}

export function cutStroke(s: StrokeNode, trail: Pt[], radius: number): StrokeNode[] | null {
  const raw: Array<[number, number, number]> = [];
  for (let i = 0; i + 2 < s.pts.length; i += 3) raw.push([s.pts[i], s.pts[i + 1], s.pts[i + 2]]);
  if (!raw.length || !trail.length || !meets(boxOf(s.pts, 3, s.size), boxOf(trail.flatMap((p) => [p.x, p.y]), 2, radius))) return null;
  const closed = !!s.closed && raw.length > 2;
  const dense = raw.length > 1 ? smoothLine(raw, Math.max(0.5, s.size * 0.15), closed) : raw;
  const gone = dense.map(([x, y]) => toTrail(trail, x, y) <= radius + s.size * 0.5);
  if (!gone.some(Boolean)) return null;
  if (gone.every(Boolean)) return [];
  let order = dense.map((_, i) => i);
  if (closed) { const k = gone.indexOf(true); order = [...order.slice(k), ...order.slice(0, k)]; }
  const runs: number[][] = [];
  let cur: number[] = [];
  for (const i of order) { if (gone[i]) { if (cur.length) runs.push(cur); cur = []; } else cur.push(i); }
  if (cur.length) runs.push(cur);
  const whole = lengthOf(dense.flat()), out: StrokeNode[] = [];
  for (const run of runs) {
    if (run.length < 2) continue;
    const pts = run.flatMap((i) => dense[i]), len = lengthOf(pts);
    if (len < s.size * 0.5) continue;
    const kept = finishStroke(pts, s.size, Math.max(0.3, s.size * 0.04), false).pts;
    const scale = len > 0 ? whole / len : 1;
    const t0 = !closed && run[0] === 0 && s.taper ? Math.min(0.5, s.taper[0] * scale) : 0;
    const t1 = !closed && run[run.length - 1] === dense.length - 1 && s.taper ? Math.min(0.5, s.taper[1] * scale) : 0;
    const { closed: _c, taper: _t, ids: _i, ...rest } = s;
    out.push({ ...rest, id: newId('p'), pts: kept.map((v) => Math.round(v * 100) / 100), ...(t0 || t1 ? { taper: [t0, t1] as [number, number] } : {}) });
  }
  return out;
}
