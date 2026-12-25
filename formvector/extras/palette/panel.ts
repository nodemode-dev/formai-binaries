import { pathBounds, toSvgD, transformPath } from '../../engine/geometry';
import { nodePath } from '../../engine/bounds';
import { freeName } from '../../engine/doc';
import { hex, rgb, toRgb, type Doc, type Engine, type ExtraPanel, type OptionSpec, type PathData, type VNode } from '../core';
import { vf } from '../../i18n/text';
import type { StampPart } from '../styles/kinds';
import { deleteSwatchRelink, editLinkedSwatch, linkSelection, nodesUsingSwatch, paletteEntries, paletteFromArt, paletteGroups, swatchUse } from './ops';
function asPathOf(n: VNode): PathData {
  if (n.kind === 'path') return n.d;
  if (n.kind === 'compound') return n.children.flatMap((c) => c.d);
  if (n.kind === 'group' || n.kind === 'layer') return n.children.flatMap(asPathOf);
  return nodePath(n) ?? [];
}

const S = { group: '', entry: '', relink: 'unlink' };

const entries = (d: Doc | null) => (d ? paletteEntries(d, S.group || null) : []);
const entry = (d: Doc | null) => (d ? d.swatches.find((s) => s.id === S.entry) ?? null : null);

export function stampFromSelection(e: Engine): string | null {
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

function options(e: Engine): OptionSpec[] {
  const doc = (): Doc | null => e.doc;
  const groups = (): ReadonlyArray<{ id: string; label: string }> => [{ id: '', label: 'All global swatches' }, ...(doc() ? paletteGroups(doc() as Doc) : []).map((g) => ({ id: g, label: g }))];
  const entryChoices = (): ReadonlyArray<{ id: string; label: string }> => { const d = doc(), use = d ? swatchUse(d) : new Map<string, number>(); return [{ id: '', label: 'None' }, ...entries(d).map((s) => ({ id: s.id, label: `${s.name} (${use.get(s.id) ?? 0})` }))]; };
  const relinkChoices = (): ReadonlyArray<{ id: string; label: string }> => [{ id: 'unlink', label: 'Keep their color' }, ...entries(doc()).filter((s) => s.id !== S.entry).map((s) => ({ id: s.id, label: s.name }))];
  const hasEntry = (): boolean => !!entry(doc());
  const sel = (): string[] => e.targetIds();
  const need = (): boolean => { if (sel().length) return true; e.notice('Select objects first.', 'info'); return false; };
  return [
    { kind: 'title', text: 'Linked Palette' },
    { kind: 'select', label: 'Palette', choices: groups(), live: groups, get: () => S.group, set: (v) => { S.group = v; e.emit('options', null); } },
    { kind: 'select', label: 'Entry', choices: entryChoices(), live: entryChoices, get: () => (hasEntry() ? S.entry : ''), set: (v) => { S.entry = v; e.emit('options', null); } },
    { kind: 'color', label: 'Color', when: () => entry(doc())?.paint.type === 'color', get: () => { const p = entry(doc())?.paint; return p?.type === 'color' ? toRgb(p.color) : { r: 0, g: 0, b: 0 }; }, set: (c) => { const id = S.entry; e.edit('Edit Linked Color', (d) => editLinkedSwatch(d, id, { type: 'color', color: rgb(c.r, c.g, c.b) }), { merge: true, mergeKey: id }); } },
    { kind: 'button', label: 'Palette from Selection', icon: 'xPalette', run: () => { if (!need()) return; const d0 = doc(), name = freeName((n) => vf('Palette {n}', { n }), (d0 ? paletteGroups(d0).length : 0) + 1, d0?.swatches.map((s) => s.group) ?? []); e.edit('Palette from Selection', (d) => paletteFromArt(d, sel(), name).doc); S.group = name; e.emit('options', null); } },
    { kind: 'button', label: 'Link Fill', when: hasEntry, run: () => { if (need()) e.edit('Link Fill', (d) => linkSelection(d, sel(), S.entry, 'fill')); } },
    { kind: 'button', label: 'Link Stroke', when: hasEntry, run: () => { if (need()) e.edit('Link Stroke', (d) => linkSelection(d, sel(), S.entry, 'stroke')); } },
    { kind: 'button', label: 'Select Linked', when: hasEntry, run: () => { const d = doc(); if (d) e.select(nodesUsingSwatch(d, S.entry)); } },
    { kind: 'select', label: 'On delete', when: hasEntry, choices: relinkChoices(), live: relinkChoices, get: () => S.relink, set: (v) => { S.relink = v; } },
    { kind: 'button', label: 'Delete Entry', when: hasEntry, run: () => { const id = S.entry, to = S.relink; e.edit('Delete Swatch', (d) => deleteSwatchRelink(d, id, to)); S.entry = ''; S.relink = 'unlink'; e.emit('options', null); } },
  ];
}

export const linkedPalettePanel: ExtraPanel = {
  id: 'linked-palette', label: 'Linked Palette', icon: 'xPalette', shortcut: 'Alt+Mod+L',
  acts: ['path', 'compound', 'shape', 'stroke', 'text', 'group'],
  hint: 'Global swatches as a linked palette: editing an entry repaints every object linked to it. Brush, stamp and pattern styles are in the Style Palette.',
  options,
};
