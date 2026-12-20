import { pathBounds, toSvgD, transformPath } from '../../engine/geometry';
import { nodePath } from '../../engine/bounds';
import { hex, rgb, toRgb, type Doc, type Engine, type ExtraPanel, type OptionSpec, type PathData, type RGB, type VNode } from '../core';
import { strokeMode } from '../vbrush/node';
import { vf, vt } from '../../i18n/text';
import type { StampPart } from '../styles/kinds';
import { addStyle, applyStyle, deleteStyle, nodesUsingStyle, patchStyle, setParam, styleById, stylesOf, styleUse } from '../styles/store';
import { pcolor, pnum, styleKind, styleKinds, type StyleParam } from '../styles/kinds';
import { deleteSwatchRelink, editLinkedSwatch, linkSelection, nodesUsingSwatch, paletteEntries, paletteFromArt, paletteGroups, swatchUse } from './ops';
function asPathOf(n: VNode): PathData {
  if (n.kind === 'path') return n.d;
  if (n.kind === 'compound') return n.children.flatMap((c) => c.d);
  if (n.kind === 'group' || n.kind === 'layer') return n.children.flatMap(asPathOf);
  return nodePath(n) ?? [];
}

const S = { group: '', entry: '', relink: 'unlink', style: '', newKind: 'tapered' };

const entries = (d: Doc | null) => (d ? paletteEntries(d, S.group || null) : []);
const entry = (d: Doc | null) => (d ? d.swatches.find((s) => s.id === S.entry) ?? null : null);
const style = (d: Doc | null) => (d && S.style ? styleById(d, S.style) ?? null : null);

const hexOf = (c: RGB): string => `#${[c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
const rgbOf = (h: string): RGB => { const v = parseInt(h.replace('#', '').slice(0, 6), 16) || 0; return { r: (v >> 16) & 255, g: (v >> 8) & 255, b: v & 255 }; };

function stampFromSelection(e: Engine): string | null {
  const doc = e.doc;
  if (!doc) return null;
  const d: PathData = [];
  for (const n of e.selected()) d.push(...asPathOf(n));
  if (!d.length) return null;
  const b = pathBounds(d), k = 1 / Math.max(b.w, b.h, 1e-6);
  return toSvgD(transformPath(d, [k, 0, 0, k, -(b.x + b.w / 2) * k, -(b.y + b.h / 2) * k]), 4);
}

function colorOf(n: VNode): string | undefined {
  const it = n.ap.items.find((i) => i.visible && i.paint.type === 'color' && (i.kind === 'fill' || n.kind !== 'stroke'));
  return it && it.paint.type === 'color' ? hex(it.paint.color) : undefined;
}

function leavesOf(n: VNode): VNode[] {
  if (n.kind === 'group' || n.kind === 'layer') return n.children.flatMap(leavesOf);
  return [n];
}

export function partsFromSelection(e: Engine): StampPart[] | null {
  const doc = e.doc;
  if (!doc) return null;
  const items = e.selected().flatMap(leavesOf).map((n) => ({ d: asPathOf(n), color: colorOf(n) })).filter((x) => x.d.length);
  const all = items.flatMap((x) => x.d);
  if (!all.length) return null;
  const b = pathBounds(all), k = 1 / Math.max(b.w, b.h, 1e-6), m: [number, number, number, number, number, number] = [k, 0, 0, k, -(b.x + b.w / 2) * k, -(b.y + b.h / 2) * k];
  return items.slice(0, 200).map((x) => ({ d: toSvgD(transformPath(x.d, m), 4), ...(x.color ? { color: x.color } : {}) }));
}

function paramSpecs(e: Engine): OptionSpec[] {
  const out: OptionSpec[] = [];
  for (const k of styleKinds()) for (const p of k.params as StyleParam[]) {
    const when = (): boolean => style(e.doc)?.kind === k.id;
    const write = (v: number | string): void => { const s = style(e.doc); if (s) e.edit('Custom Style Options', (d) => setParam(d, s.id, p.id, v), { merge: true }); };
    if (p.type === 'color') out.push({ kind: 'color', label: p.label, when, get: () => { const s = style(e.doc); return rgbOf(s ? pcolor(s, p.id, String(p.def)) : String(p.def)); }, set: (c) => write(hexOf(c)) });
    else if (p.min === 0 && p.max === 1) out.push({ kind: 'toggle', label: p.label, when, get: () => { const s = style(e.doc); return (s ? pnum(s, p.id, Number(p.def)) : Number(p.def)) > 0; }, set: (v) => write(v ? 1 : 0) });
    else out.push({ kind: 'range', label: p.label, min: p.min ?? 0, max: p.max ?? 100, step: p.step, when, get: () => { const s = style(e.doc); return s ? pnum(s, p.id, Number(p.def)) : Number(p.def); }, set: (v) => write(v) });
  }
  return out;
}

function options(e: Engine): OptionSpec[] {
  const doc = (): Doc | null => e.doc;
  const groups = (): ReadonlyArray<{ id: string; label: string }> => [{ id: '', label: 'All global swatches' }, ...(doc() ? paletteGroups(doc() as Doc) : []).map((g) => ({ id: g, label: g }))];
  const entryChoices = (): ReadonlyArray<{ id: string; label: string }> => { const d = doc(), use = d ? swatchUse(d) : new Map<string, number>(); return [{ id: '', label: 'None' }, ...entries(d).map((s) => ({ id: s.id, label: `${s.name} (${use.get(s.id) ?? 0})` }))]; };
  const relinkChoices = (): ReadonlyArray<{ id: string; label: string }> => [{ id: 'unlink', label: 'Keep their color' }, ...entries(doc()).filter((s) => s.id !== S.entry).map((s) => ({ id: s.id, label: s.name }))];
  const styleChoices = (): ReadonlyArray<{ id: string; label: string }> => { const d = doc(), use = d ? styleUse(d) : new Map<string, number>(); return [{ id: '', label: 'None' }, ...stylesOf(d).map((s) => ({ id: s.id, label: `${s.name} (${use.get(s.id) ?? 0})` }))]; };
  const kindChoices = styleKinds().map((k) => ({ id: k.id, label: k.label }));
  const hasEntry = (): boolean => !!entry(doc());
  const hasStyle = (): boolean => !!style(doc());
  const sel = (): string[] => e.targetIds();
  const need = (): boolean => { if (sel().length) return true; e.notice('Select objects first.', 'info'); return false; };
  return [
    { kind: 'title', text: 'Linked Palette' },
    { kind: 'select', label: 'Palette', choices: groups(), live: groups, get: () => S.group, set: (v) => { S.group = v; e.emit('options', null); } },
    { kind: 'select', label: 'Entry', choices: entryChoices(), live: entryChoices, get: () => (hasEntry() ? S.entry : ''), set: (v) => { S.entry = v; e.emit('options', null); } },
    { kind: 'color', label: 'Color', when: () => entry(doc())?.paint.type === 'color', get: () => { const p = entry(doc())?.paint; return p?.type === 'color' ? toRgb(p.color) : { r: 0, g: 0, b: 0 }; }, set: (c) => { const id = S.entry; e.edit('Edit Linked Color', (d) => editLinkedSwatch(d, id, { type: 'color', color: rgb(c.r, c.g, c.b) }), { merge: true }); } },
    { kind: 'button', label: 'Palette from Selection', icon: 'xPalette', run: () => { if (!need()) return; const name = vf('Palette {n}', { n: (doc() ? paletteGroups(doc() as Doc).length : 0) + 1 }); e.edit('Palette from Selection', (d) => paletteFromArt(d, sel(), name).doc); S.group = name; e.emit('options', null); } },
    { kind: 'button', label: 'Link Fill', when: hasEntry, run: () => { if (need()) e.edit('Link Fill', (d) => linkSelection(d, sel(), S.entry, 'fill')); } },
    { kind: 'button', label: 'Link Stroke', when: hasEntry, run: () => { if (need()) e.edit('Link Stroke', (d) => linkSelection(d, sel(), S.entry, 'stroke')); } },
    { kind: 'button', label: 'Select Linked', when: hasEntry, run: () => { const d = doc(); if (d) e.select(nodesUsingSwatch(d, S.entry)); } },
    { kind: 'select', label: 'On delete', when: hasEntry, choices: relinkChoices(), live: relinkChoices, get: () => S.relink, set: (v) => { S.relink = v; } },
    { kind: 'button', label: 'Delete Entry', when: hasEntry, run: () => { const id = S.entry, to = S.relink; e.edit('Delete Swatch', (d) => deleteSwatchRelink(d, id, to)); S.entry = ''; S.relink = 'unlink'; e.emit('options', null); } },
    { kind: 'title', text: 'Custom Styles' },
    { kind: 'select', label: 'Style', choices: styleChoices(), live: styleChoices, get: () => (hasStyle() ? S.style : ''), set: (v) => { S.style = v; e.emit('options', null); } },
    { kind: 'select', label: 'Kind', when: hasStyle, choices: kindChoices, get: () => style(doc())?.kind ?? '', set: (v) => { const s = style(doc()); if (s) e.edit('Custom Style Options', (d) => patchStyle(d, s.id, { kind: v })); } },
    ...paramSpecs(e),
    { kind: 'button', label: 'Stamp from Selection', when: () => style(doc())?.kind === 'stamp-art', run: () => { const s = style(doc()), art = stampFromSelection(e); if (!s) return; if (!art) { e.notice('Select shapes to use as the stamp.', 'info'); return; } const parts = strokeMode.node ? partsFromSelection(e) : null; e.edit('Stamp from Selection', (d) => patchStyle(d, s.id, parts ? { art, parts } : { art })); } },
    { kind: 'button', label: 'Apply to Selection', when: hasStyle, run: () => { if (need()) e.edit('Apply Custom Style', (d) => applyStyle(d, sel(), S.style)); } },
    { kind: 'button', label: 'Select Styled', when: hasStyle, run: () => { const d = doc(); if (d) e.select(nodesUsingStyle(d, S.style)); } },
    { kind: 'button', label: 'Delete Style', when: hasStyle, run: () => { const id = S.style; e.edit('Delete Custom Style', (d) => deleteStyle(d, id)); S.style = ''; e.emit('options', null); } },
    { kind: 'select', label: 'New style', choices: kindChoices, get: () => S.newKind, set: (v) => { S.newKind = v; } },
    { kind: 'button', label: 'New Style', icon: 'xStyle', run: () => { const k = styleKind(S.newKind), n = stylesOf(doc()).length + 1; let id = ''; e.edit('New Custom Style', (d) => { const r = addStyle(d, S.newKind, `${vt(k?.label ?? 'Style')} ${n}`); id = r.id; return r.doc; }); S.style = id; e.emit('options', null); } },
  ];
}

export const linkedPalettePanel: ExtraPanel = {
  id: 'linked-palette', label: 'Linked Palette', icon: 'xPalette', shortcut: 'Alt+Mod+L',
  acts: ['path', 'compound', 'shape', 'stroke', 'text', 'group'],
  hint: 'Global swatches as a linked palette: editing an entry repaints every object linked to it. Custom styles are kept in the document.',
  options,
};
