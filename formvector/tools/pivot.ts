import { apply } from '../engine/geometry';
import type { Doc, Engine, Pt } from '../engine';

const P = { key: '', u: 0.5, v: 0.5, set: false, doc: null as Doc | null };
// where the point was in each state of the document, so undo and redo find it again
const PAST = new WeakMap<Doc, { key: string; u: number; v: number }>();

function sync(e: Engine): void {
  const key = e.selectedIds().join(','), doc = e.doc;
  if (P.key !== key) { P.key = key; P.u = 0.5; P.v = 0.5; P.set = false; }
  if (P.doc === doc) return;
  if (P.doc && P.set && !PAST.has(P.doc)) PAST.set(P.doc, { key, u: P.u, v: P.v });
  P.doc = doc;
  const was = doc && P.set ? PAST.get(doc) : null;
  if (was?.key === key) { P.u = was.u; P.v = was.v; }
}

function place(e: Engine, u: number, v: number): void {
  P.u = u; P.v = v; P.set = Math.abs(u - 0.5) > 1e-9 || Math.abs(v - 0.5) > 1e-9;
  if (P.doc) PAST.set(P.doc, { key: P.key, u, v });
  e.emit('overlay', null);
}

/** The point a turn goes round, kept as a place in the selection's box, which turns with the drawing. */
export function pivotOf(e: Engine): Pt | null {
  sync(e);
  const f = e.selectionFrame();
  return f ? apply(f.from, f.local.x + f.local.w * P.u, f.local.y + f.local.h * P.v) : null;
}

/** The direction in which `p` lies as seen at `o`, in radians. */
export function angleSeen(e: Engine, o: Pt, p: Pt): number {
  const x = p.x - o.x, y = p.y - o.y, m = e.shown?.to;
  return m ? Math.atan2(m[1] * x + m[3] * y, m[0] * x + m[2] * y) : Math.atan2(y, x);
}

export function pivotIsSet(e: Engine): boolean { sync(e); return P.set; }

export function setPivot(e: Engine, at: Pt | null): void {
  sync(e);
  const f = e.selectionFrame();
  if (!at || !f) { place(e, 0.5, 0.5); return; }
  const b = f.local, q = apply(f.to, at.x, at.y);
  place(e, b.w > 1e-9 ? (q.x - b.x) / b.w : 0.5, b.h > 1e-9 ? (q.y - b.y) / b.h : 0.5);
}

export function setPivotFraction(e: Engine, u: number, v: number): void {
  sync(e);
  place(e, u, v);
}
