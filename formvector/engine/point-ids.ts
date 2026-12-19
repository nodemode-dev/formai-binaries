import { allNodes, newId, updateNodes } from './doc';
import type { Anchor, Doc, PathData, VNode } from './types';

interface Slot { x: number; y: number; id?: string }

function carry(prev: Slot[] | null, next: Slot[]): Array<string | undefined> | null {
  const ids: Array<string | undefined> = next.map((s) => s.id);
  const used = new Set<string>();
  if (prev && prev.length === next.length) {
    for (let i = 0; i < next.length; i++) if (!ids[i] && prev[i].id) ids[i] = prev[i].id;
  } else if (prev) {
    const at = new Map<string, string[]>();
    for (const s of prev) if (s.id) { const k = `${s.x},${s.y}`; const l = at.get(k); if (l) l.push(s.id); else at.set(k, [s.id]); }
    for (const id of ids) if (id) used.add(id);
    for (let i = 0; i < next.length; i++) {
      if (ids[i]) continue;
      const l = at.get(`${next[i].x},${next[i].y}`);
      while (l?.length) { const id = l.shift() as string; if (!used.has(id)) { ids[i] = id; used.add(id); break; } }
    }
    used.clear();
  }
  let changed = false;
  for (let i = 0; i < ids.length; i++) {
    let id = ids[i];
    if (!id || used.has(id)) id = newId('v');
    used.add(id);
    if (id !== next[i].id) { ids[i] = id; changed = true; }
  }
  return changed ? ids : null;
}

const flat = (d: PathData): Anchor[] => d.flatMap((sp) => sp.pts);

function pathIds(prev: PathData | null, d: PathData): PathData | null {
  const ids = carry(prev ? flat(prev) : null, flat(d));
  if (!ids) return null;
  let k = 0;
  return d.map((sp) => ({ ...sp, pts: sp.pts.map((a) => { const id = ids[k++] as string; return a.id === id ? a : { ...a, id }; }) }));
}

function samples(pts: number[], ids: string[] | undefined): Slot[] {
  const out: Slot[] = [];
  for (let k = 0, i = 0; k + 2 < pts.length; k += 3, i++) out.push({ x: pts[k], y: pts[k + 1], id: ids?.[i] });
  return out;
}

function nodeIds(prev: VNode | undefined, n: VNode): VNode | null {
  if (n.kind === 'path') { const d = pathIds(prev?.kind === 'path' ? prev.d : null, n.d); return d ? { ...n, d } : null; }
  if (n.kind === 'stroke') {
    const ids = carry(prev?.kind === 'stroke' ? samples(prev.pts, prev.ids) : null, samples(n.pts, n.ids));
    return ids ? { ...n, ids: ids as string[] } : null;
  }
  return null;
}

export function keepPointIds(before: Doc | null, after: Doc): Doc {
  const old = new Map<string, VNode>();
  if (before) for (const n of allNodes(before)) old.set(n.id, n);
  const made = new Map<string, VNode>();
  for (const n of allNodes(after)) {
    const p = old.get(n.id);
    if (p === n) continue;
    const r = nodeIds(p, n);
    if (r) made.set(n.id, r);
  }
  return made.size ? updateNodes(after, made.keys(), (n) => made.get(n.id) ?? n) : after;
}
