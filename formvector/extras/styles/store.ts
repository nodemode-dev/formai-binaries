// Custom styles stored with the document (doc.ext['formvector.styles']). A Vector Brush stroke links to one by id; a
// tile style owns a pattern and its swatch, and fills link to it through that pattern; a fill links to a stamp style
// by id (ext['formvector.fillStyle']). Editing a style redraws every stroke and fill linked to it in the same undo step.
import { parseColor } from '../../engine/paint';
import { allNodes, newId, updateNodes, type Doc, type Mat, type Paint, type PathData, type PatternDef, type VNode } from '../core';
import { isVStroke, restroke, strokeMode, vstrokeOf } from '../vbrush/node';
import { FILL_STYLE, fillStyleOf, isFillStyle, isLineStyle, LINE_STYLE, lineStyleOf } from './line';
import { pcolor, pnum, styleKind, type BrushStyle } from './kinds';
import { styleById, stylesOf, withStyles } from './list';

export { STYLES_KEY, styleById, stylesOf } from './list';

function withLineStyle(n: VNode, id: string | null): VNode {
  if (!lineStyleOf(n) && !id) return n;
  const { [LINE_STYLE]: _l, ...ext } = n.ext ?? {};
  const next = id ? { ...ext, [LINE_STYLE]: id } : ext;
  return { ...n, ext: Object.keys(next).length ? next : undefined } as VNode;
}

const usesPattern =(n: VNode, pid: string | undefined): boolean => !!pid && n.ap.items.some((i) => i.paint.type === 'pattern' && i.paint.pattern === pid);

export function styleUse(doc: Doc): Map<string, number> {
  const out = new Map<string, number>(), list = stylesOf(doc);
  for (const n of allNodes(doc)) {
    const b = vstrokeOf(n)?.bstyle ?? lineStyleOf(n), f = fillStyleOf(n);
    if (b) out.set(b, (out.get(b) ?? 0) + 1);
    if (f && f !== b) out.set(f, (out.get(f) ?? 0) + 1);
    for (const s of list) if (usesPattern(n, s.pattern)) out.set(s.id, (out.get(s.id) ?? 0) + 1);
  }
  return out;
}

export function nodesUsingStyle(doc: Doc, id: string): string[] {
  const s = styleById(doc, id);
  return allNodes(doc).filter((n) => vstrokeOf(n)?.bstyle === id || lineStyleOf(n) === id || fillStyleOf(n) === id || usesPattern(n, s?.pattern)).map((n) => n.id);
}

function withFillStyle(n: VNode, id: string | null): VNode {
  if (!fillStyleOf(n) && !id) return n;
  const { [FILL_STYLE]: _f, ...ext } = n.ext ?? {};
  const next = id ? { ...ext, [FILL_STYLE]: id } : ext;
  return { ...n, ext: Object.keys(next).length ? next : undefined } as VNode;
}

const hexColor = (h: string) => parseColor(h) ?? { kind: 'rgb' as const, r: 0, g: 0, b: 0 };

function tileArt(s: BrushStyle): { def: Omit<PatternDef, 'id' | 'name'>; angle: number } | null {
  const k = styleKind(s.kind);
  if (!k?.tile) return null;
  const t = k.tile(s), bg = hexColor(pcolor(s, 'color', '#5b7cfa')), fg = hexColor(pcolor(s, 'color2', '#ffffff'));
  const shape = (d: PathData, a = 1, c = fg): VNode => ({ id: newId('t'), kind: 'path', d, rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [{ kind: 'fill', paint: { type: 'color', color: c }, opacity: a, blend: 'normal', visible: true, effects: [] }], effects: [] } });
  const at = (x: number, y: number) => ({ x, y, ix: x, iy: y, ox: x, oy: y });
  const rect = (x: number, y: number, w: number, h: number): PathData => [{ closed: true, pts: [at(x, y), at(x + w, y), at(x + w, y + h), at(x, y + h)] }];
  const circle = (cx: number, cy: number, r: number): PathData => {
    const q = r * 0.5523;
    return [{ closed: true, pts: [
      { x: cx + r, y: cy, ix: cx + r, iy: cy - q, ox: cx + r, oy: cy + q }, { x: cx, y: cy + r, ix: cx + q, iy: cy + r, ox: cx - q, oy: cy + r },
      { x: cx - r, y: cy, ix: cx - r, iy: cy + q, ox: cx - r, oy: cy - q }, { x: cx, y: cy - r, ix: cx - q, iy: cy - r, ox: cx + q, oy: cy - r },
    ] }];
  };
  const kids: VNode[] = [shape(rect(0, 0, t.w, t.h), 1, bg), ...t.prims.map((p) => shape(p.kind === 'rect' ? rect(p.x, p.y, p.w, p.h) : circle(p.x, p.y, p.r), p.a ?? 1))];
  const art: VNode = { id: newId('t'), kind: 'group', clip: false, opacity: 1, blend: 'normal', ap: { items: [], effects: [] }, children: kids };
  return { def: { tile: { x: 0, y: 0, w: t.w, h: t.h }, art, type: 'grid', hs: 0, vs: 0 }, angle: t.angle };
}

const rot = (deg: number): Mat => { const a = (deg * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a); return [c, s, -s, c, 0, 0]; };

function syncTile(doc: Doc, s: BrushStyle): { doc: Doc; style: BrushStyle } {
  const t = tileArt(s);
  if (!t) return { doc, style: s };
  const pid = s.pattern && doc.patterns.some((p) => p.id === s.pattern) ? s.pattern : newId('pt');
  const def: PatternDef = { id: pid, name: s.name, ...t.def };
  const had = doc.patterns.some((p) => p.id === pid), xf = rot(t.angle);
  let out: Doc = { ...doc, patterns: had ? doc.patterns.map((p) => (p.id === pid ? def : p)) : [...doc.patterns, def] };
  if (!out.swatches.some((w) => w.paint.type === 'pattern' && w.paint.pattern === pid)) out = { ...out, swatches: [...out.swatches, { id: newId('s'), name: s.name, paint: { type: 'pattern', pattern: pid, xf }, global: false, spot: false }] };
  const fix = (p: Paint): Paint => (p.type === 'pattern' && p.pattern === pid ? { ...p, xf: [xf[0], xf[1], xf[2], xf[3], p.xf[4], p.xf[5]] } : p);
  out = updateNodes(out, allNodes(out).filter((n) => usesPattern(n, pid)).map((n) => n.id), (n) => ({ ...n, ap: { ...n.ap, items: n.ap.items.map((i) => ({ ...i, paint: fix(i.paint) })) } }) as VNode);
  out = { ...out, swatches: out.swatches.map((w) => (w.paint.type === 'pattern' && w.paint.pattern === pid ? { ...w, name: s.name, paint: fix(w.paint) } : w)) };
  return { doc: out, style: { ...s, pattern: pid } };
}

function redrawLinked(doc: Doc, id: string): Doc {
  const ids = allNodes(doc).filter((n) => vstrokeOf(n)?.bstyle === id || lineStyleOf(n) === id || fillStyleOf(n) === id).map((n) => n.id);
  return ids.length ? updateNodes(doc, ids, (n) => { const g = vstrokeOf(n); return g && isVStroke(n) ? restroke(n, g, doc) : ({ ...n } as VNode); }) : doc;
}

export function addStyle(doc: Doc, kind: string, name: string, from?: Partial<BrushStyle>): { doc: Doc; id: string } {
  const id = newId('bs');
  let s: BrushStyle = { ...from, id, name, kind };
  let out = doc;
  if (styleKind(kind)?.tile) ({ doc: out, style: s } = syncTile(out, s));
  return { doc: withStyles(out, [...stylesOf(out), s]), id };
}

export function patchStyle(doc: Doc, id: string, patch: Partial<Omit<BrushStyle, 'id'>>): Doc {
  const list = stylesOf(doc), at = list.findIndex((s) => s.id === id);
  if (at < 0) return doc;
  let s: BrushStyle = { ...list[at], ...patch, ...(patch.p ? { p: { ...(list[at].p ?? {}), ...patch.p } } : {}) };
  let out = doc;
  if (styleKind(s.kind)?.tile) ({ doc: out, style: s } = syncTile(out, s));
  const next = list.slice();
  next[at] = s;
  return redrawLinked(withStyles(out, next), id);
}

export function setParam(doc: Doc, id: string, key: string, v: number | string): Doc { return patchStyle(doc, id, { p: { [key]: v } }); }

export function deleteStyle(doc: Doc, id: string): Doc {
  if (!styleById(doc, id)) return doc;
  const out = withStyles(doc, stylesOf(doc).filter((s) => s.id !== id));
  const ids = allNodes(out).filter((n) => vstrokeOf(n)?.bstyle === id || lineStyleOf(n) === id || fillStyleOf(n) === id).map((n) => n.id);
  return updateNodes(out, ids, (n) => {
    if (fillStyleOf(n) === id) n = withFillStyle(n, null);
    const g = vstrokeOf(n);
    if (!g || !isVStroke(n)) return lineStyleOf(n) === id ? withLineStyle(n, null) : n;
    const { bstyle: _b, ...rest } = g;
    return restroke(n, rest, out);
  });
}

/** Whether a style can go on a fill: a tile style always, a stamp style on a path or a compound path. */
export const fillsWith = (s: BrushStyle | undefined): boolean => !!s && (!!styleKind(s.kind)?.tile || isFillStyle(s));

/** Links a stamp style to the fills of `ids` (null: unlinks), so the shapes are covered with its stamps. */
export function applyFillStyle(doc: Doc, ids: string[], id: string | null): Doc {
  const s = styleById(doc, id ?? undefined);
  if (id && (!s || !isFillStyle(s))) return doc;
  return updateNodes(doc, ids, (n) => (n.kind === 'path' || n.kind === 'compound') && (!id || n.ap.items.some((i) => i.kind === 'fill' && i.paint.type !== 'none')) ? withFillStyle(n, s?.id ?? null) : n);
}

export function applyStyle(doc: Doc, ids: string[], id: string | null, as: 'line' | 'fill' = 'line'): Doc {
  const s = styleById(doc, id ?? undefined);
  if (id && !s) return doc;
  if (as === 'fill' && (!s || isFillStyle(s))) return applyFillStyle(doc, ids, s?.id ?? null);
  if (s && styleKind(s.kind)?.tile && s.pattern) {
    const paint: Paint = { type: 'pattern', pattern: s.pattern, xf: rot(pnum(s, 'angle', 0)) };
    return updateNodes(doc, ids, (n) => {
      const items = n.ap.items.slice(), i = items.findIndex((x) => x.kind === 'fill');
      if (i >= 0) items[i] = { ...items[i], paint };
      else items.unshift({ kind: 'fill', paint, opacity: 1, blend: 'normal', visible: true, effects: [] });
      return { ...n, ap: { ...n.ap, items } } as VNode;
    });
  }
  return updateNodes(doc, ids, (n) => {
    const g = vstrokeOf(n);
    if (!g && (n.kind === 'path' || n.kind === 'compound') && (s ? strokeMode.node && isLineStyle(s) : !!lineStyleOf(n))) return withLineStyle(n, s?.id ?? null);
    if (!g || !isVStroke(n)) return n;
    const { bstyle: _b, ...rest } = g;
    return restroke(n, s ? { ...rest, bstyle: s.id } : rest, doc);
  });
}
