// Copy and paste carry the custom styles the copied nodes use, as the engine carries their swatches and patterns.
import { registerClipboardExt } from '../../engine/clipboard';
import { walk } from '../../engine/doc';
import type { Doc, VNode } from '../core';
import { vstrokeOf } from '../vbrush/node';
import { fillStyleOf, lineStyleOf } from './line';
import type { BrushStyle } from './kinds';
import { STYLES_KEY, stylesOf, withStyles } from './list';

function used(doc: Doc, nodes: readonly VNode[]): BrushStyle[] | undefined {
  const all = stylesOf(doc);
  if (!all.length) return undefined;
  const ids = new Set<string>(), pats = new Set<string>();
  walk([...nodes], (n) => {
    for (const b of [vstrokeOf(n)?.bstyle ?? lineStyleOf(n), fillStyleOf(n)]) if (b) ids.add(b);
    for (const q of [...n.ap.items.map((i) => i.paint), ...(n.kind === 'text' ? n.spans.flatMap((s) => [s.style.fill, s.style.stroke]) : [])]) if (q.type === 'pattern') pats.add(q.pattern);
  });
  const out = all.filter((s) => ids.has(s.id) || (!!s.pattern && pats.has(s.pattern)));
  return out.length ? out : undefined;
}

registerClipboardExt({
  key: STYLES_KEY,
  collect: used,
  merge: (doc, data) => {
    const have = stylesOf(doc), list = Array.isArray(data) ? (data as BrushStyle[]) : [];
    const missing = list.filter((s) => !have.some((x) => x.id === s.id));
    return missing.length ? withStyles(doc, [...have, ...missing]) : doc;
  },
});
