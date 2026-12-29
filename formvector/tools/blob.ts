// The Blob Brush: a line drawn with the Vector Brush's options that becomes a painted shape at once, one with the shapes
// of its color it touches.
import { applyPt, ellipsePath, fitCurve, pathBounds, polyToPath, rectsTouch, transformPath } from '../engine/geometry';
import { strokeToPath, uniteAll } from '../engine/kernel';
import { geometryOf } from '../engine/ops/paths';
import type { Pen } from '../engine/pen';
import { allNodes, childrenOf, fill, isLocked, isVisible, updateNodes, type Engine, type ExtraTool, type PathData, type Pt, type ToolContext, type VNode } from '../extras/core';
import { asInk } from '../extras/fill/shapes';
import { loadSettings, saveSettings } from '../extras/settings';
import { stylesOf, withStyles } from '../extras/styles/list';
import { makeStroke, type VStroke } from '../extras/vbrush/node';
import { centreRing } from '../extras/vbrush/outline';
import { addLineBrush, areaIn, asSeen, lineBrush, linePaint, paintedBase, type Drawn, type LineBrush } from '../extras/vbrush/tool';
import { drawLiveBlob } from './live-stroke';
import { snapOption } from './snap-ends';

const KEY = 'formvector.blobBrush';
// as the Blob Brush always painted: one width, no steadying, and a line stays as open as it was drawn
const settings = loadSettings(KEY, { preset: 'marker', smooth: 45, steady: 'off', taper: 0, autoClose: false, autoFill: false, style: '' });

const plain = (line: VStroke): boolean => line.thin === 0 && !line.taper;
const pixel = (e: Engine): number => 1 / (e.current?.viewport.zoom ?? 1);
const pointsOf = (pts: readonly number[], from = 0): Pt[] => Array.from({ length: Math.floor(pts.length / 3) - from }, (_, i) => ({ x: pts[(i + from) * 3], y: pts[(i + from) * 3 + 1] }));
const pathsIn = (n: VNode | null): PathData => (!n ? [] : n.kind === 'path' ? n.d : (childrenOf(n) ?? []).flatMap(pathsIn));

/** The area a round tip covers on its way along a path. `pen`: as wide all round as it looks where the document is shown
 *  stretched (engine/pen.ts). */
const covered = (d: PathData, size: number, pen: Pen | null): PathData => (pen ? transformPath(strokeToPath(transformPath(d, pen.s), size, 'round', 'round', 4), pen.l) : strokeToPath(d, size, 'round', 'round', 4));

export function blobOutline(pts: Pt[], size: number, pen: Pen | null): PathData {
  if (pts.length > 1) return covered(polyToPath(pts, false), size, pen);
  const p = pen ? applyPt(pen.s, pts[0]) : pts[0], dot = ellipsePath(p.x - size / 2, p.y - size / 2, size, size);
  return pen ? transformPath(dot, pen.l) : dot;
}

/** A line that closed, as a smooth curve through its start. */
function loopOf(line: VStroke, err: number): PathData {
  const ring = centreRing(line).map(([x, y]) => ({ x, y })), a = ring[ring.length - 1], b = ring[1], l = Math.hypot(b.x - a.x, b.y - a.y) || 1, t = { x: (b.x - a.x) / l, y: (b.y - a.y) / l };
  const all = fitCurve([...ring, ring[0]], err, t, { x: -t.x, y: -t.y }), back = all[all.length - 1];
  return [{ closed: true, pts: [{ ...all[0], ix: back.ix, iy: back.iy, smooth: true }, ...all.slice(1, -1)] }];
}

function inkOf(e: Engine, { line, raw, style }: Drawn): PathData {
  const px = pixel(e), doc = e.doc && style?.add ? withStyles(e.doc, [...stylesOf(e.doc), style.style]) : e.doc;
  if (style || !plain(line)) return pathsIn(asSeen(e, makeStroke(line, paintedBase(e)), px, true, doc));
  if (line.closed) return covered(loopOf(line, 0.35 * px), line.size, e.pen);
  // the way the pointer went, up to where its end snapped to
  const pts = pointsOf(raw), last = pts[pts.length - 1], end = pointsOf(line.pts).pop() ?? last;
  return blobOutline(Math.hypot(end.x - last.x, end.y - last.y) > 0.5 * px ? [...pts, end] : pts, line.size, e.pen);
}

function addBlob(ctx: ToolContext, made: Drawn): void {
  const e = ctx.engine, doc = e.doc, ink = inkOf(e, made);
  if (!doc || !ink.length) return;
  const paint = linePaint(e), key = JSON.stringify(paint), box = pathBounds(ink);
  const area = made.line.closed && settings.autoFill && e.fillPaint.type !== 'none' ? areaIn(e, made.line, made.style || !plain(made.line) ? undefined : loopOf(made.line, 0.35 * pixel(e))) : null, solid = area && JSON.stringify(e.fillPaint) === key;
  const merge = allNodes(doc).filter((n) => (n.kind === 'path' || n.kind === 'compound') && isVisible(doc, n.id) && !isLocked(doc, n.id) && n.ap.items.length === 1 && n.ap.items[0].kind === 'fill' && JSON.stringify(n.ap.items[0].paint) === key && rectsTouch(pathBounds(geometryOf(n)?.d ?? []), box));
  const all = [{ d: ink, rule: 'nonzero' as const }, ...(area && solid ? [{ d: area.d, rule: 'nonzero' as const }] : []), ...merge.map((n) => geometryOf(n)).filter((g): g is NonNullable<typeof g> => !!g)];
  const node = asInk({ ...e.makePath(uniteAll(all), { name: 'Blob' }), ap: { items: [fill(paint)], effects: [] } }), nodes = area && !solid ? [area, node] : [node];
  if (!merge.length) { e.addNodes('Blob Brush', nodes); return; }
  const top = merge[merge.length - 1].id;
  e.edit('Blob Brush', (d) => ({ doc: updateNodes(d, merge.map((n) => n.id), (n) => (n.id === top ? nodes : null)), select: nodes.map((n) => n.id) }));
}

// the line in hand as points, one list for as long as it is drawn, which the live curve is fitted to step by step
let trail: { of: readonly number[]; pts: Pt[] } | null = null;

const BLOB: LineBrush = {
  title: 'Blob Brush', max: 500, set: settings,
  save: () => saveSettings(KEY, settings),
  size: (e) => e.options.blobSize,
  resize: (e, v) => e.update({ blobSize: v }),
  add: addBlob,
  show: (ctx, g, line) => {
    const paint = linePaint(ctx.engine);
    if (settings.style || !plain(line) || paint.type === 'none') return false;
    if (trail?.of !== line.pts) trail = { of: line.pts, pts: [] };
    trail.pts.push(...pointsOf(line.pts, trail.pts.length));
    drawLiveBlob(ctx, g, trail.pts, line.size, paint);
    return true;
  },
  more: (e) => [snapOption(e)],
};
addLineBrush('blob', BLOB);

export const blobTool: ExtraTool = {
  id: 'blob', label: 'Blob Brush Tool', group: 'brush', order: 45, shortcut: 'Shift+B',
  acts: ['canvas', 'path', 'compound'],
  icon: () => 'vBlob',
  hint: () => 'Paint filled shapes that merge with touching shapes of the same color. [ and ] change the size.',
  cursor: () => 'none',
  ...lineBrush(BLOB),
};
