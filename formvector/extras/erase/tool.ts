import { strokeToPath } from '../../engine/kernel';
import { ellipsePath, pathBounds, polyToPath, rectsTouch } from '../../engine/geometry';
import { eraseRegion } from '../../engine/ops/paths';
import { geomBounds } from '../../engine/bounds';
import { allNodes, isLocked, isVisible, updateNodes, type Doc, type Engine, type ExtraTool, type OptionSpec, type PathData, type Pt, type StrokeNode, type VNode } from '../core';
import { loadSettings, saveSettings } from '../settings';
import { cutStroke, ERASE_MODES, strokeTouched, type EraseMode } from './erase';
import { brushIn, brushOut } from '../vbrush/node';

const KEY = 'formvector.strokeEraser';
export const eraserSettings = loadSettings(KEY, { size: 16, mode: 'all' as string });
const save = (): void => saveSettings(KEY, eraserSettings);

const T = { on: false, pts: [] as Pt[], last: { x: 0, y: 0 } as Pt, hover: null as Pt | null };

function region(pts: Pt[], size: number): PathData {
  if (pts.length === 1) return ellipsePath(pts[0].x - size / 2, pts[0].y - size / 2, size, size);
  return strokeToPath(polyToPath(pts, false), size, 'round', 'round', 4);
}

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

export function eraseAlong(e: Engine, trail: Pt[], size: number, mode: EraseMode): boolean {
  const doc = e.doc;
  if (!doc || !trail.length) return false;
  const picked = new Set(e.selectedIds()), radius = size / 2;
  const targets = pool(doc, mode, picked);
  const cut = new Map<string, VNode[]>();
  for (const node of targets) {
    const s = brushIn(node);
    if (!s) continue;
    if (mode === 'whole') { if (strokeTouched(s, trail, radius)) cut.set(s.id, []); continue; }
    const r = cutStroke(s, trail, radius);
    if (r) cut.set(s.id, r.map((x: StrokeNode) => brushOut(x, doc, node)));
  }
  const reg = region(trail, size), rb = pathBounds(reg);
  const shapes = mode === 'whole' || mode === 'lines' ? [] : targets.filter((n) => !brushIn(n) && rectsTouch(geomBounds(doc, n), rb)).map((n) => n.id);
  if (!cut.size && !shapes.length) return false;
  return e.edit('Eraser', (d) => {
    let out = cut.size ? updateNodes(d, cut.keys(), (n) => (cut.get(n.id)?.length ? (cut.get(n.id) as VNode[]) : null)) : d;
    if (shapes.length) out = eraseRegion(out, shapes, reg).doc;
    return out;
  });
}

function options(e: Engine): OptionSpec[] {
  return [
    { kind: 'title', text: 'Eraser' },
    { kind: 'select', label: 'Erase', choices: ERASE_MODES.map(([id, label]) => ({ id, label })), get: () => eraserSettings.mode, set: (v) => { eraserSettings.mode = v; save(); e.emit('options', null); } },
    { kind: 'range', label: 'Size', min: 1, max: 500, unit: 'pt', get: () => eraserSettings.size, set: (v) => { eraserSettings.size = v; save(); e.emit('options', null); } },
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
  down: (ctx, p) => { T.on = true; T.pts = [p.doc]; T.last = p.doc; ctx.redraw(); },
  move: (ctx, p) => {
    T.hover = p.doc;
    if (T.on && Math.hypot(p.doc.x - T.last.x, p.doc.y - T.last.y) * ctx.view().zoom >= 1.5) { T.pts.push(p.doc); T.last = p.doc; }
    ctx.redraw();
  },
  up: (ctx) => {
    if (!T.on) return;
    T.on = false;
    const mode = (ERASE_MODES.find(([id]) => id === eraserSettings.mode)?.[0] ?? 'all') as EraseMode;
    if (mode === 'picked' && !ctx.engine.hasSelection) ctx.engine.notice('Pick lines or fills first: Cut Picked erases only those.', 'info');
    else eraseAlong(ctx.engine, T.pts, eraserSettings.size, mode);
    T.pts = [];
    ctx.redraw();
  },
  cancel: (ctx) => { T.on = false; T.pts = []; ctx.redraw(); },
  deactivate: () => { T.on = false; T.pts = []; T.hover = null; },
  keydown: (ctx, ev) => {
    if (ev.key !== '[' && ev.key !== ']') return false;
    eraserSettings.size = Math.max(1, Math.min(500, eraserSettings.size + (ev.key === ']' ? 2 : -2)));
    save(); ctx.engine.emit('options', null); ctx.redraw();
    return true;
  },
  overlay: (ctx, g) => {
    const v = ctx.view();
    g.save();
    g.strokeStyle = ctx.paint().accent;
    if (T.on && T.pts.length > 1) {
      g.globalAlpha = 0.35; g.lineWidth = eraserSettings.size * v.zoom; g.lineCap = 'round'; g.lineJoin = 'round';
      g.beginPath(); T.pts.forEach((q, i) => { const s = v.toScreen(q); if (i) g.lineTo(s.x, s.y); else g.moveTo(s.x, s.y); }); g.stroke();
      g.globalAlpha = 1;
    }
    if (T.hover) { const s = v.toScreen(T.hover); g.lineWidth = 1; g.beginPath(); g.arc(s.x, s.y, Math.max(2, (eraserSettings.size / 2) * v.zoom), 0, Math.PI * 2); g.stroke(); }
    g.restore();
  },
};
