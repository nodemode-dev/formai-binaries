// Linked palettes on FormPath's own swatches: a linked palette is a color group of global swatches, and an item links
// to an entry through Paint.swatch (colors and gradients). Editing an entry repaints every item linked to it.
import { paintKey } from '../../engine/paint';
import { vf } from '../../i18n/text';
import { allNodes, childrenOf, findNode, newId, tinted, updateNodes, type Doc, type Paint, type Swatch, type VNode } from '../core';

export type Role = 'fill' | 'stroke' | 'both';

export function linkedPaint(sw: Swatch, tint = 100): Paint {
  if (sw.paint.type === 'color') return { type: 'color', color: sw.paint.color, swatch: sw.id, tint };
  if (sw.paint.type === 'gradient') return { ...sw.paint, swatch: sw.id };
  return sw.paint;
}

const linkedTo = (p: Paint, id: string): boolean => (p.type === 'color' || p.type === 'gradient') && p.swatch === id;

function subtree(doc: Doc, ids: Iterable<string>): VNode[] {
  const out: VNode[] = [], seen = new Set<string>();
  const visit = (n: VNode): void => { if (seen.has(n.id)) return; seen.add(n.id); out.push(n); for (const c of childrenOf(n) ?? []) visit(c); };
  for (const id of ids) { const n = findNode(doc, id); if (n) visit(n); }
  return out;
}

function mapPaints(doc: Doc, nodes: VNode[], fn: (p: Paint, kind: 'fill' | 'stroke') => Paint): Doc {
  const ids = nodes.filter((n) => n.ap.items.some((i) => fn(i.paint, i.kind) !== i.paint)).map((n) => n.id);
  return updateNodes(doc, ids, (n) => ({ ...n, ap: { ...n.ap, items: n.ap.items.map((i) => { const p = fn(i.paint, i.kind); return p === i.paint ? i : { ...i, paint: p }; }) } }) as VNode);
}

export function paletteGroups(doc: Doc): string[] {
  const out: string[] = [];
  for (const s of doc.swatches) if (s.group && s.global && !out.includes(s.group)) out.push(s.group);
  return out;
}

export function paletteEntries(doc: Doc, group: string | null): Swatch[] {
  return doc.swatches.filter((s) => s.global && !s.name.startsWith('[') && (s.paint.type === 'color' || s.paint.type === 'gradient') && (!group || s.group === group));
}

export function paletteFromArt(doc: Doc, ids: string[], group: string): { doc: Doc; made: string[] } {
  const nodes = subtree(doc, ids);
  let swatches = doc.swatches.slice();
  const byKey = new Map<string, string>(), made: string[] = [];
  for (const s of swatches) if (s.global && (s.paint.type === 'color' || s.paint.type === 'gradient')) byKey.set(paintKey(s.paint), s.id);
  for (const n of nodes) for (const i of n.ap.items) {
    const p = i.paint;
    if ((p.type !== 'color' && p.type !== 'gradient') || p.swatch) continue;
    const key = paintKey(p);
    if (byKey.has(key)) continue;
    const id = newId('s'), base: Paint = p.type === 'color' ? { type: 'color', color: p.color } : { type: 'gradient', gradient: p.gradient };
    const name = p.type === 'color' ? key.slice(2) : vf('Gradient {n}', { n: made.length + 1 });
    swatches = [...swatches, { id, name, paint: base, global: true, spot: false, group }];
    byKey.set(key, id);
    made.push(id);
  }
  let out: Doc = { ...doc, swatches };
  out = mapPaints(out, subtree(out, ids), (p) => {
    if ((p.type !== 'color' && p.type !== 'gradient') || p.swatch) return p;
    const sw = swatches.find((s) => s.id === byKey.get(paintKey(p)));
    return sw ? (p.type === 'gradient' ? { ...p, swatch: sw.id } : linkedPaint(sw)) : p;
  });
  return { doc: out, made };
}

export function linkSelection(doc: Doc, ids: string[], swatchId: string, role: Role): Doc {
  const sw = doc.swatches.find((s) => s.id === swatchId);
  if (!sw) return doc;
  const paint = linkedPaint(sw);
  const kinds: Array<'fill' | 'stroke'> = role === 'both' ? ['fill', 'stroke'] : [role];
  const onto = (was: Paint): Paint => (was.type === 'gradient' && paint.type === 'gradient' ? { ...paint, gradient: { ...paint.gradient, angle: was.gradient.angle, geom: was.gradient.geom, aspect: was.gradient.aspect } } : paint);
  return updateNodes(doc, subtree(doc, ids).filter((n) => !childrenOf(n)).map((n) => n.id), (n) => {
    const items = n.ap.items.slice();
    for (const kind of kinds) {
      const k = items.findIndex((i) => i.kind === kind);
      if (k >= 0) items[k] = { ...items[k], paint: onto(items[k].paint) };
      else if (kind === 'fill') items.unshift({ kind: 'fill', paint, opacity: 1, blend: 'normal', visible: true, effects: [] });
    }
    return { ...n, ap: { ...n.ap, items } } as VNode;
  });
}

export function swatchUse(doc: Doc): Map<string, number> {
  const out = new Map<string, number>();
  for (const n of allNodes(doc)) {
    const ids = new Set<string>();
    for (const i of n.ap.items) if ((i.paint.type === 'color' || i.paint.type === 'gradient') && i.paint.swatch) ids.add(i.paint.swatch);
    for (const id of ids) out.set(id, (out.get(id) ?? 0) + 1);
  }
  return out;
}

export function nodesUsingSwatch(doc: Doc, id: string): string[] {
  return allNodes(doc).filter((n) => n.ap.items.some((i) => linkedTo(i.paint, id))).map((n) => n.id);
}

export function editLinkedSwatch(doc: Doc, id: string, paint: Paint): Doc {
  const sw = doc.swatches.find((s) => s.id === id);
  if (!sw || paint.type !== sw.paint.type || (paint.type !== 'color' && paint.type !== 'gradient')) return doc;
  const base: Paint = paint.type === 'color' ? { type: 'color', color: paint.color } : { type: 'gradient', gradient: paint.gradient };
  let out: Doc = { ...doc, swatches: doc.swatches.map((s) => (s.id === id ? { ...s, paint: base } : s)) };
  out = mapPaints(out, allNodes(out), (p) => {
    if (!linkedTo(p, id)) return p;
    if (p.type === 'color' && base.type === 'color') return { ...p, color: base.color };
    if (p.type === 'gradient' && base.type === 'gradient') return { ...p, gradient: { ...base.gradient, angle: p.gradient.angle, geom: p.gradient.geom, aspect: p.gradient.aspect, strokeMode: p.gradient.strokeMode } };
    return p;
  });
  return { ...out, swatches: out.swatches.map((s) => (s.paint.type === 'color' && s.paint.swatch === id && base.type === 'color' ? { ...s, paint: { ...s.paint, color: base.color } } : s)) };
}

export function deleteSwatchRelink(doc: Doc, id: string, to: string | 'unlink'): Doc {
  const sw = doc.swatches.find((s) => s.id === id);
  if (!sw) return doc;
  const target = to === 'unlink' ? null : doc.swatches.find((s) => s.id === to && s.id !== id) ?? null;
  if (to !== 'unlink' && !target) return doc;
  let out = mapPaints(doc, allNodes(doc), (p) => {
    if (!linkedTo(p, id)) return p;
    if (p.type === 'color') return target ? linkedPaint(target, p.tint ?? 100) : { type: 'color', color: tinted(p.color, p.tint ?? 100) };
    if (p.type === 'gradient') { if (!target) { const { swatch: _s, ...rest } = p; return rest; } return target.paint.type === 'gradient' ? { ...p, gradient: { ...target.paint.gradient, angle: p.gradient.angle, geom: p.gradient.geom, aspect: p.gradient.aspect }, swatch: target.id } : linkedPaint(target); }
    return p;
  });
  out = { ...out, swatches: out.swatches.filter((s) => s.id !== id).map((s) => (s.paint.type === 'color' && s.paint.swatch === id ? { ...s, paint: { type: 'color' as const, color: tinted(s.paint.color, s.paint.tint ?? 100) } } : s)) };
  return out;
}
