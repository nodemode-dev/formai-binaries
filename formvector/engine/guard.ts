import { childrenOf } from './doc';
import type { Doc, VNode } from './types';

const frozen = (n: VNode): boolean => !!n.hidden || !!n.locked;

function changed(before: VNode, after: VNode): VNode | null {
  if (before === after) return null;
  if (frozen(before) || frozen(after)) return before;
  const was = childrenOf(before), now = childrenOf(after);
  if (!was || !now) return null;
  const old = new Map(was.map((c) => [c.id, c]));
  for (const c of now) {
    const p = old.get(c.id);
    old.delete(c.id);
    if (!p) { if (frozen(c)) return c; continue; }
    const hit = changed(p, c);
    if (hit) return hit;
  }
  for (const gone of old.values()) if (frozen(gone)) return gone;
  return null;
}

export function lockedChange(before: Doc, after: Doc): VNode | null {
  if (before === after || before.layers === after.layers) return null;
  const old = new Map(before.layers.map((l) => [l.id, l as VNode]));
  for (const l of after.layers) {
    const p = old.get(l.id);
    old.delete(l.id);
    if (!p) { if (frozen(l)) return l; continue; }
    const hit = changed(p, l);
    if (hit) return hit;
  }
  for (const gone of old.values()) if (frozen(gone)) return gone;
  return null;
}
