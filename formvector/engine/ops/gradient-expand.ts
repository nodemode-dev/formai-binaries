import { geomBounds } from '../bounds';
import { findNode, newId, updateNodes } from '../doc';
import { buildMesh } from '../mesh';
import { emptyAppearance, fill, gradientAt, solid } from '../paint';
import { geometryOf } from '../pathfinder';
import { gradientGeom } from '../render';
import type { Color, Doc, Gradient, GroupNode, MeshNode, PathData, PathNode, Pt, VNode } from '../types';
import type { OpResult } from './objects';

const clamp = (v: number): number => Math.max(0, Math.min(1, v));

function tAt(gr: Gradient, g: { x1: number; y1: number; x2: number; y2: number }, p: Pt): number {
  const dx = g.x2 - g.x1, dy = g.y2 - g.y1, L = dx * dx + dy * dy || 1;
  if (gr.kind === 'radial') return clamp(Math.hypot(p.x - g.x1, p.y - g.y1) / Math.sqrt(L));
  return clamp(((p.x - g.x1) * dx + (p.y - g.y1) * dy) / L);
}

const poly = (pts: Pt[]): PathData => [{ closed: true, pts: pts.map((p) => ({ x: p.x, y: p.y, ix: p.x, iy: p.y, ox: p.x, oy: p.y })) }];
const band = (d: PathData, c: { color: Color; opacity: number }, alpha: number): PathNode =>
  ({ id: newId('p'), kind: 'path', d, rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [fill(solid(c.color), c.opacity * alpha)], effects: [] } } as PathNode);

function expandOne(doc: Doc, n: VNode, mode: 'objects' | 'mesh', count: number): VNode | null {
  const geo = geometryOf(n);
  const fi = n.kind !== 'text' ? n.ap.items.findIndex((i) => i.kind === 'fill' && i.visible && i.paint.type === 'gradient' && i.paint.gradient.kind !== 'freeform') : -1;
  if (!geo || fi < 0) return null;
  const item = n.ap.items[fi], gr = (item.paint as { gradient: Gradient }).gradient, b = geomBounds(doc, n), g = gradientGeom(gr, b);
  if (mode === 'mesh') {
    const side = Math.max(2, Math.min(12, Math.round(Math.sqrt(count))));
    const m = buildMesh(geo.d, side, side, gr.stops[0]?.color ?? { kind: 'rgb', r: 255, g: 255, b: 255 }, 'flat');
    const points = m.points.map((p) => { const c = gradientAt(gr, tAt(gr, g, p)); return { ...p, color: c.color, opacity: c.opacity }; });
    return { id: newId('m'), kind: 'mesh', rows: m.rows, cols: m.cols, points, opacity: n.opacity, blend: n.blend, ap: emptyAppearance(), name: n.name } as MeshNode;
  }
  const bands: VNode[] = [], corners: Pt[] = [{ x: b.x, y: b.y }, { x: b.x + b.w, y: b.y }, { x: b.x + b.w, y: b.y + b.h }, { x: b.x, y: b.y + b.h }];
  if (gr.kind === 'radial') {
    const r = Math.hypot(g.x2 - g.x1, g.y2 - g.y1) || 1, seg = 48, far = Math.max(r, ...corners.map((c) => Math.hypot(c.x - g.x1, c.y - g.y1))) + 1;
    for (let i = 0; i < count; i++) {
      const k = count - i, rr = i === 0 ? far : (r * k) / count;
      const pts = Array.from({ length: seg }, (_, j) => ({ x: g.x1 + Math.cos((j / seg) * Math.PI * 2) * rr, y: g.y1 + Math.sin((j / seg) * Math.PI * 2) * rr }));
      bands.push(band(poly(pts), gradientAt(gr, clamp((k - 0.5) / count)), item.opacity));
    }
  } else {
    const dx = g.x2 - g.x1, dy = g.y2 - g.y1, L = Math.hypot(dx, dy) || 1, ux = dx / L, uy = dy / L, px = -uy, py = ux;
    const at = (s: number, w: number): Pt => ({ x: g.x1 + ux * s + px * w, y: g.y1 + uy * s + py * w });
    const ss = corners.map((c) => (c.x - g.x1) * ux + (c.y - g.y1) * uy), ws = corners.map((c) => (c.x - g.x1) * px + (c.y - g.y1) * py);
    const s0 = Math.min(0, ...ss) - 1, s1 = Math.max(L, ...ss) + 1, w0 = Math.min(...ws) - 1, w1 = Math.max(...ws) + 1;
    for (let i = 0; i < count; i++) {
      const a = i === 0 ? s0 : (L * i) / count, z = i === count - 1 ? s1 : (L * (i + 1)) / count + 0.01;
      bands.push(band(poly([at(a, w0), at(z, w0), at(z, w1), at(a, w1)]), gradientAt(gr, clamp((i + 0.5) / count)), item.opacity));
    }
  }
  const clip = { id: newId('p'), kind: 'path', d: geo.d, rule: geo.rule, opacity: 1, blend: 'normal', ap: { items: [], effects: [] } } as PathNode;
  const rest = n.ap.items.filter((_, i) => i !== fi);
  const kids: VNode[] = [{ id: newId('g'), kind: 'group', clip: true, children: [...bands, clip], opacity: 1, blend: 'normal', ap: emptyAppearance() } as GroupNode];
  if (rest.some((i) => i.visible)) kids.push({ ...n, id: newId('p'), ap: { items: rest, effects: n.ap.effects } } as VNode);
  return { id: newId('g'), kind: 'group', clip: false, children: kids, opacity: n.opacity, blend: n.blend, ap: emptyAppearance(), name: n.name } as GroupNode;
}

export function expandGradients(doc: Doc, ids: string[], mode: 'objects' | 'mesh', count: number): OpResult {
  const n0 = Math.max(1, Math.min(1000, Math.round(count)));
  const walk = (n: VNode): string[] => (n.kind === 'group' && !n.clip ? n.children.flatMap(walk) : [n.id]);
  let out = doc;
  const res: string[] = [];
  for (const top of ids) {
    const tn = findNode(out, top);
    if (!tn) continue;
    let keep = top;
    for (const id of walk(tn)) {
      const n = findNode(out, id), rep = n ? expandOne(out, n, mode, n0) : null;
      if (!rep) continue;
      out = updateNodes(out, [id], () => rep);
      if (id === top) keep = rep.id;
    }
    res.push(keep);
  }
  return { doc: out, ids: res };
}
