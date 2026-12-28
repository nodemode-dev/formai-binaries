import { resolvePaint } from '../paint';
import type { Doc, Paint, VNode } from '../types';

const same = <T>(was: T[], now: T[]): T[] => (now.every((x, i) => x === was[i]) ? was : now);

function mapNode(n: VNode, f: (p: Paint) => Paint): VNode {
  const items = same(n.ap.items, n.ap.items.map((i) => { const paint = f(i.paint); return paint === i.paint ? i : { ...i, paint }; }));
  let out: VNode = items === n.ap.items ? n : { ...n, ap: { ...n.ap, items } };
  if (n.mask) { const art = mapNode(n.mask.art, f); if (art !== n.mask.art) out = { ...out, mask: { ...n.mask, art } } as VNode; }
  if (n.kind === 'text') {
    const spans = same(n.spans, n.spans.map((s) => { const fill = f(s.style.fill), stroke = f(s.style.stroke); return fill === s.style.fill && stroke === s.style.stroke ? s : { ...s, style: { ...s.style, fill, stroke } }; }));
    if (spans !== n.spans) out = { ...out, spans } as VNode;
  }
  if (n.kind === 'group' && n.livePaint) {
    const fills = same(n.livePaint.fills, n.livePaint.fills.map((x) => { const paint = f(x.paint); return paint === x.paint ? x : { ...x, paint }; }));
    if (fills !== n.livePaint.fills) out = { ...out, livePaint: { ...n.livePaint, fills } } as VNode;
  }
  if ('children' in n) { const was = n.children as VNode[], children = same(was, was.map((c) => mapNode(c, f))); if (children !== was) out = { ...out, children } as VNode; }
  return out;
}

/** Every paint of the document through `f`: objects and their masks, type, symbols and pattern tiles. What does not change keeps its identity. */
export function mapPaints(doc: Doc, f: (p: Paint) => Paint): Doc {
  return {
    ...doc,
    layers: same(doc.layers, doc.layers.map((l) => mapNode(l, f) as typeof l)),
    symbols: same(doc.symbols, doc.symbols.map((s) => { const art = mapNode(s.art, f); return art === s.art ? s : { ...s, art }; })),
    patterns: same(doc.patterns, doc.patterns.map((p) => { const art = mapNode(p.art, f); return art === p.art ? p : { ...p, art }; })),
  };
}

/** What a paint looks like now, with no link to the swatches in `gone`, for the uses of swatches about to be deleted. */
export function unlinked(doc: Doc, gone: ReadonlySet<string>): (p: Paint) => Paint {
  return (p) => {
    if ((p.type !== 'color' && p.type !== 'gradient') || !p.swatch || !gone.has(p.swatch)) return p;
    const now = resolvePaint(doc, p);
    if (now.type === 'color') return { type: 'color', color: now.color };
    return now.type === 'gradient' ? { type: 'gradient', gradient: now.gradient } : p;
  };
}
