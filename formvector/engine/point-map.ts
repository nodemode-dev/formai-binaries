import { allNodes } from './doc';
import type { Doc, VNode } from './types';

export interface PointRef { node: string; id: string; w: number }
export interface AddedPoint { node: string; id: string; from: PointRef[] }
export interface DroppedPoint { node: string; id: string; to: PointRef[] }
export interface PointMap { added: AddedPoint[]; dropped: DroppedPoint[] }

interface Pt { node: string; id: string; x: number; y: number }
interface Ring { node: string; closed: boolean; pts: Pt[] }
interface Box { x0: number; y0: number; x1: number; y1: number }

function ringsOf(n: VNode): Ring[] | null {
  if (n.kind === 'path') {
    return n.d.map((sp) => ({ node: n.id, closed: sp.closed, pts: sp.pts.filter((a) => a.id).map((a) => ({ node: n.id, id: a.id as string, x: a.x, y: a.y })) }));
  }
  if (n.kind === 'stroke') {
    const pts: Pt[] = [];
    for (let k = 0, i = 0; k + 2 < n.pts.length; k += 3, i++) { const id = n.ids?.[i]; if (id) pts.push({ node: n.id, id, x: n.pts[k], y: n.pts[k + 1] }); }
    return [{ node: n.id, closed: !!n.closed, pts }];
  }
  return null;
}

function boxOf(rings: Ring[]): Box {
  const b = { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity };
  for (const r of rings) for (const p of r.pts) { b.x0 = Math.min(b.x0, p.x); b.y0 = Math.min(b.y0, p.y); b.x1 = Math.max(b.x1, p.x); b.y1 = Math.max(b.y1, p.y); }
  return b;
}

const near = (a: Box, b: Box): boolean => {
  const pad = Math.max(1, (a.x1 - a.x0 + a.y1 - a.y0 + b.x1 - b.x0 + b.y1 - b.y0) * 0.05);
  return a.x0 <= b.x1 + pad && b.x0 <= a.x1 + pad && a.y0 <= b.y1 + pad && b.y0 <= a.y1 + pad;
};

const round = (w: number): number => Math.round(w * 1e4) / 1e4;

function pair(a: Pt, b: Pt, t: number): PointRef[] {
  const u = round(t);
  if (u <= 0 || a.id === b.id) return [{ node: a.node, id: a.id, w: 1 }];
  if (u >= 1) return [{ node: b.node, id: b.id, w: 1 }];
  return [{ node: a.node, id: a.id, w: round(1 - u) }, { node: b.node, id: b.id, w: u }];
}

function project(p: { x: number; y: number }, rings: Ring[]): PointRef[] {
  let best: PointRef[] = [], bd = Infinity;
  for (const r of rings) {
    const n = r.pts.length;
    if (n === 1) {
      const d = (r.pts[0].x - p.x) ** 2 + (r.pts[0].y - p.y) ** 2;
      if (d < bd) { bd = d; best = [{ node: r.node, id: r.pts[0].id, w: 1 }]; }
      continue;
    }
    for (let i = 0; i < (r.closed ? n : n - 1); i++) {
      const a = r.pts[i], b = r.pts[(i + 1) % n], dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
      const t = l2 > 0 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
      const d = (a.x + dx * t - p.x) ** 2 + (a.y + dy * t - p.y) ** 2;
      if (d < bd) { bd = d; best = pair(a, b, t); }
    }
  }
  return best;
}

function exact(p: Pt, rings: Ring[]): PointRef[] | null {
  for (const r of rings) for (const q of r.pts) if (Math.abs(q.x - p.x) < 1e-6 && Math.abs(q.y - p.y) < 1e-6) return [{ node: q.node, id: q.id, w: 1 }];
  return null;
}

const len = (a: Pt, b: Pt): number => Math.hypot(b.x - a.x, b.y - a.y);

interface Slot { ring: Ring; at: number }

/** Whether two old points are next to each other on an old ring, so the new points between them lie on that one old segment. */
function adjacent(a: string, b: string, slot: (id: string) => Slot | undefined): boolean {
  const p = slot(a), q = slot(b);
  if (!p || !q || p.ring !== q.ring) return false;
  const n = p.ring.pts.length, d = Math.abs(p.at - q.at);
  return d === 1 || (p.ring.closed && d === n - 1);
}

function between(r: Ring, i: number, known: (id: string) => Pt | undefined, slot: (id: string) => Slot | undefined): PointRef[] | null {
  const n = r.pts.length;
  let j = -1, k = -1, before = 0, after = 0;
  for (let s = 1; s < n; s++) {
    const at = i - s;
    if (at < 0 && !r.closed) break;
    const q = (at + n) % n;
    before += len(r.pts[q], r.pts[(q + 1) % n]);
    if (known(r.pts[q].id)) { j = q; break; }
  }
  for (let s = 1; s < n; s++) {
    const at = i + s;
    if (at >= n && !r.closed) break;
    const q = at % n;
    after += len(r.pts[(q - 1 + n) % n], r.pts[q]);
    if (known(r.pts[q].id)) { k = q; break; }
  }
  if (j < 0 || k < 0 || !adjacent(r.pts[j].id, r.pts[k].id, slot)) return null;
  const a = known(r.pts[j].id) as Pt, b = known(r.pts[k].id) as Pt, total = before + after;
  return pair(a, b, total > 0 ? before / total : 0.5);
}

export function pointCorrespondence(before: Doc | null, after: Doc): PointMap {
  const out: PointMap = { added: [], dropped: [] };
  const oldNodes = new Map<string, VNode>(), newNodes = new Map<string, VNode>();
  if (before) for (const n of allNodes(before)) if (n.kind === 'path' || n.kind === 'stroke') oldNodes.set(n.id, n);
  for (const n of allNodes(after)) if (n.kind === 'path' || n.kind === 'stroke') newNodes.set(n.id, n);
  const oldPts = new Map<string, Pt>(), newPts = new Map<string, Pt>();
  const oldRings = new Map<string, Ring[]>(), newRings = new Map<string, Ring[]>();
  const changedOld: string[] = [], changedNew: string[] = [];
  for (const [id, n] of oldNodes) {
    const now = newNodes.get(id);
    if (now === n) continue;
    const rings = ringsOf(n) ?? [];
    oldRings.set(id, rings);
    changedOld.push(id);
  }
  for (const [id, n] of newNodes) {
    if (oldNodes.get(id) === n) continue;
    newRings.set(id, ringsOf(n) ?? []);
    changedNew.push(id);
  }
  if (!changedOld.length && !changedNew.length) return out;
  const oldSlots = new Map<string, Slot>();
  for (const n of oldNodes.values()) for (const r of oldRings.get(n.id) ?? ringsOf(n) ?? []) r.pts.forEach((p, at) => { oldPts.set(p.id, p); oldSlots.set(p.id, { ring: r, at }); });
  for (const n of newNodes.values()) for (const r of ringsOf(n) ?? []) for (const p of r.pts) newPts.set(p.id, p);
  const oldBox = new Map(changedOld.map((id) => [id, boxOf(oldRings.get(id) as Ring[])] as const));
  const newBox = new Map(changedNew.map((id) => [id, boxOf(newRings.get(id) as Ring[])] as const));
  const sourcesOf = (id: string): Ring[] => {
    const b = newBox.get(id) as Box, own = oldRings.get(id) ?? [];
    return [...own, ...changedOld.filter((o) => o !== id && (!newNodes.has(o) || !own.length) && near(oldBox.get(o) as Box, b)).flatMap((o) => oldRings.get(o) as Ring[])];
  };
  const targetsOf = (id: string): Ring[] => {
    const b = oldBox.get(id) as Box, own = newRings.get(id) ?? [];
    return [...own, ...changedNew.filter((o) => o !== id && (!oldNodes.has(o) || !own.length) && near(newBox.get(o) as Box, b)).flatMap((o) => newRings.get(o) as Ring[])];
  };
  const known = (pid: string): Pt | undefined => oldPts.get(pid);
  for (const id of changedNew) {
    let sources: Ring[] | null = null;
    for (const r of newRings.get(id) as Ring[]) {
      r.pts.forEach((p, i) => {
        if (oldPts.has(p.id)) return;
        sources ??= sourcesOf(id);
        const same = exact(p, sources);
        const from = same ?? between(r, i, known, (pid) => oldSlots.get(pid)) ??(sources.length ? project(p, sources) : []);
        out.added.push({ node: id, id: p.id, from });
      });
    }
  }
  for (const id of changedOld) {
    let targets: Ring[] | null = null;
    for (const r of oldRings.get(id) as Ring[]) {
      for (const p of r.pts) {
        if (newPts.has(p.id)) continue;
        targets ??= targetsOf(id);
        out.dropped.push({ node: id, id: p.id, to: targets.length ? project(p, targets) : [] });
      }
    }
  }
  return out;
}
