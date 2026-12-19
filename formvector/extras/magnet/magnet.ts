// The Magnet, ported from FormMorpheus 0.91.0 engine/vector-magnet.ts without its press-time resampling: it moves
// only the points that are already there. Weights are taken once, at the press. Pure.
import { childrenOf, findNode, type Doc, type PathData, type Pt, type VNode } from '../core';
import { restroke, vstrokeOf, type VStroke } from '../vbrush/node';

export function magnetWeight(d: number, r: number): number {
  if (r <= 0 || d >= r) return 0;
  const u = 1 - (d * d) / (r * r);
  return u * u * u;
}

export const MAGNET_HALF = Math.sqrt(1 - Math.cbrt(0.5));
export const MAGNET_MIN = 2;
export const MAGNET_MAX = 4000;
export const clampRadius = (r: number): number => Math.max(MAGNET_MIN, Math.min(MAGNET_MAX, Math.round(r)));

interface AnchorHold { c: number; s: number; i: number; w: number }
export interface NodeHold { id: string; base: VNode; anchors: AnchorHold[]; samples: Array<{ k: number; w: number }>; stroke?: VStroke }
export interface MagnetGrab { nodes: NodeHold[]; count: number }

export function magnetTargets(doc: Doc, ids: string[] | null): VNode[] {
  const out: VNode[] = [];
  const visit = (n: VNode): void => {
    if (n.hidden || n.locked) return;
    if ((n.kind === 'path' && !n.guide) || n.kind === 'compound' || n.kind === 'stroke') { out.push(n); return; }
    if (n.kind === 'group' || n.kind === 'layer') for (const c of childrenOf(n) ?? []) visit(c);
  };
  if (ids) for (const id of ids) { const n = findNode(doc, id); if (n) visit(n); }
  else doc.layers.forEach(visit);
  return out;
}

function holdPath(d: PathData, c: number, at: Pt, r: number, out: AnchorHold[]): void {
  const r2 = r * r;
  d.forEach((sp, s) => sp.pts.forEach((a, i) => {
    const dx = a.x - at.x, dy = a.y - at.y, d2 = dx * dx + dy * dy;
    if (d2 < r2) out.push({ c, s, i, w: magnetWeight(Math.sqrt(d2), r) });
  }));
}

export function magnetGrab(nodes: VNode[], at: Pt, r: number): MagnetGrab {
  const out: MagnetGrab = { nodes: [], count: 0 };
  if (r <= 0) return out;
  const r2 = r * r;
  for (const n of nodes) {
    const h: NodeHold = { id: n.id, base: n, anchors: [], samples: [] };
    const g = vstrokeOf(n);
    if (g) {
      h.stroke = g;
      const pts = g.pts;
      for (let k = 0; k + 1 < pts.length; k += 3) {
        const dx = pts[k] - at.x, dy = pts[k + 1] - at.y, d2 = dx * dx + dy * dy;
        if (d2 < r2) h.samples.push({ k, w: magnetWeight(Math.sqrt(d2), r) });
      }
    } else if (n.kind === 'path') holdPath(n.d, -1, at, r, h.anchors);
    else if (n.kind === 'compound') n.children.forEach((ch, c) => holdPath(ch.d, c, at, r, h.anchors));
    const count = h.anchors.length + h.samples.length;
    if (count) { out.nodes.push(h); out.count += count; }
  }
  return out;
}

function movePath(d: PathData, holds: AnchorHold[], c: number, dx: number, dy: number): PathData {
  const mine = holds.filter((h) => h.c === c);
  if (!mine.length) return d;
  const out = d.map((sp) => ({ ...sp, pts: sp.pts.slice() }));
  for (const h of mine) {
    const a = out[h.s].pts[h.i], mx = dx * h.w, my = dy * h.w;
    out[h.s].pts[h.i] = { ...a, x: a.x + mx, y: a.y + my, ix: a.ix + mx, iy: a.iy + my, ox: a.ox + mx, oy: a.oy + my };
  }
  return out;
}

export function magnetNode(h: NodeHold, dx: number, dy: number, doc: Doc | null): VNode {
  const n = h.base;
  if (h.stroke && (n.kind === 'stroke' || n.kind === 'path')) {
    const src = h.stroke.pts, pts = src.slice();
    for (const s of h.samples) { pts[s.k] = src[s.k] + dx * s.w; pts[s.k + 1] = src[s.k + 1] + dy * s.w; }
    return restroke(n, { ...h.stroke, pts }, doc);
  }
  if (n.kind === 'path') return { ...n, d: movePath(n.d, h.anchors, -1, dx, dy), live: undefined };
  if (n.kind === 'compound') return { ...n, children: n.children.map((ch, c) => { const d = movePath(ch.d, h.anchors, c, dx, dy); return d === ch.d ? ch : { ...ch, d, live: undefined }; }) };
  return n;
}

export function pointTotal(n: VNode): number {
  const g = vstrokeOf(n);
  if (g) return Math.floor(g.pts.length / 3);
  if (n.kind === 'path') return n.d.reduce((k, sp) => k + sp.pts.length, 0);
  if (n.kind === 'compound') return n.children.reduce((k, c) => k + pointTotal(c), 0);
  return 0;
}
