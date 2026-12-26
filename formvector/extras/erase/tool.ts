import { drawSnapMark, snapOption } from '../../tools/snap-ends';
import { allNodes, isLocked, isVisible, type Doc, type Engine, type ExtraTool, type OptionSpec, type Pt, type ToolContext, type VNode } from '../core';
import { loadSettings, saveSettings } from '../settings';
import { ERASE_MODES, type EraseMode } from './erase';
import { sizeRing } from '../../tools/live-stroke';
import { eraseStart, LiveErase } from './live';
import { brushIn } from '../vbrush/node';

const KEY = 'formvector.strokeEraser';
export const eraserSettings = loadSettings(KEY, { size: 16, mode: 'all' as string });
const save = (): void => saveSettings(KEY, eraserSettings);

const T = { on: false, live: null as LiveErase | null, last: { x: 0, y: 0 } as Pt, hover: null as Pt | null };
const modeNow = (): EraseMode => ERASE_MODES.find(([id]) => id === eraserSettings.mode)?.[0] ?? 'all';

function pool(doc: Doc, mode: EraseMode, picked: Set<string>): VNode[] {
  const nodes = allNodes(doc), inner = new Set(nodes.flatMap((n) => (n.kind === 'compound' ? n.children.map((c) => c.id) : [])));
  return nodes.filter((n) => {
    if (inner.has(n.id) || n.hidden || n.locked || !isVisible(doc, n.id) || isLocked(doc, n.id)) return false;
    if (mode === 'picked' && !picked.has(n.id)) return false;
    if (n.kind === 'stroke' || brushIn(n)) return mode !== 'fills';
    if (n.kind === 'path') return !n.guide && (mode === 'all' || mode === 'fills' || mode === 'picked');
    return n.kind === 'compound' && (mode === 'all' || mode === 'fills' || mode === 'picked');
  });
}

const startAt = (ctx: ToolContext, p: Pt): { p: Pt; on: boolean } => {
  const mode = modeNow();
  return eraseStart(ctx, p, mode, (doc) => pool(doc, mode, new Set(ctx.engine.selectedIds())));
};

function startLive(e: Engine, size: number, mode: EraseMode): LiveErase | null {
  if (!e.doc) return null;
  const all = pool(e.doc, mode, new Set(e.selectedIds()));
  return new LiveErase(e, { name: 'Eraser', size, whole: mode === 'whole', lines: all.filter((n) => brushIn(n)), shapes: all.filter((n) => !brushIn(n)) });
}

export function eraseAlong(e: Engine, trail: Pt[], size: number, mode: EraseMode): boolean {
  const live = trail.length ? startLive(e, size, mode) : null;
  if (!live) return false;
  trail.forEach((p) => live.add(p));
  return live.commit();
}

function options(e: Engine): OptionSpec[] {
  return [
    { kind: 'title', text: 'Eraser' },
    { kind: 'select', label: 'Erase', choices: ERASE_MODES.map(([id, label]) => ({ id, label })), get: () => eraserSettings.mode, set: (v) => { eraserSettings.mode = v; save(); e.emit('options', null); } },
    { kind: 'range', label: 'Size', min: 1, max: 500, unit: 'pt', get: () => eraserSettings.size, set: (v) => { eraserSettings.size = v; save(); e.emit('options', null); } },
    snapOption(e),
  ];
}

export const strokeEraserTool: ExtraTool = {
  id: 'strokeEraser', label: 'Stroke Eraser Tool', group: 'eraser', order: 46.5, shortcut: 'Shift+Z',
  acts: ['stroke', 'path', 'compound'],
  icon: () => 'xStrokeEraser',
  hint: () => 'Drag over brush strokes and fills to cut them; Erase sets what is cut. [ and ] change the size.',
  cursor: () => 'none',
  options,
  hover: (ctx, p) => { T.hover = p?.doc ?? null; ctx.redraw(); },
  down: (ctx, p) => {
    const mode = modeNow();
    T.on = true; T.hover = p.doc; T.last = p.doc;
    if (mode === 'picked' && !ctx.engine.hasSelection) ctx.engine.notice('Pick lines or fills first: Cut Picked erases only those.', 'info');
    else { const at = startAt(ctx, p.doc).p; T.live = startLive(ctx.engine, eraserSettings.size, mode); T.live?.add(at); }
    ctx.redraw();
  },
  move: (ctx, p) => {
    T.hover = p.doc;
    if (T.on && Math.hypot(p.doc.x - T.last.x, p.doc.y - T.last.y) * ctx.view().zoom >= 1.5) { T.live?.add(p.doc); T.last = p.doc; }
    ctx.redraw();
  },
  up: (ctx, p) => { T.on = false; if (p.doc.x !== T.last.x || p.doc.y !== T.last.y) T.live?.add(p.doc); T.live?.commit(); T.live = null; ctx.redraw(); },
  cancel: (ctx) => { T.on = false; T.live?.cancel(); T.live = null; ctx.redraw(); },
  deactivate: () => { T.on = false; T.live?.cancel(); T.live = null; T.hover = null; },
  keydown: (ctx, ev) => {
    if (ev.key !== '[' && ev.key !== ']') return false;
    if (T.on) return true;
    eraserSettings.size = Math.max(1, Math.min(500, eraserSettings.size + (ev.key === ']' ? 2 : -2)));
    save(); ctx.engine.emit('options', null); ctx.redraw();
    return true;
  },
  overlay: (ctx, g) => {
    sizeRing(ctx, g, T.hover, eraserSettings.size, true);
    if (T.hover && !T.on) { const at = startAt(ctx, T.hover); if (at.on) drawSnapMark(ctx, g, at.p); }
  },
};
