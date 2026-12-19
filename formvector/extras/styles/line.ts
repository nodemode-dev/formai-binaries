// A brush or stamp style on a path's own line, as FormMorpheus 0.91.0 drew it (engine/vector-paths.ts pathAsStroke):
// the line becomes an even brush stroke along the path, as wide as its stroke, drawn by the style. The style id is in
// ext['formvector.lineStyle']; the engine draws and exports such a path through the lowering registered here, which
// also draws a 0.1.0 Vector Brush path whose style stamps several colored shapes.
import { flattenSub } from '../../engine/geometry';
import { registerLowering } from '../../engine/kinds';
import type { GroupNode, StrokeItem } from '../../engine/types';
import type { Doc, PathData, PathNode, VNode } from '../core';
import { coloredStamps, strokeLook, vstrokeOf, vstrokeOutline } from '../vbrush/node';
import { styleById } from './list';
import { styleKind, type BrushStyle } from './kinds';
import type { StrokeGeom } from '../vbrush/outline';

export const LINE_STYLE = 'formvector.lineStyle';

export const lineStyleOf = (n: VNode | null | undefined): string | undefined => {
  const v = n && (n.kind === 'path' || n.kind === 'compound') ? n.ext?.[LINE_STYLE] : undefined;
  return typeof v === 'string' ? v : undefined;
};

export const isLineStyle = (s: BrushStyle | undefined): boolean => { const k = styleKind(s?.kind); return !!k && !!(k.outline || k.stamps); };

function lineGeoms(d: PathData, width: number): StrokeGeom[] {
  const out: StrokeGeom[] = [];
  for (const sp of d) {
    const line = flattenSub(sp, 0.5);
    if (line.length < 2) continue;
    const closed = sp.closed && line.length > 2, ring = closed && Math.hypot(line[0].x - line[line.length - 1].x, line[0].y - line[line.length - 1].y) > 1e-6 ? [...line, line[0]] : line;
    const pts: number[] = [], step = Math.max(1, width * 0.5);
    ring.forEach((p, i) => {
      if (i) { const q = ring[i - 1], k = Math.floor(Math.hypot(p.x - q.x, p.y - q.y) / step); for (let j = 1; j < k; j++) pts.push(q.x + ((p.x - q.x) * j) / k, q.y + ((p.y - q.y) * j) / k, 1); }
      pts.push(p.x, p.y, 1);
    });
    if (closed && pts.length > 6) pts.splice(-3, 3);
    out.push({ pts, size: width, thin: 0, ...(closed ? { closed: true } : {}) });
  }
  return out;
}

const cache = new WeakMap<VNode, { style: unknown; out: VNode | null }>();

export function styledLine(n: VNode, doc: Doc | null): VNode | null {
  const id = lineStyleOf(n);
  if (!id || (n.kind !== 'path' && n.kind !== 'compound')) return null;
  const hit = cache.get(n), style = doc ? styleById(doc, id) : (hit?.style as BrushStyle | undefined);
  if (hit && hit.style === style) return hit.out;
  let out: VNode | null = null;
  const st = n.ap.items.find((i): i is StrokeItem => i.kind === 'stroke' && i.visible && i.paint.type !== 'none');
  if (style && st && isLineStyle(style)) {
    const d = n.kind === 'path' ? n.d : n.children.flatMap((c) => c.d);
    const { [LINE_STYLE]: _l, ...ext } = n.ext ?? {};
    const body = { ...n, opacity: 1, blend: 'normal', ap: { ...n.ap, items: n.ap.items.filter((i) => i.kind !== 'stroke') }, ext: Object.keys(ext).length ? ext : undefined } as VNode;
    const line = { id: n.id, opacity: st.opacity, blend: st.blend, ap: { items: [{ kind: 'fill' as const, paint: st.paint, opacity: 1, blend: 'normal' as const, visible: true, effects: [] }], effects: [] } };
    const pieces: VNode[] = [];
    lineGeoms(d, st.width).forEach((g, i) => {
      const colored = coloredStamps({ ...n, id: `${n.id}~l${i}` }, g, style, { ...line, id: `${n.id}~l${i}` });
      if (colored) pieces.push(colored);
      else pieces.push({ ...line, id: `${n.id}~l${i}`, kind: 'path', d: vstrokeOutline(g, style), rule: 'nonzero' } as PathNode);
    });
    const group: GroupNode = { id: n.id, kind: 'group', clip: false, children: [...(body.ap.items.length ? [body] : []), ...pieces], opacity: n.opacity, blend: n.blend, ap: { items: [], effects: [] }, ...(n.name ? { name: n.name } : {}) };
    out = group;
  }
  cache.set(n, { style, out });
  return out;
}

registerLowering((n, doc) => {
  if (n.kind !== 'path' && n.kind !== 'compound') return null;
  if (lineStyleOf(n)) return styledLine(n, doc);
  return n.kind === 'path' && vstrokeOf(n)?.bstyle ? strokeLook(n, doc) : null;
});
