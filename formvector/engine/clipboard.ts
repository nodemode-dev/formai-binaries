import { TILE_KEYS } from './brushes';
import { walk } from './doc';
import { getMesh } from './modelmesh';
import { surfaceSpecs } from './threed';
import type { Appearance, Doc, Paint, VNode } from './types';

export interface DocUses { art: VNode[]; symbols: Set<string>; images: Set<string>; patterns: Set<string>; brushes: Set<string>; swatches: Set<string>; designs: Set<string> }

/** What `nodes` need of their document to draw elsewhere, by id, also through masks, symbols, patterns, brushes and
 *  graph designs. `art` is the nodes and every piece of art reached that way. */
export function docUses(doc: Doc, nodes: readonly VNode[]): DocUses {
  const u: DocUses = { art: [...nodes], symbols: new Set(), images: new Set(), patterns: new Set(), brushes: new Set(), swatches: new Set(), designs: new Set() };
  const take = (ids: Set<string>, id: string, art: () => ReadonlyArray<VNode | null | undefined>): void => {
    if (ids.has(id)) return;
    ids.add(id);
    for (const a of art()) if (a) u.art.push(a);
  };
  const symbol = (id: string): void => take(u.symbols, id, () => [doc.symbols.find((s) => s.id === id)?.art]);
  const texture = (ref: string): void => { const s = doc.symbols.find((x) => x.id === ref || x.name === ref); if (doc.images[ref]) u.images.add(ref); else if (s) symbol(s.id); };
  const paint = (q: Paint): void => {
    if (q.type === 'pattern') take(u.patterns, q.pattern, () => [doc.patterns.find((x) => x.id === q.pattern)?.art]);
    else if (q.type !== 'none' && q.swatch) u.swatches.add(q.swatch);
  };
  const brush = (id: string): void => take(u.brushes, id, () => {
    const b = doc.brushes.find((x) => x.id === id)?.brush;
    return b && 'art' in b ? [b.art, ...(b.type === 'pattern' ? TILE_KEYS.map((k) => b[k]) : [])] : [];
  });
  const look = (ap: Appearance): void => {
    for (const i of ap.items) { paint(i.paint); if (i.kind === 'stroke' && i.brush) brush(i.brush); }
    for (const e of ap.effects) {
      if (!e.id.startsWith('3d.')) continue;
      const { model, texture: tex, map_symbol: map } = e.params;
      if (e.id === '3d.model' && typeof model === 'string') {
        u.images.add(model);
        for (const g of (doc.images[model] ? getMesh(model) : null)?.groups ?? []) if (g.tex) u.images.add(g.tex);
      }
      for (const ref of [tex, map, ...Object.values(surfaceSpecs(e.params) ?? {}).map((s) => s.texture)]) if (typeof ref === 'string' && ref.trim()) texture(ref.trim());
    }
  };
  const visit = (n: VNode): void => {
    look(n.ap);
    if (n.mask) u.art.push(n.mask.art);
    if (n.kind === 'image') u.images.add(n.src);
    else if (n.kind === 'symbol') { symbol(n.symbol); for (const part of Object.values(n.parts ?? {})) if (part.ap) look(part.ap); }
    else if (n.kind === 'text') for (const s of n.spans) { paint(s.style.fill); paint(s.style.stroke); }
    else if (n.kind === 'group') {
      if (n.trace) u.art.push(n.trace.src);
      for (const f of [...(n.livePaint?.fills ?? []), ...(n.shaper?.fills ?? [])]) paint(f.paint);
      for (const id of [...Object.values(n.graph?.columns ?? {}).map((c) => c.design), ...Object.values(n.graph?.markers ?? {})]) take(u.designs, id, () => [doc.graphDesigns?.find((x) => x.id === id)?.art]);
    }
  };
  for (let i = 0; i < u.art.length; i++) walk([u.art[i]], visit);
  return u;
}

export interface ClipboardExt {
  readonly key: string;
  collect(doc: Doc, nodes: readonly VNode[]): unknown;
  merge(doc: Doc, data: unknown): Doc;
}

const exts = new Map<string, ClipboardExt>();

export function registerClipboardExt(x: ClipboardExt): () => void {
  exts.set(x.key, x);
  return () => { if (exts.get(x.key) === x) exts.delete(x.key); };
}

export function collectClipboardExt(doc: Doc, nodes: readonly VNode[]): Record<string, unknown> | undefined {
  let out: Record<string, unknown> | undefined;
  for (const x of exts.values()) {
    const v = x.collect(doc, nodes);
    if (v !== undefined) (out ??= {})[x.key] = v;
  }
  return out;
}

export function mergeClipboardExt(doc: Doc, data: Readonly<Record<string, unknown>> | undefined): Doc {
  if (!data) return doc;
  let out = doc;
  for (const [key, v] of Object.entries(data)) { const x = exts.get(key); if (x) out = x.merge(out, v); }
  return out;
}
