import { hasIn, hasOut } from './geometry';
import type { Anchor, PathData, Pt, SubPath } from './types';

/** How the two handles of a point go together: none, one the mirror image of the other, each on its own, or in one line with lengths of their own. */
export type Joint = 'straight' | 'mirrored' | 'detached' | 'asymmetric';
export const JOINTS: ReadonlyArray<{ id: Joint; label: string }> = [
  { id: 'straight', label: 'Straight' }, { id: 'mirrored', label: 'Mirrored' }, { id: 'detached', label: 'Detached' }, { id: 'asymmetric', label: 'Asymmetric' },
];

const len = (x: number, y: number): number => Math.hypot(x, y);

/** Whether both handles are there and lie in one line through the point. */
export function inLine(a: Anchor): boolean {
  if (!hasIn(a) || !hasOut(a)) return false;
  const ix = a.ix - a.x, iy = a.iy - a.y, ox = a.ox - a.x, oy = a.oy - a.y;
  return Math.abs(ix * oy - iy * ox) / (len(ix, iy) * len(ox, oy)) < 0.02 && ix * ox + iy * oy < 0;
}

export function jointOf(a: Anchor): Joint {
  if (!hasIn(a) && !hasOut(a)) return 'straight';
  if (a.smooth === false || !inLine(a)) return 'detached';
  const li = len(a.ix - a.x, a.iy - a.y), lo = len(a.ox - a.x, a.oy - a.y);
  return a.mirror && Math.abs(li - lo) <= 0.02 * Math.max(li, lo) ? 'mirrored' : 'asymmetric';
}

/** The point with one handle brought to `q`, and the other as its joint has it; `free` parts the two for good. */
export function pulled(a: Anchor, part: 'in' | 'out', q: Pt, free: boolean): Anchor {
  const one: Anchor = part === 'out' ? { ...a, ox: q.x, oy: q.y } : { ...a, ix: q.x, iy: q.y };
  if (free) { const { mirror: _m, ...rest } = one; return { ...rest, smooth: false }; }
  const joint = jointOf(a), dx = a.x - q.x, dy = a.y - q.y, l = len(dx, dy);
  if (l < 1e-9 || (joint !== 'mirrored' && joint !== 'asymmetric')) return one;
  const own = part === 'out' ? len(a.ix - a.x, a.iy - a.y) : len(a.ox - a.x, a.oy - a.y), k = joint === 'mirrored' ? 1 : own / l;
  const x = a.x + dx * k, y = a.y + dy * k;
  return part === 'out' ? { ...one, ix: x, iy: y } : { ...one, ox: x, oy: y };
}

/** A point of a line with another joint. Handles that are there keep their place as far as it lets them; missing ones reach a third of the way to the next point, so a straight side stays straight with Detached. */
export function withJoint(sp: SubPath, i: number, joint: Joint): Anchor {
  const { smooth: _s, mirror: _m, ...a } = sp.pts[i], n = sp.pts.length;
  if (joint === 'straight') return { ...a, ix: a.x, iy: a.y, ox: a.x, oy: a.y };
  const at = (k: number): Anchor | null => (n < 2 || (!sp.closed && (k < 0 || k >= n)) ? null : sp.pts[(k + n) % n]);
  const prev = at(i - 1), next = at(i + 1), to = (q: Anchor | null): Pt => (q ? { x: q.x - a.x, y: q.y - a.y } : { x: 0, y: 0 });
  const p = to(prev), q = to(next), dp = len(p.x, p.y), dn = len(q.x, q.y);
  const hi = { x: a.ix - a.x, y: a.iy - a.y }, ho = { x: a.ox - a.x, y: a.oy - a.y }, li = hasIn(a) ? len(hi.x, hi.y) : 0, lo = hasOut(a) ? len(ho.x, ho.y) : 0;
  if (joint === 'detached') return { ...a, ...(li ? {} : { ix: a.x + p.x / 3, iy: a.y + p.y / 3 }), ...(lo ? {} : { ox: a.x + q.x / 3, oy: a.y + q.y / 3 }), smooth: false };
  const unit = (x: number, y: number): Pt | null => { const l = len(x, y); return l < 1e-6 ? null : { x: x / l, y: y / l }; };
  const dirs = (v: Pt, l: number): Pt => (l ? { x: v.x / l, y: v.y / l } : { x: 0, y: 0 }), uo = dirs(ho, lo), ui = dirs(hi, li);
  // the direction through the point: halfway between the handles, along the one there is, or as the line passes by
  const u = unit(uo.x - ui.x, uo.y - ui.y) ?? (lo ? unit(ho.x, ho.y) : null) ?? unit(dirs(q, dn).x - dirs(p, dp).x, dirs(q, dn).y - dirs(p, dp).y) ?? unit(-q.y, q.x) ?? unit(-p.y, p.x) ?? { x: 1, y: 0 };
  const sideOut = lo || (dn || dp || 30) / 3, sideIn = li || (dp || dn || 30) / 3;
  const both = li && lo ? (li + lo) / 2 : li || lo || Math.min(dp || Infinity, dn || Infinity, 1e9) / 3;
  const o = joint === 'mirrored' ? (both < 1e8 ? both : 10) : sideOut, k = joint === 'mirrored' ? o : sideIn;
  return { ...a, ix: a.x - u.x * k, iy: a.y - u.y * k, ox: a.x + u.x * o, oy: a.y + u.y * o, smooth: true, ...(joint === 'mirrored' ? { mirror: true as const } : {}) };
}

/** The points `which` (all of them for null) with a joint. */
export function patchJoints(d: PathData, which: ReadonlySet<number> | null, joint: Joint): PathData {
  let k = 0, changed = false;
  const out = d.map((sp) => ({ ...sp, pts: sp.pts.map((a, i) => {
    if ((which && !which.has(k++)) || (joint !== 'detached' && jointOf(a) === joint)) return a;
    const b = withJoint(sp, i, joint);
    if (joint === 'detached' && a.smooth === false && a.ix === b.ix && a.iy === b.iy && a.ox === b.ox && a.oy === b.oy) return a;
    changed = true;
    return b;
  }) }));
  return changed ? out : d;
}

/** The joint the points `which` share; null where they differ or there is none. */
export function sharedJoint(d: PathData, which: ReadonlySet<number> | null): Joint | null | undefined {
  let k = 0, found: Joint | undefined;
  for (const sp of d) for (const a of sp.pts) {
    if (which && !which.has(k++)) continue;
    const j = jointOf(a);
    if (found === undefined) found = j; else if (found !== j) return null;
  }
  return found;
}
