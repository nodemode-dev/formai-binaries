import type { Engine, Pt } from '../engine';

const P = { key: '', u: 0.5, v: 0.5, set: false };

function sync(e: Engine): void {
  const key = e.selectedIds().join(',');
  if (P.key !== key) { P.key = key; P.u = 0.5; P.v = 0.5; P.set = false; }
}

export function pivotOf(e: Engine): Pt | null {
  sync(e);
  const b = e.selectionBounds(false);
  return b ? { x: b.x + b.w * P.u, y: b.y + b.h * P.v } : null;
}

export function pivotIsSet(e: Engine): boolean { sync(e); return P.set; }

export function setPivot(e: Engine, at: Pt | null): void {
  sync(e);
  const b = e.selectionBounds(false);
  if (!at || !b) { P.u = 0.5; P.v = 0.5; P.set = false; e.emit('overlay', null); return; }
  P.u = b.w > 1e-9 ? (at.x - b.x) / b.w : 0.5;
  P.v = b.h > 1e-9 ? (at.y - b.y) / b.h : 0.5;
  P.set = Math.abs(P.u - 0.5) > 1e-9 || Math.abs(P.v - 0.5) > 1e-9;
  e.emit('overlay', null);
}

export function setPivotFraction(e: Engine, u: number, v: number): void {
  sync(e);
  P.u = u; P.v = v; P.set = Math.abs(u - 0.5) > 1e-9 || Math.abs(v - 0.5) > 1e-9;
  e.emit('overlay', null);
}
