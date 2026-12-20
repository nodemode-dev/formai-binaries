import { canConvertToPath, type Engine, type VNode } from '../../engine';
import { actsOf, kindsOf, type ActKind, type Tool } from '../../tools/registry';
import { convertSelected, convertToStrokes, isVStroke } from '../../extras';
import { t, tf } from './host';
import { vlist } from '../../i18n/text';

export interface Fit {
  ok: boolean;
  hint: string;
  convert: { label: string; icon: string; run: () => void } | null;
}

/** Each kind as a plural noun in the app's language, read when the hint is made. */
const WORDS: Partial<Record<ActKind | 'stroke', () => string>> = {
  path: () => t('paths'), compound: () => t('compound paths'), shape: () => t('live shapes'), text: () => t('text objects'),
  image: () => t('images'), symbol: () => t('symbols'), group: () => t('groups'), blend: () => t('blends'),
  envelope: () => t('envelopes'), mesh: () => t('gradient meshes'), repeat: () => t('repeats'), stroke: () => t('brush strokes'),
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

/** The kinds a tool acts on as the language lists them: each word a plural noun with its own row, standing after a colon
 *  in the hint so no language has to inflect it, joined by `Intl.ListFormat`; past three, the first three and "others". */
function named(acts: readonly ActKind[]): string {
  const words = [...new Set(acts.map((k) => WORDS[k]?.()).filter((w): w is string => !!w))];
  return vlist(words.length > 3 ? [...words.slice(0, 3), t('others')] : words);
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
  // whole sentences with the list after a colon: the tool's name and the list stand alone, so word order and case work
  // in every language (Japanese, Korean and Arabic included)
  const vars = { tool: t(tool.label), kinds: named(acts) };
  if (!pool.length) return { ok: false, hint: tf('Nothing to work on yet. {tool} works on: {kinds}. Draw something first.', vars), convert: null };
  const fits = (n: VNode): boolean => kindsOf(n).some((k) => acts.includes(k));
  if (pool.some(fits)) return ok;
  const hint = picked.length ? tf('{tool} works on: {kinds}. The selection has none of them.', vars) : tf('{tool} works on: {kinds}. This drawing has none of them.', vars);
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
