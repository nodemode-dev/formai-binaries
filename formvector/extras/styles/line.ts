// A brush or stamp style on a path's own line, as FormMorpheus 0.91.0 drew it (engine/vector-paths.ts pathAsStroke):
// the line becomes an even brush stroke along the path, as wide as its stroke, drawn by the style. The style id is in
// ext['formvector.lineStyle']; the engine draws and exports such a path through the lowering registered here, which
// also draws a 0.1.0 Vector Brush path whose style stamps several colored shapes, and a fill linked to a stamp style.
import { flattenSub } from '../../engine/geometry';
import { registerLowering } from '../../engine/kinds';
import type { CompoundNode, GroupNode, StrokeItem } from '../../engine/types';
import type { Doc, FillItem, PathData, PathNode, VNode } from '../core';
import { coloredStamps, lookItem, strokeLook, vstrokeOf, vstrokeOutline } from '../vbrush/node';
import { drawStyleById } from './list';
import { boilKey, styleKind, type BrushStyle } from './kinds';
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

/** A stamp style on a path's fill (ext['formvector.fillStyle']): the area is covered with the style's stamps, in the
 *  fill's color and clipped to the shape, in place of the plain fill. */
export const FILL_STYLE = 'formvector.fillStyle';

export const fillStyleOf = (n: VNode | null | undefined): string | undefined => {
  const v = n && (n.kind === 'path' || n.kind === 'compound') ? n.ext?.[FILL_STYLE] : undefined;
  return typeof v === 'string' ? v : undefined;
};

export const isFillStyle = (s: BrushStyle | undefined): boolean => !!styleKind(s?.kind)?.area;

const cache = new WeakMap<VNode, { style: unknown; fill: unknown; boil: number; out: VNode | null }>();

function stampedFill(n: PathNode | CompoundNode, d: PathData, s: BrushStyle): VNode | null {
  const own = n.ap.items.find((i): i is FillItem => i.kind === 'fill' && i.visible && i.paint.type !== 'none');
  const looks = own ? styleKind(s.kind)?.area?.(d, s) : null;
  if (!own || !looks?.length) return null;
  const clipper: PathNode = { id: `${n.id}~fc`, kind: 'path', d, rule: n.kind === 'path' ? n.rule : 'evenodd', opacity: 1, blend: 'normal', ap: { items: [], effects: [] } };
  const kids: PathNode[] = looks.map((p, i) => ({ id: `${n.id}~f${i}`, kind: 'path', d: p.d, rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [lookItem(p, own)], effects: [] } }));
  return { id: `${n.id}~f`, kind: 'group', clip: true, children: [...kids, clipper], opacity: 1, blend: 'normal', ap: { items: [], effects: [] } } as GroupNode;
}

export function styledLine(n: VNode, doc: Doc | null): VNode | null {
  const id = lineStyleOf(n), fid = fillStyleOf(n);
  if ((!id && !fid) || (n.kind !== 'path' && n.kind !== 'compound')) return null;
  const hit = cache.get(n);
  const style = id ? (doc ? drawStyleById(doc, id, n, 'line') : (hit?.style as BrushStyle | undefined)) : undefined;
  const fill = fid ? (doc ? drawStyleById(doc, fid, n, 'fill') : (hit?.fill as BrushStyle | undefined)) : undefined;
  const boil = boilKey(style) * 4099 + boilKey(fill);
  if (hit && hit.style === style && hit.fill === fill && hit.boil === boil) return hit.out;
  let out: VNode | null = null;
  const st = n.ap.items.find((i): i is StrokeItem => i.kind === 'stroke' && i.visible && i.paint.type !== 'none');
  const d = n.kind === 'path' ? n.d : n.children.flatMap((c) => c.d);
  const lined = !!(style && st && isLineStyle(style)), stamped = fill && isFillStyle(fill) ? stampedFill(n, d, fill) : null;
  if (lined || stamped) {
    const { [LINE_STYLE]: _l, [FILL_STYLE]: _f, ...ext } = n.ext ?? {};
    const items = n.ap.items.filter((i) => !(lined && i.kind === 'stroke') && !(stamped && i.kind === 'fill'));
    const body = { ...n, opacity: 1, blend: 'normal', ap: { ...n.ap, items }, ext: Object.keys(ext).length ? ext : undefined } as VNode;
    const pieces: VNode[] = [];
    if (lined && st && style) {
      const line = { id: n.id, opacity: st.opacity, blend: st.blend, ap: { items: [{ kind: 'fill' as const, paint: st.paint, opacity: 1, blend: 'normal' as const, visible: true, effects: [] }], effects: [] } };
      lineGeoms(d, st.width).forEach((g, i) => {
        const colored = coloredStamps({ ...n, id: `${n.id}~l${i}` }, g, style, { ...line, id: `${n.id}~l${i}` });
        if (colored) pieces.push(colored);
        else pieces.push({ ...line, id: `${n.id}~l${i}`, kind: 'path', d: vstrokeOutline(g, style), rule: 'nonzero' } as PathNode);
      });
    }
    const group: GroupNode = { id: n.id, kind: 'group', clip: false, children: [...(stamped ? [stamped] : []), ...(body.ap.items.length ? [body] : []), ...pieces], opacity: n.opacity, blend: n.blend, ap: { items: [], effects: [] }, ...(n.name ? { name: n.name } : {}) };
    out = group;
  }
  cache.set(n, { style, fill, boil, out });
  return out;
}

registerLowering((n, doc) => {
  if (n.kind !== 'path' && n.kind !== 'compound') return null;
  if (lineStyleOf(n) || fillStyleOf(n)) return styledLine(n, doc);
  return n.kind === 'path' && vstrokeOf(n)?.bstyle ? strokeLook(n, doc) : null;
});
