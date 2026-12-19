import { findNode, updateNodes, type Engine, type ExtraPanel, type OptionSpec, type StrokeNode, type VNode } from '../core';
import { convertSelected } from '../vbrush/tool';
import { strokePath } from '../vbrush/node';
import { pathfinder } from '../../engine/ops/paths';
import { isPlainPath, pathToStroke, smoothStroke, splitStroke, strokesIn, weldStrokes, widthScaled } from './ops';

const S = { smooth: 50 };

const picked = (e: Engine): StrokeNode[] => (e.doc ? strokesIn(e.doc, e.selectedIds()) : []);

function eachStroke(e: Engine, name: string, f: (s: StrokeNode) => StrokeNode): void {
  const list = picked(e);
  if (!list.length) { e.notice('Select brush strokes first.', 'info'); return; }
  const made = new Map(list.map((s) => [s.id, f(s)]));
  e.edit(name, (d) => updateNodes(d, made.keys(), (n) => made.get(n.id) ?? n));
}

export function weldSelected(e: Engine): boolean {
  const list = picked(e);
  if (list.length !== 2) { e.notice('Select two open brush strokes to weld.', 'info'); return false; }
  const w = weldStrokes(list[0], list[1]);
  if (!w) { e.notice('Select two open brush strokes to weld.', 'info'); return false; }
  return e.edit('Weld', (d) => ({ doc: updateNodes(d, [list[0].id, list[1].id], (n) => (n.id === list[0].id ? w : null)), select: [w.id] }));
}

export function splitSelected(e: Engine): boolean {
  const p = e.current;
  const hit = p ? [...p.anchors].map(([id, set]) => ({ n: findNode(p.doc, id), k: [...set].find((v) => v >= 0) })).find((h) => h.n?.kind === 'stroke' && h.k !== undefined) : null;
  const parts = hit?.n?.kind === 'stroke' && hit.k !== undefined ? splitStroke(hit.n, hit.k) : null;
  if (!hit?.n || !parts) { e.notice('Pick one inner point of a brush stroke with Direct Selection, then split.', 'info'); return false; }
  const id = hit.n.id;
  return e.edit('Split', (d) => ({ doc: updateNodes(d, [id], () => parts as VNode[]), select: parts.map((s) => s.id) }));
}

export function mergeSelected(e: Engine): boolean {
  const doc = e.doc, ids = e.targetIds();
  const list = picked(e);
  if (!doc || ids.length < 2 || !list.length) { e.notice('Select brush strokes first.', 'info'); return false; }
  const outlines = new Map(list.map((s) => [s.id, strokePath(s, doc)]));
  return e.edit('Merge', (d) => { const r = pathfinder(updateNodes(d, outlines.keys(), (n) => outlines.get(n.id) ?? n), ids, 'unite', false); return { doc: r.doc, select: r.ids.length ? r.ids : undefined }; });
}

export function convertToStrokes(e: Engine): number {
  const doc = e.doc;
  if (!doc) return 0;
  const made = new Map<string, StrokeNode>();
  for (const id of e.selectedIds()) { const n = findNode(doc, id); if (isPlainPath(n)) { const s = pathToStroke(n); if (s) made.set(id, s); } }
  if (!made.size) { e.notice('Select paths to convert to brush strokes.', 'info'); return 0; }
  e.edit('Convert to Stroke', (d) => ({ doc: updateNodes(d, made.keys(), (n) => made.get(n.id) ?? n), select: [...made.values()].map((s) => s.id) }));
  return made.size;
}

function options(e: Engine): OptionSpec[] {
  return [
    { kind: 'title', text: 'Brush Strokes' },
    { kind: 'range', label: 'Smoothing', min: 0, max: 100, unit: '%', get: () => S.smooth, set: (v) => { S.smooth = v; e.emit('options', null); } },
    { kind: 'button', label: 'Smooth Lines', icon: 'xSmoothLine', run: () => eachStroke(e, 'Smooth Lines', (s) => smoothStroke(s, Math.max(0.05, S.smooth / 100))) },
    { kind: 'button', label: 'Thicker', icon: 'xThicker', run: () => eachStroke(e, 'Thicker', (s) => widthScaled(s, 1.25)) },
    { kind: 'button', label: 'Thinner', icon: 'xThinner', run: () => eachStroke(e, 'Thinner', (s) => widthScaled(s, 0.8)) },
    { kind: 'button', label: 'Weld', icon: 'xWeld', run: () => { weldSelected(e); } },
    { kind: 'button', label: 'Split', icon: 'xSplit', run: () => { splitSelected(e); } },
    { kind: 'button', label: 'Merge', icon: 'xMerge', run: () => { mergeSelected(e); } },
    { kind: 'button', label: 'Convert to Path', icon: 'xToPath', run: () => { convertSelected(e); } },
    { kind: 'button', label: 'Convert to Stroke', icon: 'xToStroke', run: () => { convertToStrokes(e); } },
  ];
}

export const strokeActionsPanel: ExtraPanel = {
  id: 'brush-strokes', label: 'Brush Strokes', icon: 'xVectorBrush', shortcut: 'Alt+Mod+K',
  acts: ['stroke', 'path', 'compound', 'shape'],
  hint: 'Smooth, widen, narrow, weld and split brush strokes, or turn them into paths and back.',
  options,
};
