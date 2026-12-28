// The Style Palette panel: the document's brush, stamp and tile styles as thumbnails, as FormMorpheus 0.90.0's Palette showed
// them. A click on a style picks it, its settings show below, and Apply to Stroke or Apply to Fill links the selection
// to it; a click on a kind under New Style makes a style of that kind and links the selection to it at once. Editing
// a setting repaints every stroke and fill linked to the style.
import { freeName } from '../../engine/doc';
import { findNode, type Doc, type Engine, type ExtraPanel, type OptionSpec, type RGB } from '../core';
import { strokeMode, vstrokeOf } from '../vbrush/node';
import { vt } from '../../i18n/text';
import { partsFromSelection, stampFromSelection } from '../palette/panel';
import { addStyle, applyStyle, deleteStyle, fillsWith, nodesUsingStyle, patchStyle, setParam, styleById, stylesOf, styleUse } from './store';
import { BOIL_PARAMS, lineBoilEnabled, pcolor, pnum, styleKind, styleKinds, type BrushStyle, type StyleParam } from './kinds';
import { isFillStyle, isLineStyle } from './line';
import { dropMyStyle, keepMyStyle, myStyle, myStyles, withMyStyle } from './mine';
import { kindThumb, styleThumb } from './thumb';

const S = { style: '' };

const style = (d: Doc | null): BrushStyle | null => (d && S.style ? styleById(d, S.style) ?? null : null);

const hexOf = (c: RGB): string => `#${[c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
const rgbOf = (h: string): RGB => { const v = parseInt(h.replace('#', '').slice(0, 6), 16) || 0; return { r: (v >> 16) & 255, g: (v >> 8) & 255, b: v & 255 }; };

/** Whether any of `ids` draws a line: a Vector Brush stroke, or an object with a visible stroke. A new stamp style goes
 *  on the fill of objects that have none. */
function stroked(d: Doc, ids: string[]): boolean {
  return ids.some((id) => { const n = findNode(d, id); return !!n && (n.kind === 'stroke' || !!vstrokeOf(n) || n.ap.items.some((i) => i.kind === 'stroke' && i.visible && i.paint.type !== 'none')); });
}

/** An edit of a style, which the copy My Styles keeps of it follows. With a `mergeKey` it joins the step before it for the same thing. */
function change(e: Engine, id: string, label: string, fn: (d: Doc) => Doc, mergeKey?: string): void {
  e.edit(label, fn, { merge: mergeKey !== undefined, mergeKey });
  const s = myStyle(id) && styleById(e.doc, id);
  if (s) keepMyStyle(s);
}

function paramSpecs(e: Engine): OptionSpec[] {
  const out: OptionSpec[] = [];
  for (const k of styleKinds()) for (const p of k.params as StyleParam[]) {
    const boil = BOIL_PARAMS.includes(p.id);
    const when = (): boolean => style(e.doc)?.kind === k.id && (!boil || lineBoilEnabled());
    const write = (v: number | string): void => { const s = style(e.doc); if (s) change(e, s.id, 'Custom Style Options', (d) => setParam(d, s.id, p.id, v), `${s.id}:${p.id}`); };
    if (p.type === 'color') out.push({ kind: 'color', label: p.label, when, get: () => { const s = style(e.doc); return rgbOf(s ? pcolor(s, p.id, String(p.def)) : String(p.def)); }, set: (c) => write(hexOf(c)) });
    else if (p.min === 0 && p.max === 1) out.push({ kind: 'toggle', label: p.label, when, get: () => { const s = style(e.doc); return (s ? pnum(s, p.id, Number(p.def)) : Number(p.def)) > 0; }, set: (v) => write(v ? 1 : 0) });
    else out.push({ kind: 'range', label: p.label, min: p.min ?? 0, max: p.max ?? 100, step: p.step, when, get: () => { const s = style(e.doc); return s ? pnum(s, p.id, Number(p.def)) : Number(p.def); }, set: (v) => write(v) });
  }
  return out;
}

function options(e: Engine): OptionSpec[] {
  const doc = (): Doc | null => e.doc;
  const hasStyle = (): boolean => !!style(doc());
  const sel = (): string[] => e.targetIds();
  const need = (): boolean => { if (sel().length) return true; e.notice('Select objects first.', 'info'); return false; };
  const lineable = (): boolean => isLineStyle(style(doc()) ?? undefined);
  const fillable = (): boolean => fillsWith(style(doc()) ?? undefined);
  const items = (): Array<{ id: string; label: string; svg: string }> => { const d = doc(), use = d ? styleUse(d) : new Map<string, number>(); return stylesOf(d).map((s) => ({ id: s.id, label: `${s.name} (${use.get(s.id) ?? 0})`, svg: styleThumb(s) })); };
  const kinds = styleKinds().map((k) => ({ id: k.id, label: k.label, svg: kindThumb(k.id) }));
  const kindChoices = styleKinds().map((k) => ({ id: k.id, label: k.label }));
  const start = (add: (d: Doc) => { doc: Doc; id: string }): void => {
    const ids = sel();
    let id = '';
    e.edit('New Custom Style', (d) => {
      const r = add(d);
      id = r.id;
      const s = styleById(r.doc, id);
      return ids.length && s ? applyStyle(r.doc, ids, id, styleKind(s.kind)?.tile || (isLineStyle(s) && (stroked(r.doc, ids) || !isFillStyle(s))) ? 'line' : 'fill') : r.doc;
    });
    S.style = id;
    e.emit('options', null);
  };
  const make = (kind: string): void => { const have = stylesOf(doc()), name = freeName((n) => `${vt(styleKind(kind)?.label ?? 'Style')} ${n}`, have.length + 1, have.map((s) => s.name)); start((d) => addStyle(d, kind, name)); };
  const mine = (): Array<{ id: string; label: string; svg: string }> => myStyles().filter((s) => !styleById(doc(), s.id)).map((s) => ({ id: s.id, label: s.name, svg: styleThumb(s) }));
  const useMine = (id: string): void => start((d) => ({ doc: withMyStyle(d, id), id }));  return [
    { kind: 'tiles', label: 'Document styles', items, get: () => (hasStyle() ? S.style : ''), set: (v) => { S.style = S.style === v ? '' : v; e.emit('options', null); }, empty: 'No styles yet: pick a kind under New Style.' },
    { kind: 'button', label: 'Apply to Stroke', icon: 'xStyle', when: lineable, run: () => { if (need()) e.edit('Apply Custom Style', (d) => applyStyle(d, sel(), S.style, 'line')); } },
    { kind: 'button', label: 'Apply to Fill', icon: 'xPalette', when: fillable, run: () => { if (!need()) return; const s = style(doc()); e.edit('Apply Custom Style', (d) => applyStyle(d, sel(), S.style, s && isFillStyle(s) ? 'fill' : 'line')); } },
    { kind: 'button', label: 'Remove from Fill', when: () => isFillStyle(style(doc()) ?? undefined), run: () => { if (need()) e.edit('Apply Custom Style', (d) => applyStyle(d, sel(), null, 'fill')); } },
    { kind: 'button', label: 'Select Styled', when: hasStyle, run: () => { const d = doc(); if (d) e.select(nodesUsingStyle(d, S.style)); } },
    { kind: 'select', label: 'Kind', when: hasStyle, choices: kindChoices, get: () => style(doc())?.kind ?? '', set: (v) => { const s = style(doc()); if (s) change(e, s.id, 'Custom Style Options', (d) => patchStyle(d, s.id, { kind: v })); } },
    ...paramSpecs(e),
    { kind: 'button', label: 'Stamp from Selection', when: () => style(doc())?.kind === 'stamp-art', run: () => { const s = style(doc()), art = stampFromSelection(e); if (!s) return; if (!art) { e.notice('Select shapes to use as the stamp.', 'info'); return; } const parts = strokeMode.node ? partsFromSelection(e) : null; change(e, s.id, 'Stamp from Selection', (d) => patchStyle(d, s.id, parts ? { art, parts } : { art })); } },
    { kind: 'toggle', label: 'Keep in My Styles', when: hasStyle, get: () => !!myStyle(S.style), set: (v) => { const s = style(doc()); if (!s) return; if (!v) dropMyStyle(s.id); else if (!keepMyStyle(s)) e.notice('Not kept for other drawings: the storage is full.', 'error'); e.emit('options', null); } },
    { kind: 'button', label: 'Delete Style', when: hasStyle, run: () => { const id = S.style; e.edit('Delete Custom Style', (d) => deleteStyle(d, id)); S.style = ''; e.emit('options', null); } },
    { kind: 'tiles', label: 'My Styles', items: mine, get: () => '', set: useMine, when: () => mine().length > 0 },
    { kind: 'title', text: 'New Style' },
    { kind: 'tiles', label: 'Kinds', items: () => kinds, get: () => '', set: make },
  ];
}

export const stylesPanel: ExtraPanel = {
  id: 'styles', label: 'Style Palette', icon: 'xStyle', shortcut: 'Alt+Mod+Y',
  acts: ['path', 'compound', 'shape', 'stroke', 'text', 'group'],
  hint: 'Brush, stamp and pattern styles kept in the document. Pick a kind under New Style to make one and give it to the selection; editing a style repaints everything that uses it.',
  options,
};
