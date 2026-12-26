import { allNodes, childrenOf, findNode, isLocked, isVisible } from '../engine/doc';
import { applyPt, ellipsePath, nearestOnPath, pathBounds, polyToPath, rectPath, rectsTouch, reversePath, transformPath } from '../engine/geometry';
import type { Pen } from '../engine/pen';
import { strokeToPath, uniteAll } from '../engine/kernel';
import { eraseSegments, geometryOf, joinPaths, knifeCut, scissorsCut, smoothRegion } from '../engine/ops/paths';
import { fill, NONE, stroke } from '../engine/paint';
import type { Doc, Engine, Paint, PathData, PathNode, Pt, VNode } from '../engine';
import type { SubPath, WidthPoint } from '../engine/types';
import { registerTool, toolHost, type ToolContext, type ToolPointer } from './registry';
import { vt } from '../i18n/text';
import { CURSORS } from '../ui/cursors';
import { replaceNode } from './select';
import { layerColor, stroke2, tolDoc } from './util';
import { eraseStart, LiveErase } from '../extras/erase/live';
import { brushIn } from '../extras/vbrush/node';
import { brushSpan, drawLive, drawLiveBlob, endLive, liveFit, sizeRing } from './live-stroke';
import { drawSnapMark, nearestEnd, snapAt, snapOption, snapReach } from './snap-ends';

interface F { on: boolean; pts: Pt[]; pr: number[]; last: Pt; ids: string[]; changed: boolean; alt: boolean; shift: boolean }
const F: F = { on: false, pts: [], pr: [], last: { x: 0, y: 0 }, ids: [], changed: false, alt: false, shift: false };

function leaves(doc: Doc, ids: string[] | null, strokes = false): string[] {
  const out: string[] = [];
  const visit = (n: VNode): void => {
    if (n.hidden || n.locked) return;
    if (strokes && n.kind === 'stroke') { out.push(n.id); return; }
    if (n.kind === 'path') { if (!n.guide) out.push(n.id); return; }
    if (n.kind === 'compound') { out.push(n.id); return; }
    if (n.kind === 'group' || n.kind === 'layer') childrenOf(n)?.forEach(visit);
  };
  if (ids) { for (const id of ids) { const n = findNode(doc, id); if (n && isVisible(doc, id) && !isLocked(doc, id)) visit(n); } } else doc.layers.forEach(visit);
  return out;
}

function straightLine(): Pt[] {
  if (!F.alt || F.pts.length < 2) return F.pts;
  const a = F.pts[0];
  let b = F.pts[F.pts.length - 1];
  if (F.shift) {
    const dx = b.x - a.x, dy = b.y - a.y, len = Math.hypot(dx, dy), step = Math.PI / 4, ang = Math.round(Math.atan2(dy, dx) / step) * step;
    b = { x: a.x + Math.cos(ang) * len, y: a.y + Math.sin(ang) * len };
  }
  return [a, b];
}

function collect(ctx: ToolContext, p: ToolPointer): void {
  const z = ctx.view().zoom;
  if (Math.hypot(p.doc.x - F.last.x, p.doc.y - F.last.y) * z < 1.5) return;
  F.pts.push(p.doc); F.pr.push(p.pressure); F.last = p.doc;
  ctx.redraw();
}

function begin(p: ToolPointer): void { F.on = true; F.pts = [p.doc]; F.pr = [p.pressure]; F.last = p.doc; F.ids = []; F.changed = false; F.alt = false; F.shift = false; }
function cancel(ctx: ToolContext): void { if (ctx.engine.dragging) ctx.engine.cancelDrag(); F.on = false; ctx.engine.clearOverlay(); ctx.redraw(); }

function pressureProfile(pr: number[]): WidthPoint[] | null {
  if (pr.length < 3 || pr.every((v) => v >= 0.99)) return null;
  const n = Math.min(16, pr.length), out: WidthPoint[] = [];
  for (let i = 0; i < n; i++) { const t = i / (n - 1), v = Math.max(0.1, pr[Math.round(t * (pr.length - 1))] * 1.4); out.push({ t, l: v, r: v }); }
  return out;
}

function trail(ctx: ToolContext, g: CanvasRenderingContext2D, color?: string, pts: Pt[] = F.pts): void {
  if (!F.on) return;
  const v = ctx.view();
  stroke2(g, pts.map((q) => v.toScreen(q)), color ?? layerColor(ctx.engine));
}

function brushCircle(ctx: ToolContext, g: CanvasRenderingContext2D, at: Pt | null, size: number): void {
  if (!at) return;
  const v = ctx.view(), s = v.toScreen(at);
  g.save(); g.strokeStyle = ctx.paint().accent; g.lineWidth = 1; g.beginPath(); g.arc(s.x, s.y, Math.max(2, (size / 2) * v.zoom), 0, Math.PI * 2); g.stroke(); g.restore();
}

function openEnd(e: Engine, p: Pt, tol: number): { id: string; first: boolean } | null {
  const pr = e.current;
  if (!pr) return null;
  for (const id of e.selectedIds()) {
    const n = findNode(pr.doc, id);
    if (n?.kind !== 'path' || n.d.length !== 1 || n.d[0].closed) continue;
    const pts = n.d[0].pts, a = pts[0], b = pts[pts.length - 1];
    if (Math.hypot(b.x - p.x, b.y - p.y) <= tol) return { id, first: false };
    if (Math.hypot(a.x - p.x, a.y - p.y) <= tol) return { id, first: true };
  }
  return null;
}

let hoverAt: Pt | null = null;

const linePaint = (e: Engine): Paint => (e.strokePaint.type === 'none' ? e.fillPaint : e.strokePaint);
const nearStart = (ctx: ToolContext): number => Math.max(12 / ctx.view().zoom, snapReach(ctx));
const fitError = (ctx: ToolContext): number => (0.6 + ctx.engine.options.pencilFidelity * 9) / ctx.view().zoom;

// the line being drawn by the Pencil or the Paintbrush: the path it goes on from, the places its two ends snapped to,
// and whether it has been away from its start
interface Line { ext: { node: PathNode; first: boolean } | null; from: Pt; to: Pt | null; left: boolean; seed: number; frame: number }
const LINE: Line = { ext: null, from: { x: 0, y: 0 }, to: null, left: false, seed: 0, frame: 0 };

function startLine(ctx: ToolContext, p: ToolPointer, pencil: boolean): void {
  const e = ctx.engine, at = snapAt(ctx, p.doc), near = 8 / ctx.view().zoom;
  const doc = at.on ? at.p : pencil && e.view.snapGrid ? ctx.snap(p.doc).p : p.doc;
  e.clearOverlay();
  const hit = pencil ? openEnd(e, p.doc, near) ?? openEnd(e, doc, near) : null;
  begin(p);
  hoverAt = p.doc;
  LINE.from = doc; LINE.to = null; LINE.left = false; LINE.seed = Math.round(doc.x * 131 + doc.y * 977);
  LINE.ext = hit && { node: findNode(e.doc as Doc, hit.id) as PathNode, first: hit.first };
  if (LINE.ext) { const own = LINE.ext.node.d[0].pts; LINE.from = own[LINE.ext.first ? 0 : own.length - 1]; e.beginDrag('Pencil'); }
  ctx.redraw();
}

function growLine(ctx: ToolContext, p: ToolPointer): void {
  hoverAt = p.doc; F.alt = p.alt;
  const a = F.pts[0];
  if (Math.hypot(p.doc.x - a.x, p.doc.y - a.y) > nearStart(ctx)) LINE.left = true;
  collect(ctx, p);
  if (LINE.ext) extendLive(ctx);
  ctx.redraw();
}

function lineEnd(ctx: ToolContext, p: Pt | null): Pt | null {
  const doc = ctx.engine.dragOrigin ?? ctx.engine.doc, a = LINE.from, reach = snapReach(ctx);
  if (!p || !doc || !LINE.left) return null;
  return !LINE.ext && reach > 0 && Math.hypot(p.x - a.x, p.y - a.y) <= reach ? a : nearestEnd(doc, p, reach);
}

/** The line's curve with its ends moved onto what they snapped to. Fitting to the snapped points would bend the whole last curve. */
function lineShape(ctx: ToolContext, closed: boolean): PathData {
  const own = !closed && LINE.to === LINE.from, join = closed ? 'closed' : own && 'open';
  const pts = liveFit(F.pts, fitError(ctx), join, nearStart(ctx))[0].pts.slice(), n = pts.length - 1;
  const move = (i: number, was: Pt, to: Pt): void => {
    const a = pts[i], x = to.x - was.x, y = to.y - was.y;
    if (x || y) pts[i] = { ...a, x: a.x + x, y: a.y + y, ix: a.ix + x, iy: a.iy + y, ox: a.ox + x, oy: a.oy + y };
  };
  move(0, F.pts[0], LINE.from);
  if (LINE.to && !closed && n > 0) move(n, own ? F.pts[0] : F.pts[F.pts.length - 1], LINE.to);
  return [{ closed, pts }];
}

function closesOnStart(ctx: ToolContext): boolean {
  const a = F.pts[0], b = F.pts[F.pts.length - 1];
  return F.pts.length > 4 && Math.hypot(a.x - b.x, a.y - b.y) < nearStart(ctx);
}

function extended(ctx: ToolContext, x: NonNullable<Line['ext']>): PathNode {
  const base = x.first ? reversePath(x.node.d)[0].pts : x.node.d[0].pts, last = base[base.length - 1];
  const fresh = lineShape(ctx, false)[0].pts;
  return { ...x.node, d: [{ closed: false, pts: [...base.slice(0, -1), { ...last, ox: fresh[0]?.ox ?? last.ox, oy: fresh[0]?.oy ?? last.oy }, ...fresh.slice(1)] }], live: undefined };
}

// a line that goes on from a path is shown in the picture itself, once a frame, so its fill and its place among the others hold
function extendLive(ctx: ToolContext): void {
  if (LINE.frame) return;
  LINE.frame = requestAnimationFrame(() => {
    LINE.frame = 0;
    const e = ctx.engine, doc = e.dragOrigin, x = LINE.ext;
    if (F.on && x && doc && F.pts.length > 1) e.asTool(() => e.dragTo(replaceNode(doc, x.node.id, extended(ctx, x))));
  });
}

function pencilNode(ctx: ToolContext, closed: boolean): PathNode {
  const e = ctx.engine, node = e.makePath(lineShape(ctx, closed));
  node.ap = { items: [fill(closed ? e.fillPaint : NONE), stroke(linePaint(e), e.strokeWidth)], effects: [] };
  return node;
}

function brushNode(ctx: ToolContext, closed: boolean): PathNode {
  const e = ctx.engine, node = e.makePath(lineShape(ctx, closed));
  const def = e.doc?.brushes.find((b) => b.id === e.currentBrush), kind = def?.brush.type, prof = kind === 'bristle' || kind === 'calligraphic' ? pressureProfile(F.pr) : null;
  node.ap = { items: [fill(NONE), { ...stroke(linePaint(e), Math.max(0.25, e.strokeWidth)), brush: def?.id ?? null, cap: 'round', join: 'round', ...(prof ? { profile: prof } : {}), ...(kind === 'bristle' ? { brushSeed: LINE.seed } : {}) }], effects: [] };
  return node;
}

function lineOverlay(ctx: ToolContext, g: CanvasRenderingContext2D, width: number, closed: boolean, node: () => PathNode, brushed = false): void {
  if (!F.on) {
    sizeRing(ctx, g, hoverAt, width);
    const at = hoverAt && snapAt(ctx, hoverAt);
    if (at?.on) drawSnapMark(ctx, g, at.p);
    return;
  }
  const e = ctx.engine, paint = linePaint(e);
  if (F.pts.length > 1 && !LINE.ext) {
    if (paint.type === 'none' || width <= 0) trail(ctx, g);
    else drawLive(ctx, g, F.pts, node, paint, width, brushed);
  }
  if (!F.alt) drawSnapMark(ctx, g, closed ? LINE.from : lineEnd(ctx, hoverAt));
}

const hoverLine = (ctx: ToolContext, p: ToolPointer | null): void => { hoverAt = p?.doc ?? null; ctx.redraw(); };
function cancelLine(ctx: ToolContext): void { LINE.ext = null; endLive(); cancel(ctx); }

registerTool({
  id: 'pencil', label: 'Pencil Tool', group: 'pencil', order: 40, shortcut: 'N',
  icon: () => 'vPencil',
  hint: () => 'Drag to draw a freeform path. Start on the end of a selected path to extend it; end near the start, or hold Alt, to close it.',
  cursor: () => CURSORS.pencil,
  options: (e) => [
    { kind: 'title', text: 'Pencil' },
    { kind: 'range', label: 'Fidelity', min: 0, max: 100, unit: '%', get: () => Math.round(e.options.pencilFidelity * 100), set: (v) => e.update({ pencilFidelity: v / 100 }) },
    { kind: 'toggle', label: 'Keep selected', get: () => e.options.keepSelected, set: (v) => e.update({ keepSelected: v }) },
    snapOption(e),
  ],
  continues: (ctx, p) => !!openEnd(ctx.engine, p.doc, 8 / ctx.view().zoom),
  hover: hoverLine,
  down: (ctx, p) => startLine(ctx, p, true),
  move: (ctx, p) => { if (F.on) growLine(ctx, p); },
  up: (ctx, p) => {
    if (!F.on) return;
    F.on = false;
    const e = ctx.engine, x = LINE.ext;
    if (F.pts.length < 2) { cancelLine(ctx); return; }
    const close = p.alt || closesOnStart(ctx), q = close && !x ? null : lineEnd(ctx, p.doc);
    LINE.to = q;
    if (x) {
      const node = extended(ctx, x);
      e.edit('Pencil', (d) => ({ doc: replaceNode(d, node.id, node), select: [node.id] }));
    } else e.addNodes('Pencil', [pencilNode(ctx, close)], { select: e.options.keepSelected });
    endLive();
    ctx.redraw();
  },
  overlay: (ctx, g) => { const closed = F.on && !LINE.ext && (F.alt || (LINE.left && closesOnStart(ctx))); lineOverlay(ctx, g, ctx.engine.strokeWidth, closed, () => pencilNode(ctx, closed)); },
  cancel: cancelLine,
});

registerTool({
  id: 'smooth', label: 'Smooth Tool', group: 'pencil', order: 41,
  icon: () => 'vSmooth',
  hint: () => 'Drag along a selected path to smooth it.',
  cursor: () => CURSORS.pencil,
  options: (e) => [
    { kind: 'title', text: 'Smooth' },
    { kind: 'range', label: 'Fidelity', min: 0, max: 100, unit: '%', get: () => Math.round(e.options.pencilFidelity * 100), set: (v) => e.update({ pencilFidelity: v / 100 }) },
  ],
  hover: (ctx, p) => { hoverAt = p?.doc ?? null; ctx.redraw(); },
  down: (ctx, p) => { begin(p); ctx.engine.beginDrag('Smooth'); },
  move: (ctx, p) => {
    if (!F.on) return;
    hoverAt = p.doc;
    const e = ctx.engine, pr = e.current;
    if (!pr) return;
    const r = 16 / ctx.view().zoom, region = ellipsePath(p.doc.x - r, p.doc.y - r, 2 * r, 2 * r);
    let doc = pr.doc;
    for (const id of e.selectedIds()) {
      const n = findNode(doc, id);
      if (n?.kind !== 'path') continue;
      const d = smoothRegion(n.d, region, (0.4 + e.options.pencilFidelity * 6) / ctx.view().zoom);
      if (d !== n.d) { doc = replaceNode(doc, id, { ...n, d, live: undefined }); F.changed = true; }
    }
    if (doc !== pr.doc) e.dragTo(doc);
  },
  up: (ctx) => { F.on = false; if (F.changed) ctx.engine.commitDrag(); else ctx.engine.cancelDrag(); },
  overlay: (ctx, g) => brushCircle(ctx, g, hoverAt, 32 / ctx.view().zoom),
  cancel,
});

registerTool({
  id: 'pathEraser', label: 'Path Eraser Tool', group: 'pencil', order: 42,
  icon: () => 'vPathEraser',
  hint: () => 'Drag across a selected path to erase the segments under the cursor.',
  cursor: () => CURSORS.pencil,
  hover: (ctx, p) => { hoverAt = p?.doc ?? null; ctx.redraw(); },
  down: (ctx, p) => { begin(p); F.ids = ctx.engine.selectedIds(); ctx.engine.beginDrag('Erase Path'); },
  move: (ctx, p) => {
    if (!F.on) return;
    const from = F.last;
    hoverAt = p.doc; F.last = p.doc;
    const e = ctx.engine, pr = e.current;
    if (!pr || !e.dragging) return;
    // the whole way from the last place, so a quick move skips nothing
    const r = 6 / ctx.view().zoom, still = from.x === p.doc.x && from.y === p.doc.y;
    const region = blobOutline(still ? [p.doc] : [from, p.doc], 2 * r, e.pen), reach = pathBounds(region);
    let doc = pr.doc;
    for (const id of F.ids) {
      const n = findNode(doc, id);
      if (n?.kind !== 'path' || !rectsTouch(pathBounds(n.d), reach)) continue;
      const out = eraseSegments(doc, id, region);
      if (out.doc === doc) continue;
      const had = new Set(allNodes(doc).map((x) => x.id));
      doc = out.doc; F.changed = true;
      F.ids = [...F.ids, ...allNodes(doc).filter((x) => !had.has(x.id)).map((x) => x.id)];
    }
    if (doc !== pr.doc) e.dragTo(doc);
    ctx.redraw();
  },
  up: (ctx) => { if (!F.on) return; F.on = false; const e = ctx.engine; if (F.changed) e.commitDrag(F.ids.filter((id) => !!e.doc && !!findNode(e.doc, id))); else e.cancelDrag(); },
  overlay: (ctx, g) => sizeRing(ctx, g, hoverAt, 12 / ctx.view().zoom),
  cancel,
});

registerTool({
  id: 'join', label: 'Join Tool', group: 'pencil', order: 43,
  icon: () => 'vJoin',
  hint: () => 'Scrub across the gap between two open ends of selected paths to join them.',
  cursor: () => CURSORS.pencil,
  down: (_ctx, p) => begin(p),
  move: (ctx, p) => { if (F.on) collect(ctx, p); },
  up: (ctx) => {
    F.on = false;
    const e = ctx.engine, pr = e.current, t = tolDoc(ctx, 14);
    if (!pr) return;
    const near = (q: Pt): boolean => F.pts.some((s) => Math.hypot(s.x - q.x, s.y - q.y) <= t);
    const ids = allNodes(pr.doc).filter((n): n is PathNode => n.kind === 'path' && n.d.length === 1 && !n.d[0].closed && isVisible(pr.doc, n.id) && !isLocked(pr.doc, n.id) && (near(n.d[0].pts[0]) || near(n.d[0].pts[n.d[0].pts.length - 1]))).map((n) => n.id);
    if (ids.length) e.run('Join', (d, tt) => joinPaths(d, tt, new Map()), ids);
    ctx.redraw();
  },
  overlay: (ctx, g) => trail(ctx, g),
  cancel,
});

const MINE = 'mine:';
/** The brushes of My Brushes the document does not have, by name and kind as the engine adds library brushes. */
const myBrushesFor = (doc: Doc | null): ReturnType<typeof toolHost.myBrushes> => toolHost.myBrushes().filter((b) => !doc?.brushes.some((x) => x.name === b.name && x.brush.type === b.brush.type));
function brushChoices(e: Engine): Array<{ id: string; label: string }> {
  return [{ id: '', label: vt('Basic') }, ...(e.doc?.brushes ?? []).map((b) => ({ id: b.id, label: vt(b.name) })), ...myBrushesFor(e.doc).map((b) => ({ id: `${MINE}${b.brush.type}:${b.name}`, label: vt(b.name) }))];
}
/** The brush a choice stands for. One of My Brushes goes into the document first, as one picked in the Brush Libraries panel does. */
function pickBrush(e: Engine, choice: string): string | null {
  if (!choice.startsWith(MINE)) return choice || null;
  const b = myBrushesFor(e.doc).find((x) => choice === `${MINE}${x.brush.type}:${x.name}`);
  return b ? e.addLibraryBrushes([{ ...b, id: 'mine' }])[0] ?? null : null;
}

registerTool({
  id: 'paintbrush', label: 'Paintbrush Tool', group: 'brush', order: 44, shortcut: 'B',
  icon: () => 'vPaintbrush',
  hint: () => 'Drag to paint a stroke with the current brush from the Brushes panel.',
  cursor: () => CURSORS.brush,
  options: (e) => [
    { kind: 'title', text: 'Paintbrush' },
    { kind: 'select', label: 'Brush', choices: [], live: () => brushChoices(e), get: () => (e.doc?.brushes.some((b) => b.id === e.currentBrush) ? e.currentBrush ?? '' : ''), set: (v) => { e.currentBrush = pickBrush(e, v); e.emit('options', null); } },
    { kind: 'button', label: 'New Brush', icon: 'add', run: () => toolHost.run('brush-new') },
    { kind: 'button', label: 'Brush Options', icon: 'settings', when: () => !!e.doc?.brushes.some((b) => b.id === e.currentBrush), run: () => toolHost.run('brush-options') },
    { kind: 'range', label: 'Fidelity', min: 0, max: 100, unit: '%', get: () => Math.round(e.options.pencilFidelity * 100), set: (v) => e.update({ pencilFidelity: v / 100 }) },
    snapOption(e),
  ],
  hover: hoverLine,
  down: (ctx, p) => startLine(ctx, p, false),
  move: (ctx, p) => { if (F.on) growLine(ctx, p); },
  up: (ctx, p) => {
    if (!F.on) return;
    F.on = false;
    const e = ctx.engine;
    if (F.pts.length < 2) { cancelLine(ctx); return; }
    const q = p.alt ? null : lineEnd(ctx, p.doc);
    LINE.to = q;
    e.addNodes('Paintbrush', [brushNode(ctx, p.alt)], { select: e.options.keepSelected });
    endLive();
    ctx.redraw();
  },
  overlay: (ctx, g) => { const e = ctx.engine; lineOverlay(ctx, g, brushSpan(e, e.currentBrush, Math.max(0.25, e.strokeWidth)), false, () => brushNode(ctx, F.alt), !!e.currentBrush); },
  cancel: cancelLine,
});

/** `pen`: as wide all round as it looks where the document is shown stretched (engine/pen.ts). */
function blobOutline(pts: Pt[], size: number, pen: Pen | null): PathData {
  if (pen) return transformPath(blobOutline(pts.map((p) => applyPt(pen.s, p)), size, null), pen.l);
  if (pts.length === 1) return ellipsePath(pts[0].x - size / 2, pts[0].y - size / 2, size, size);
  return strokeToPath(polyToPath(pts, false), size, 'round', 'round', 4);
}

registerTool({
  id: 'blob', label: 'Blob Brush Tool', group: 'brush', order: 45, shortcut: 'Shift+B',
  icon: () => 'vBlob',
  hint: () => 'Paint filled shapes that merge with touching shapes of the same color. [ and ] change the size.',
  cursor: () => 'none',
  options: (e) => [{ kind: 'title', text: 'Blob Brush' }, { kind: 'range', label: 'Size', min: 1, max: 500, unit: 'pt', get: () => e.options.blobSize, set: (v) => e.update({ blobSize: v }) }],
  hover: (ctx, p) => { hoverAt = p?.doc ?? null; ctx.redraw(); },
  keydown: (ctx, ev) => { if (ev.key !== '[' && ev.key !== ']') return false; const e = ctx.engine; e.update({ blobSize: Math.max(1, e.options.blobSize + (ev.key === ']' ? 2 : -2)) }); ctx.redraw(); return true; },
  down: (_ctx, p) => begin(p),
  move: (ctx, p) => { hoverAt = p.doc; if (F.on) collect(ctx, p); },
  up: (ctx) => {
    if (!F.on) return;
    F.on = false;
    const e = ctx.engine, pr = e.current;
    if (!pr) return;
    const size = e.options.blobSize / Math.max(1e-6, 1), region = blobOutline(F.pts, size, e.pen);
    if (!region.length) return;
    const paint = e.strokePaint.type === 'none' ? e.fillPaint : e.strokePaint, key = JSON.stringify(paint), rb = pathBounds(region);
    const merge = allNodes(pr.doc).filter((n): n is PathNode | VNode => (n.kind === 'path' || n.kind === 'compound') && isVisible(pr.doc, n.id) && !isLocked(pr.doc, n.id) && n.ap.items.length === 1 && n.ap.items[0].kind === 'fill' && JSON.stringify(n.ap.items[0].paint) === key && rectsTouch(pathBounds(geometryOf(n)?.d ?? []), rb));
    const all = [{ d: region, rule: 'nonzero' as const }, ...merge.map((n) => geometryOf(n)).filter((g): g is NonNullable<typeof g> => !!g)];
    const united = uniteAll(all);
    const node = e.makePath(united, { name: 'Blob' });
    node.ap = { items: [fill(paint)], effects: [] };
    if (merge.length) e.edit('Blob Brush', (doc) => {
      let out = doc;
      const last = merge[merge.length - 1].id;
      for (const m of merge) if (m.id !== last) out = replaceNodeOrRemove(out, m.id, null);
      return { doc: replaceNodeOrRemove(out, last, node), select: [node.id] };
    });
    else e.addNodes('Blob Brush', [node]);
    ctx.redraw();
  },
  overlay: (ctx, g) => {
    const e = ctx.engine, paint = linePaint(e), size = e.options.blobSize;
    if (F.on && paint.type !== 'none') drawLiveBlob(ctx, g, F.pts, size, paint); else trail(ctx, g);
    sizeRing(ctx, g, hoverAt, size);
  },
  cancel,
});

function replaceNodeOrRemove(doc: Doc, id: string, n: VNode | null): Doc {
  if (n) return replaceNode(doc, id, n);
  const strip = (nodes: VNode[]): VNode[] => nodes.filter((x) => x.id !== id).map((x) => ('children' in x ? ({ ...x, children: strip(x.children as VNode[]) } as VNode) : x));
  return { ...doc, layers: strip(doc.layers) as Doc['layers'] };
}

let erasing: LiveErase | null = null;
const erasable = (e: Engine, doc: Doc): VNode[] => leaves(doc, e.hasSelection ? e.targetIds() : null, true).map((id) => findNode(doc, id)).filter((n): n is VNode => !!n);

registerTool({
  id: 'eraser', label: 'Eraser Tool', group: 'eraser', order: 46, shortcut: 'Shift+E',
  icon: () => 'vEraser',
  hint: () => 'Drag over lines and shapes to erase them; with a selection only the selected ones are erased. [ and ] change the size.',
  cursor: () => 'none',
  options: (e) => [{ kind: 'title', text: 'Eraser' }, { kind: 'range', label: 'Size', min: 1, max: 500, unit: 'pt', get: () => e.options.eraserSize, set: (v) => e.update({ eraserSize: v }) }, snapOption(e)],
  hover: (ctx, p) => { hoverAt = p?.doc ?? null; ctx.redraw(); },
  keydown: (ctx, ev) => { if (ev.key !== '[' && ev.key !== ']') return false; if (F.on) return true; const e = ctx.engine; e.update({ eraserSize: Math.max(1, e.options.eraserSize + (ev.key === ']' ? 2 : -2)) }); ctx.redraw(); return true; },
  down: (ctx, p) => {
    const e = ctx.engine, doc = e.doc;
    if (!doc) return;
    begin(p.alt ? p : { ...p, doc: eraseStart(ctx, p.doc, 'eraser', () => erasable(e, doc)).p });
    F.alt = p.alt; F.last = p.doc; hoverAt = p.doc;
    const all = erasable(e, doc);
    // what is left is picked only when the erasing was for picked objects: else the next drag would erase nothing else
    erasing = new LiveErase(e, { name: 'Eraser', size: e.options.eraserSize, lines: all.filter((n) => brushIn(n)), shapes: all.filter((n) => !brushIn(n)), select: e.hasSelection });
    erasing.hold(p.alt);
    erasing.add(F.pts[0]);
    ctx.redraw();
  },
  move: (ctx, p) => {
    hoverAt = p.doc;
    if (!F.on) return;
    const n = F.pts.length;
    F.alt = p.alt;
    collect(ctx, p);
    if (F.pts.length > n) erasing?.add(p.doc);
    erasing?.hold(p.alt);
    ctx.redraw();
  },
  up: (ctx, p) => {
    if (!F.on) return;
    F.on = false;
    if (!p.alt && (p.doc.x !== F.last.x || p.doc.y !== F.last.y)) erasing?.add(p.doc);
    erasing?.commit(p.alt ? eraserMarquee(F.pts[0], p.doc) : undefined);
    erasing = null;
    ctx.redraw();
  },
  deactivate: () => { erasing?.cancel(); erasing = null; },
  overlay: (ctx, g) => {
    if (F.on && F.alt && F.pts.length > 0) {
      const v = ctx.view(), a = v.toScreen(F.pts[0]), b = v.toScreen(F.last);
      g.save(); g.strokeStyle = ctx.paint().accent; g.lineWidth = 1; g.setLineDash([4, 3]); g.strokeRect(Math.min(a.x, b.x) + 0.5, Math.min(a.y, b.y) + 0.5, Math.abs(a.x - b.x), Math.abs(a.y - b.y)); g.restore();
      return;
    }
    sizeRing(ctx, g, hoverAt, ctx.engine.options.eraserSize, true);
    if (hoverAt && !F.on) { const at = eraseStart(ctx, hoverAt, 'eraser', (doc) => erasable(ctx.engine, doc)); if (at.on) drawSnapMark(ctx, g, at.p); }
  },
  cancel: (ctx) => { erasing?.cancel(); erasing = null; cancel(ctx); },
});

function eraserMarquee(a: Pt, b: Pt): PathData {
  const w = Math.abs(b.x - a.x), h = Math.abs(b.y - a.y);
  return rectPath(Math.min(a.x, b.x), Math.min(a.y, b.y), Math.max(w, 1e-3), Math.max(h, 1e-3));
}

registerTool({
  id: 'scissors', label: 'Scissors Tool', group: 'eraser', order: 47, shortcut: 'C',
  icon: () => 'vScissors',
  hint: () => 'Click a path to cut it at that point.',
  cursor: () => CURSORS.scissors,
  down: (ctx, p) => {
    const e = ctx.engine, pr = e.current;
    if (!pr) return;
    const tol = tolDoc(ctx, 5);
    let best: { id: string; sub: number; seg: number; t: number; d: number; sp: SubPath } | null = null;
    for (const id of leaves(pr.doc, null)) {
      const n = findNode(pr.doc, id);
      const d = n?.kind === 'path' ? n.d : n?.kind === 'compound' ? n.children.flatMap((c) => c.d) : null;
      if (!d) continue;
      const b = pathBounds(d);
      if (p.doc.x < b.x - tol || p.doc.y < b.y - tol || p.doc.x > b.x + b.w + tol || p.doc.y > b.y + b.h + tol) continue;
      const r = nearestOnPath(d, p.doc);
      if (r && r.d <= tol && (!best || r.d <= best.d)) best = { id, sub: r.sub, seg: r.seg, t: r.t, d: r.d, sp: d[r.sub] };
    }
    if (!best) return;
    const { id, sub, seg, sp } = best;
    let t = best.t;
    const a = sp.pts[seg], b = sp.pts[(seg + 1) % sp.pts.length];
    if (Math.hypot(a.x - p.doc.x, a.y - p.doc.y) <= tol) t = 0;
    else if (Math.hypot(b.x - p.doc.x, b.y - p.doc.y) <= tol) t = 1;
    if (!e.run('Scissors', (d) => scissorsCut(d, id, sub, seg, t), [id])) return;
    const now = findNode(e.current?.doc as Doc, id);
    if (now?.kind !== 'path') return;
    const first = now.d[0];
    if (first.closed) return;
    if (sp.closed) { e.setAnchors(id, new Set([0, first.pts.length - 1])); return; }
    e.setAnchors(id, new Set([first.pts.length - 1]));
    const other = e.selectedIds().find((s) => s !== id);
    if (other) e.setAnchors(other, new Set([0]));
  },
});

registerTool({
  id: 'knife', label: 'Knife', group: 'eraser', order: 48,
  icon: () => 'vKnife',
  hint: () => 'Drag across closed shapes to slice them; with a selection only the selected shapes are cut.',
  cursor: () => CURSORS.knife,
  down: (ctx, p) => begin(ctx.engine.view.smartGuides ? { ...p, doc: ctx.snap(p.doc).p } : p),
  move: (ctx, p) => {
    if (!F.on) return;
    F.alt = p.alt; F.shift = p.shift;
    collect(ctx, p);
    if (ctx.engine.view.smartGuides && !p.alt) ctx.snap(p.doc);
  },
  up: (ctx, p) => {
    if (!F.on) return;
    F.on = false;
    const e = ctx.engine, pr = e.current;
    F.alt = p.alt; F.shift = p.shift;
    if (F.pts.length > 1 || F.alt) F.pts[F.pts.length > 1 ? F.pts.length - 1 : 1] = e.view.smartGuides && !F.alt ? ctx.snap(p.doc).p : p.doc;
    e.clearOverlay();
    const line = straightLine();
    if (!pr || line.length < 2) { ctx.redraw(); return; }
    const rb = pathBounds(polyToPath(line, false));
    const pool = leaves(pr.doc, e.hasSelection ? e.targetIds() : null);
    const ids = pool.filter((id) => { const n = findNode(pr.doc, id); return !!n && rectsTouch(e.boundsOf(n), rb); });
    if (ids.length) e.run('Knife', (d) => knifeCut(d, ids, line), ids);
    ctx.redraw();
  },
  overlay: (ctx, g) => trail(ctx, g, ctx.paint().accent, straightLine()),
  cancel,
});
