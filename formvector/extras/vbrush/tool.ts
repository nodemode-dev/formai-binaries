import { cssColor } from '../../engine/paint';
import { CURSORS } from '../../ui/cursors';
import { fill, findNode, newId, updateNodes, type Engine, type ExtraTool, type OptionSpec, type Paint, type PathNode, type ToolContext, type ToolPointer, type VNode } from '../core';
import { loadSettings, saveSettings } from '../settings';
import { stylesOf } from '../styles/store';
import { styleKind } from '../styles/kinds';
import { BRUSH_PRESETS, brushShape, centreRing, finishStroke, steadyStep, type SteadyMode } from './outline';
import { snapEnds, SNAP_LEVELS, SNAP_REACH, type SnapLevel } from './snap';
import { isVStroke, makeVStroke, ringsToPath, strokeToAnchors, vstrokeOutline, vstrokeToPath, type VStroke } from './node';

const KEY = 'formvector.vectorBrush';
export const brushSettings = loadSettings(KEY, { preset: 'ink', size: 8, smooth: 45, steady: 'smooth', taper: 15, autoClose: true, autoFill: false, asPaths: false, style: '', snap: 'off' });
const save = (): void => saveSettings(KEY, brushSettings);

interface Draw { on: boolean; pts: number[]; sx: number; sy: number; straight: boolean; mouse: boolean; vp: number; vt: number }
const D: Draw = { on: false, pts: [], sx: 0, sy: 0, straight: false, mouse: false, vp: 1, vt: 0 };
let hoverAt: { x: number; y: number } | null = null;

const zoomOf = (e: Engine): number => e.current?.viewport.zoom ?? 1;
const linePaint = (e: Engine): Paint => (e.strokePaint.type === 'none' ? e.fillPaint : e.strokePaint);
const now = (): number => (typeof performance !== 'undefined' ? performance.now() : Date.now());

export function currentStyleId(e: Engine): string | undefined {
  const id = brushSettings.style;
  return id && stylesOf(e.doc).some((s) => s.id === id && !styleKind(s.kind)?.tile) ? id : undefined;
}

export function convertSelected(e: Engine): number {
  const doc = e.doc;
  if (!doc) return 0;
  const tol = 1.5 / zoomOf(e), made = new Map<string, VNode>();
  for (const id of e.selectedIds()) { const n = findNode(doc, id); if (isVStroke(n)) { const p = vstrokeToPath(n, tol, true, doc); if (p) made.set(id, p); } }
  if (!made.size) { e.notice('Select Vector Brush strokes to convert to paths.', 'info'); return 0; }
  e.edit('Convert to Path', (d) => ({ doc: updateNodes(d, made.keys(), (n) => made.get(n.id) ?? n), select: [...made.values()].map((p) => p.id) }));
  return made.size;
}

function liveGeom(): VStroke {
  const shape = D.straight ? { thin: 0 } : brushShape(brushSettings.preset, brushSettings.taper);
  return { pts: D.pts, size: brushSettings.size, ...shape };
}

function finish(ctx: ToolContext): void {
  const e = ctx.engine, px = 1 / zoomOf(e), size = brushSettings.size;
  D.on = false;
  if (D.pts.length < 3) { ctx.redraw(); return; }
  const done = D.straight ? { pts: D.pts, closed: false } : finishStroke(D.pts, size, Math.max(0.35 * px, size * 0.04), brushSettings.autoClose);
  const shape = D.straight ? { thin: 0 } : brushShape(brushSettings.preset, brushSettings.taper);
  const bstyle = currentStyleId(e);
  const reach = SNAP_REACH[(brushSettings.snap as SnapLevel)] ?? 0;
  const ends = reach > 0 && !done.closed && e.doc ? snapEnds(e.doc, done.pts, reach * px) : done.pts;
  const g: VStroke = { pts: ends.map((v) => Math.round(v * 100) / 100), size, ...shape, ...(done.closed ? { closed: true } : {}), ...(bstyle ? { bstyle } : {}) };
  if (done.closed) delete g.taper;
  const base = { id: newId('p'), opacity: 1, blend: 'normal' as const, ap: { items: [fill(linePaint(e))], effects: [] } };
  const nodes: VNode[] = [];
  if (done.closed && brushSettings.autoFill && e.fillPaint.type !== 'none') nodes.push(e.makePath(ringsToPath([centreRing(g)]), { ap: { items: [fill(e.fillPaint)], effects: [] } }));
  const d = brushSettings.asPaths ? strokeToAnchors(g, 1.5 * px) : null;
  nodes.push(d ? { ...base, kind: 'path', d, rule: 'nonzero' } : makeVStroke(g, base, e.doc));
  e.addNodes(done.closed ? 'Draw Shape' : 'Draw Stroke', nodes, { select: e.options.keepSelected });
  D.pts = [];
  ctx.redraw();
}

function options(e: Engine): OptionSpec[] {
  const set = <K extends keyof typeof brushSettings>(k: K, v: (typeof brushSettings)[K]): void => { brushSettings[k] = v; save(); e.emit('options', null); };
  const styleChoices = (): ReadonlyArray<{ id: string; label: string }> => [{ id: '', label: 'Plain' }, ...stylesOf(e.doc).filter((s) => !styleKind(s.kind)?.tile).map((s) => ({ id: s.id, label: s.name }))];
  return [
    { kind: 'title', text: 'Vector Brush' },
    { kind: 'select', label: 'Preset', choices: BRUSH_PRESETS.map((p) => ({ id: p.id, label: p.label })), get: () => brushSettings.preset, set: (v) => set('preset', v) },
    { kind: 'range', label: 'Size', min: 1, max: 120, unit: 'pt', get: () => brushSettings.size, set: (v) => set('size', v) },
    { kind: 'select', label: 'Steadying', choices: [{ id: 'smooth', label: 'Smooth' }, { id: 'rope', label: 'Rope' }, { id: 'off', label: 'Off' }], get: () => brushSettings.steady, set: (v) => set('steady', v) },
    { kind: 'range', label: 'Smoothing', min: 0, max: 100, unit: '%', get: () => brushSettings.smooth, set: (v) => set('smooth', v), when: () => brushSettings.steady !== 'off' },
    { kind: 'range', label: 'Taper', min: 0, max: 50, unit: '%', get: () => brushSettings.taper, set: (v) => set('taper', v) },
    { kind: 'select', label: 'Brush Style', choices: styleChoices(), live: styleChoices, get: () => currentStyleId(e) ?? '', set: (v) => set('style', v) },
    { kind: 'toggle', label: 'Auto Close', get: () => brushSettings.autoClose, set: (v) => set('autoClose', v) },
    { kind: 'toggle', label: 'Auto Fill', get: () => brushSettings.autoFill, set: (v) => set('autoFill', v) },
    { kind: 'toggle', label: 'Draw as Paths', get: () => brushSettings.asPaths, set: (v) => set('asPaths', v) },
    { kind: 'select', label: 'Snap reach', choices: SNAP_LEVELS.map(([id, label]) => ({ id, label })), get: () => brushSettings.snap, set: (v) => set('snap', v) },
    { kind: 'button', label: 'Convert to Path', icon: 'xToPath', run: () => { convertSelected(e); } },
  ];
}

export const vectorBrushTool: ExtraTool = {
  id: 'vectorBrush', label: 'Vector Brush Tool', group: 'brush', order: 46, shortcut: 'Shift+F',
  acts: ['canvas', 'path', 'stroke'],
  icon: () => 'xVectorBrush',
  hint: () => 'Drag to draw a brush stroke that stays a stroke: its width follows the pen, and Convert to Path turns it into a path. Shift draws a straight line, [ and ] change the size.',
  cursor: () => CURSORS.pencil,
  options,
  hover: (ctx, p) => { hoverAt = p?.doc ?? null; ctx.redraw(); },
  down: (ctx, p: ToolPointer) => {
    D.on = true; D.straight = p.shift; D.sx = p.doc.x; D.sy = p.doc.y;
    D.mouse = p.pressure === 0.5 || p.pressure === 0 || p.pressure === 1; D.vp = 1; D.vt = now();
    D.pts = [p.doc.x, p.doc.y, D.mouse ? 1 : p.pressure];
    ctx.redraw();
  },
  move: (ctx, p) => {
    hoverAt = p.doc;
    if (!D.on) return;
    if (D.straight) { D.pts = [D.pts[0], D.pts[1], 1, p.doc.x, p.doc.y, 1]; ctx.redraw(); return; }
    const px = 1 / zoomOf(ctx.engine), prevX = D.sx, prevY = D.sy, sp = { x: D.sx, y: D.sy };
    steadyStep(sp, p.doc.x, p.doc.y, brushSettings.smooth / 100, brushSettings.steady as SteadyMode, px);
    D.sx = sp.x; D.sy = sp.y;
    const n = D.pts.length;
    if (Math.hypot(D.sx - D.pts[n - 3], D.sy - D.pts[n - 2]) < 0.75 * px) return;
    let pr = p.pressure || 0.5;
    if (D.mouse) {
      const t = now(), dt = Math.max(1, t - D.vt), speed = Math.hypot(D.sx - prevX, D.sy - prevY) / px / dt;
      D.vp += (Math.max(0.45, Math.min(1, 1.1 - speed * 0.25)) - D.vp) * 0.25;
      D.vt = t;
      pr = D.vp;
    }
    D.pts.push(D.sx, D.sy, pr);
    ctx.redraw();
  },
  up: (ctx) => { if (D.on) finish(ctx); },
  cancel: (ctx) => { D.on = false; D.pts = []; ctx.redraw(); },
  deactivate: () => { D.on = false; D.pts = []; hoverAt = null; },
  keydown: (ctx, ev) => {
    if (ev.key !== '[' && ev.key !== ']') return false;
    brushSettings.size = Math.max(1, Math.min(120, brushSettings.size + (ev.key === ']' ? 1 : -1) * Math.max(1, Math.round(brushSettings.size * 0.1))));
    save(); ctx.engine.emit('options', null); ctx.redraw();
    return true;
  },
  overlay: (ctx, g) => {
    const v = ctx.view(), s0 = v.toScreen({ x: 0, y: 0 });
    if (D.on && D.pts.length >= 3) {
      const paint = linePaint(ctx.engine);
      g.save();
      g.setTransform(v.zoom * v.dpr, 0, 0, v.zoom * v.dpr, s0.x * v.dpr, s0.y * v.dpr);
      g.fillStyle = paint.type === 'color' ? cssColor(paint.color) : ctx.paint().accent;
      const path = new Path2D();
      for (const sp of vstrokeOutline(liveGeom(), undefined)) { sp.pts.forEach((a, i) => (i ? path.lineTo(a.x, a.y) : path.moveTo(a.x, a.y))); path.closePath(); }
      g.fill(path, 'nonzero');
      g.restore();
    }
    if (hoverAt && !D.on) {
      const s = v.toScreen(hoverAt);
      g.save(); g.strokeStyle = ctx.paint().accent; g.lineWidth = 1; g.beginPath(); g.arc(s.x, s.y, Math.max(2, (brushSettings.size / 2) * v.zoom), 0, Math.PI * 2); g.stroke(); g.restore();
    }
  },
};
