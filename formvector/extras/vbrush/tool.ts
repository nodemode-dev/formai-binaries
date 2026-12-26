import { toPath2D } from '../../engine/geometry';
import { cssColor } from '../../engine/paint';
import { vt } from '../../i18n/text';
import { CURSORS } from '../../ui/cursors';
import { fill, findNode, newId, updateNodes, type Doc, type Engine, type ExtraTool, type OptionSpec, type Paint, type Pt, type ToolContext, type ToolPointer, type VNode } from '../core';
import { asArea } from '../fill/shapes';
import { loadSettings, saveSettings } from '../settings';
import { stylesOf, withStyles } from '../styles/list';
import { lineStyleAdded, lineStyleChoices, lineStyleFor, lineStyleId } from '../styles/ready';
import { BRUSH_PRESETS, brushShape, centreRing, finishStroke, steadyStep, type SteadyMode } from './outline';
import { sizeRing } from '../../tools/live-stroke';
import { toolHost } from '../../tools/registry';
import { drawSnapMark, snapAt, snapLineEnd, snapOption, snapReach } from '../../tools/snap-ends';
import { isVStroke, makeVStroke, ringsToPath, transformGeom, vstrokeOutline, vstrokeToPath, type VStroke } from './node';
import { penNode } from '../../engine/render';
import { transformNode } from '../../engine/transform';

const KEY = 'formvector.vectorBrush';
export const brushSettings = loadSettings(KEY, { preset: 'ink', size: 8, smooth: 45, steady: 'smooth', taper: 15, autoClose: true, autoFill: false, asPaths: false, style: '' });
const save = (): void => saveSettings(KEY, brushSettings);
export { save as saveBrushSettings };

interface Draw { on: boolean; pts: number[]; sx: number; sy: number; straight: boolean; mouse: boolean; vp: number; vt: number; left: boolean; pinned: boolean }
const D: Draw = { on: false, pts: [], sx: 0, sy: 0, straight: false, mouse: false, vp: 1, vt: 0, left: false, pinned: false };
let hoverAt: { x: number; y: number } | null = null;

const zoomOf = (e: Engine): number => e.current?.viewport.zoom ?? 1;
const linePaint = (e: Engine): Paint => (e.strokePaint.type === 'none' ? e.fillPaint : e.strokePaint);
const now = (): number => (typeof performance !== 'undefined' ? performance.now() : Date.now());

/** A stroke as a path of the shape it has on the canvas, also where the canvas shows the document stretched. */
function asSeen(e: Engine, n: VNode, tol: number, fresh: boolean, doc: Doc | null): VNode | null {
  const pen = e.pen, p = vstrokeToPath(pen ? penNode(n, pen) : n, tol, fresh, doc);
  return p && pen ? transformNode(p, pen.l, { strokes: false, gradients: true, patterns: true }) : p;
}

export function convertSelected(e: Engine): number {
  const doc = e.doc;
  if (!doc) return 0;
  const tol = 1.5 / zoomOf(e), made = new Map<string, VNode>();
  for (const id of e.selectedIds()) { const n = findNode(doc, id); if (isVStroke(n)) { const p = asSeen(e, n, tol, true, doc); if (p) made.set(id, p); } }
  if (!made.size) { e.notice('Select Vector Brush strokes to convert to paths.', 'info'); return 0; }
  e.edit('Convert to Path', (d) => ({ doc: updateNodes(d, made.keys(), (n) => made.get(n.id) ?? n), select: [...made.values()].map((p) => p.id) }));
  return made.size;
}

function liveGeom(): VStroke {
  const shape = D.straight ? { thin: 0 } : brushShape(brushSettings.preset, brushSettings.taper);
  return { pts: D.pts, size: brushSettings.size, ...shape };
}

interface Release { pts: number[]; closed: boolean; mark: Pt | null }

/** The stroke as letting go now would leave it, and where the snap box sits. The pointer picks the place; the steadied
 *  tip, which runs behind it, picks one only where the pointer has none. `look` is for the box alone: it thins the
 *  line only when its ends are near enough to close. */
function release(ctx: ToolContext, look = false): Release {
  const n = D.pts.length, size = brushSettings.size, px = 1 / zoomOf(ctx.engine), start = { x: D.pts[0], y: D.pts[1] }, tip = { x: D.pts[n - 3], y: D.pts[n - 2] };
  const apart = (pts: number[]): boolean => {
    let len = 0;
    for (let i = 3; i < pts.length; i += 3) len += Math.hypot(pts[i] - pts[i - 3], pts[i + 1] - pts[i - 2]);
    return Math.hypot(pts[pts.length - 3] - pts[0], pts[pts.length - 2] - pts[1]) >= Math.max(size * 1.5, len * 0.06);
  };
  const settle = (pts: number[]): { pts: number[]; closed: boolean } => (D.straight || (look && apart(pts)) ? { pts, closed: false } : finishStroke(pts, size, Math.max(0.35 * px, size * 0.04), brushSettings.autoClose));
  const plain = settle(D.pts);
  if (plain.closed || n < 6) return { ...plain, mark: plain.closed && snapReach(ctx) > 0 ? start : null };
  const close = brushSettings.autoClose && !D.straight;
  let end = snapLineEnd(ctx, start, hoverAt ?? tip, D.left, close);
  if (!end.on) end = snapLineEnd(ctx, start, tip, D.left, close);
  if (!end.on) return { ...plain, mark: null };
  const near = Math.hypot(end.p.x - tip.x, end.p.y - tip.y) < 0.75 * px;
  const done = settle([...(near || D.straight ? D.pts.slice(0, -3) : D.pts), end.p.x, end.p.y, D.pts[n - 1]]);
  if (end.own && !done.closed) return { ...plain, mark: null };
  return { ...done, mark: done.closed ? start : end.p };
}

function finish(ctx: ToolContext): void {
  const e = ctx.engine, px = 1 / zoomOf(e), size = brushSettings.size;
  D.on = false;
  if (D.pts.length < 3) { ctx.redraw(); return; }
  const done = release(ctx), shape = D.straight ? { thin: 0 } : brushShape(brushSettings.preset, brushSettings.taper);
  const made = lineStyleFor(e.doc, brushSettings.style), bstyle = made?.style.id, last = done.pts.length - 3;
  // a snapped end keeps its exact place, so it lies on the other line
  const kept = (i: number): boolean => (i < 2 && D.pinned) || (!!done.mark && !done.closed && (i === last || i === last + 1));
  const g: VStroke = { pts: done.pts.map((v, i) => (kept(i) ? v : Math.round(v * 100) / 100)), size, ...shape, ...(done.closed ? { closed: true } : {}), ...(bstyle ? { bstyle } : {}) };
  if (done.closed) delete g.taper;
  const base = { id: newId('p'), opacity: 1, blend: 'normal' as const, ap: { items: [fill(linePaint(e))], effects: [] } };
  const nodes: VNode[] = [];
  if (done.closed && brushSettings.autoFill && e.fillPaint.type !== 'none') nodes.push(asArea(e.makePath(ringsToPath([centreRing(g)]), { ap: { items: [fill(e.fillPaint)], effects: [] } })));
  const styled = (doc: Doc): Doc => (made?.add ? withStyles(doc, [...stylesOf(doc), made.style]) : doc);
  const doc = e.doc && styled(e.doc), line = makeVStroke(g, base, doc), path = brushSettings.asPaths ? asSeen(e, line, 1.5 * px, false, doc) : null;
  nodes.push(path ?? line);
  // a path keeps the style's shape and needs no style in the document
  e.addNodes(done.closed ? 'Draw Shape' : 'Draw Stroke', nodes, { select: e.options.keepSelected, ...(path ? {} : { first: styled }) });
  if (made?.add && !path) { lineStyleAdded(); e.emit('options', null); }
  D.pts = [];
  ctx.redraw();
}

function options(e: Engine): OptionSpec[] {
  const set = <K extends keyof typeof brushSettings>(k: K, v: (typeof brushSettings)[K]): void => { brushSettings[k] = v; save(); e.emit('options', null); };
  const styleChoices = (): ReadonlyArray<{ id: string; label: string }> => [{ id: '', label: vt('Plain') }, ...lineStyleChoices(e.doc)];
  return [
    { kind: 'title', text: 'Vector Brush' },
    { kind: 'select', label: 'Preset', choices: BRUSH_PRESETS.map((p) => ({ id: p.id, label: p.label })), get: () => brushSettings.preset, set: (v) => set('preset', v) },
    { kind: 'range', label: 'Size', min: 1, max: 120, unit: 'pt', get: () => brushSettings.size, set: (v) => set('size', v) },
    { kind: 'select', label: 'Brush Style', choices: styleChoices(), live: styleChoices, get: () => lineStyleId(e.doc, brushSettings.style) ?? '', set: (v) => set('style', v) },
    { kind: 'button', label: 'New Style', icon: 'xStyle', run: () => toolHost.run('brush-style-new') },
    { kind: 'select', label: 'Steadying', choices: [{ id: 'smooth', label: 'Smooth' }, { id: 'rope', label: 'Rope' }, { id: 'off', label: 'Off' }], get: () => brushSettings.steady, set: (v) => set('steady', v) },
    { kind: 'range', label: 'Smoothing', min: 0, max: 100, unit: '%', get: () => brushSettings.smooth, set: (v) => set('smooth', v), when: () => brushSettings.steady !== 'off' },
    { kind: 'range', label: 'Taper', min: 0, max: 50, unit: '%', get: () => brushSettings.taper, set: (v) => set('taper', v) },
    { kind: 'toggle', label: 'Auto Close', get: () => brushSettings.autoClose, set: (v) => set('autoClose', v) },
    { kind: 'toggle', label: 'Auto Fill', get: () => brushSettings.autoFill, set: (v) => set('autoFill', v) },
    { kind: 'toggle', label: 'Draw as Paths', get: () => brushSettings.asPaths, set: (v) => set('asPaths', v) },
    snapOption(e),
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
    const at = snapAt(ctx, p.doc);
    hoverAt = p.doc;
    D.on = true; D.straight = p.shift; D.sx = at.p.x; D.sy = at.p.y; D.left = false; D.pinned = at.on;
    D.mouse = p.pressure === 0.5 || p.pressure === 0 || p.pressure === 1; D.vp = 1; D.vt = now();
    D.pts = [at.p.x, at.p.y, D.mouse ? 1 : p.pressure];
    ctx.redraw();
  },
  move: (ctx, p) => {
    hoverAt = p.doc;
    if (!D.on) return;
    if (!D.left) D.left = Math.hypot(p.doc.x - D.pts[0], p.doc.y - D.pts[1]) > 1.5 * snapReach(ctx);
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
  up: (ctx, p) => { if (!D.on) return; hoverAt = p.doc; finish(ctx); },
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
      const paint = linePaint(ctx.engine), style = lineStyleFor(ctx.engine.doc, brushSettings.style)?.style;
      g.save();
      g.setTransform(v.zoom * v.dpr, 0, 0, v.zoom * v.dpr, s0.x * v.dpr, s0.y * v.dpr);
      const pen = ctx.engine.pen, line = liveGeom();
      if (pen) g.transform(pen.l[0], pen.l[1], pen.l[2], pen.l[3], 0, 0);
      g.fillStyle = paint.type === 'color' ? cssColor(paint.color) : ctx.paint().accent;
      g.fill(toPath2D(vstrokeOutline(pen ? transformGeom(line, pen.s) : line, style)), 'nonzero');
      g.restore();
    }
    if (!D.on) sizeRing(ctx, g, hoverAt, brushSettings.size);
    if (D.on && D.pts.length >= 3) drawSnapMark(ctx, g, D.pinned && !D.left ? { x: D.pts[0], y: D.pts[1] } : release(ctx, true).mark);
    else if (hoverAt) { const at = snapAt(ctx, hoverAt); if (at.on) drawSnapMark(ctx, g, at.p); }
  },
};
