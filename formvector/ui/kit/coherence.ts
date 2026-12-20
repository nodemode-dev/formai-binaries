import { canConvertToPath, type Engine, type VNode } from '../../engine';
import { actsOf, kindsOf, type ActKind, type Tool } from '../../tools/registry';
import { convertSelected, convertToStrokes, isVStroke } from '../../extras';
import { t, tf } from './host';

export interface Fit {
  ok: boolean;
  hint: string;
  convert: { label: string; icon: string; run: () => void } | null;
}

const WORDS: Partial<Record<ActKind | 'stroke', string>> = {
  path: 'paths', compound: 'compound paths', shape: 'live shapes', text: 'text', image: 'pictures', symbol: 'symbols',
  group: 'groups', blend: 'blends', envelope: 'envelopes', mesh: 'gradient meshes', repeat: 'repeats', stroke: 'brush strokes',
};

function leaves(nodes: readonly VNode[]): VNode[] {
  const out: VNode[] = [];
  const dig = (n: VNode): void => {
    if (n.hidden || n.locked) return;
    out.push(n);
    if ((n.kind === 'group' || n.kind === 'layer') && 'children' in n) for (const c of n.children as VNode[]) dig(c);
  };
  for (const n of nodes) dig(n);
  return out;
}

function named(acts: readonly ActKind[]): string {
  const words = [...new Set(acts.map((k) => WORDS[k]).filter((w): w is string => !!w))].map((w) => t(w));
  return words.length > 3 ? `${words.slice(0, 3).join(', ')}, …` : words.join(', ');
}

/** Whether `tool` can act on the open drawing now: the selection when there is one, else what can be edited on its layers. */
export function fitOf(engine: Engine, tool: Tool): Fit {
  const acts = actsOf(tool.id), doc = engine.doc;
  const ok: Fit = { ok: true, hint: '', convert: null };
  if (!doc || acts.includes('view')) return ok;
  const layer = doc.layers.find((l) => l.id === engine.activeLayer);
  if (acts.includes('canvas')) {
    if (layer?.locked) return { ok: false, hint: t('The object layer is locked. Unlock it in the Objects panel to draw on it.'), convert: null };
    if (layer?.hidden) return { ok: false, hint: t('The object layer is hidden. Show it in the Objects panel to draw on it.'), convert: null };
    return ok;
  }
  const picked = engine.selected();
  const pool = picked.length ? leaves(picked) : leaves(doc.layers);
  if (!pool.length) return { ok: false, hint: tf('Nothing to work on yet: {tool} acts on {kinds}. Draw something first.', { tool: t(tool.label), kinds: named(acts) }), convert: null };
  const fits = (n: VNode): boolean => kindsOf(n).some((k) => acts.includes(k));
  if (pool.some(fits)) return ok;
  const where = picked.length ? t('the selection') : t('this drawing');
  const hint = tf('{tool} acts on {kinds}; {where} has none.', { tool: t(tool.label), kinds: named(acts), where });
  const toPath = pool.filter((n) => canConvertToPath(n) || isVStroke(n));
  if (toPath.length && acts.includes('path')) {
    return {
      ok: false, hint,
      convert: { label: t('Convert to Path'), icon: 'xToPath', run: () => { if (!picked.length) engine.select(toPath.map((n) => n.id)); convertSelected(engine); } },
    };
  }
  const toStroke = pool.filter((n) => n.kind === 'path' && !n.live);
  if (toStroke.length && (acts as readonly string[]).includes('stroke')) {
    return {
      ok: false, hint,
      convert: { label: t('Convert to Stroke'), icon: 'xToStroke', run: () => { if (!picked.length) engine.select(toStroke.map((n) => n.id)); convertToStrokes(engine); } },
    };
  }
  return { ok: false, hint, convert: null };
}
