// FormMorpheus 0.91.0's snap for brush line ends (engine/vector-snap.ts) on library nodes: an end that comes within
// the reach of a path point or another line end joins it; failing that, it joins the nearest line. Pure.
import { nearestOnPath } from '../../engine/geometry';
import { allNodes, type Doc, type Pt } from '../core';
import { brushIn } from './node';

export type SnapLevel = 'off' | 'low' | 'medium' | 'high';
export const SNAP_LEVELS: ReadonlyArray<readonly [SnapLevel, string]> = [['off', 'Off'], ['low', 'Low'], ['medium', 'Medium'], ['high', 'High']];
export const SNAP_REACH: Record<SnapLevel, number> = { off: 0, low: 6, medium: 12, high: 20 };

function nearestOnPolyline(pts: number[], closed: boolean, at: Pt): { d: number; pt: Pt } | null {
  const n = Math.floor(pts.length / 3);
  if (n < 2) return null;
  let best: { d: number; pt: Pt } | null = null;
  for (let i = 0; i < (closed ? n : n - 1); i++) {
    const j = (i + 1) % n, ax = pts[i * 3], ay = pts[i * 3 + 1], dx = pts[j * 3] - ax, dy = pts[j * 3 + 1] - ay, l2 = dx * dx + dy * dy;
    const u = l2 ? Math.max(0, Math.min(1, ((at.x - ax) * dx + (at.y - ay) * dy) / l2)) : 0;
    const x = ax + u * dx, y = ay + u * dy, d = Math.hypot(x - at.x, y - at.y);
    if (!best || d < best.d) best = { d, pt: { x, y } };
  }
  return best;
}

export function snapEnd(doc: Doc, at: Pt, reach: number): Pt | null {
  if (reach <= 0) return null;
  let point: Pt | null = null, pd = reach, line: Pt | null = null, ld = reach;
  const consider = (x: number, y: number): void => { const d = Math.hypot(x - at.x, y - at.y); if (d < pd) { pd = d; point = { x, y }; } };
  for (const node of allNodes(doc)) {
    if (node.hidden || node.locked) continue;
    const n = brushIn(node) ?? node;
    if (n.kind === 'stroke' && n.pts.length >= 3) {
      consider(n.pts[0], n.pts[1]); consider(n.pts[n.pts.length - 3], n.pts[n.pts.length - 2]);
      const r = nearestOnPolyline(n.pts, !!n.closed, at);
      if (r && r.d < ld) { ld = r.d; line = r.pt; }
    } else if (n.kind === 'path' && !n.guide) {
      for (const sp of n.d) for (const a of sp.pts) consider(a.x, a.y);
      const r = nearestOnPath(n.d, at);
      if (r && r.d < ld) { ld = r.d; line = r.pt; }
    }
  }
  if (point && (!line || pd <= ld + reach * 0.5)) return point;
  return line;
}

export function snapEnds(doc: Doc, pts: number[], reach: number): number[] {
  if (reach <= 0 || pts.length < 6) return pts;
  const out = pts.slice(), last = out.length - 3;
  const a = snapEnd(doc, { x: out[0], y: out[1] }, reach), b = snapEnd(doc, { x: out[last], y: out[last + 1] }, reach);
  if (a) { out[0] = a.x; out[1] = a.y; }
  if (b) { out[last] = b.x; out[last + 1] = b.y; }
  return out;
}
