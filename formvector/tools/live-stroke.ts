// The stroke being drawn, shown as the finished path will look: the same fit, the same paint and the same renderer
// as the document, on the overlay, and the size ring at the pointer.
import { brushOutline } from '../engine/brushes';
import { findNode } from '../engine/doc';
import { anchor, fitCurve, inflate, pathBounds, polyToPath } from '../engine/geometry';
import { BLACK, solid, stroke } from '../engine/paint';
import { penPath } from '../engine/pen';
import { cachedPath, canvas2d, paintStyle, renderNode, type RenderContext } from '../engine/render';
import type { Doc, Engine, Paint, PathData, PathNode, Pt } from '../engine';
import type { Anchor, StrokeItem } from '../engine/types';
import type { ToolContext } from './registry';
import { inView, layerColor } from './util';

const CHUNK = 96;
const FIT = { pts: null as Pt[] | null, err: 0, join: false as false | 'closed' | 'open', n: 0, end: null as Pt | null, done: [] as Anchor[], at: 0, d: [] as PathData };

const unit = (a: Pt, b: Pt): Pt => { const x = b.x - a.x, y = b.y - a.y, l = Math.hypot(x, y) || 1; return { x: x / l, y: y / l }; };
function weld(a: Anchor[], b: Anchor[]): Anchor[] {
  return a.length ? [...a.slice(0, -1), { ...a[a.length - 1], ox: b[0].ox, oy: b[0].oy, smooth: true }, ...b.slice(1)] : b;
}

function offSegment(p: Pt, a: Pt, b: Pt): number {
  const x = b.x - a.x, y = b.y - a.y, t = Math.max(0, Math.min(1, ((p.x - a.x) * x + (p.y - a.y) * y) / (x * x + y * y || 1)));
  return Math.hypot(a.x + x * t - p.x, a.y + y * t - p.y);
}

/** How many of a stroke's points to keep when it is joined to its own start. A line that went on past the start, along
 *  its own beginning, is cut where it came nearest to the start, and a little before that when it passes beside it:
 *  going back from the last point would fold the curve over itself. */
function keptPoints(pts: Pt[], err: number, near: number): number {
  const a = pts[0], n = pts.length, far = (p: Pt): number => Math.hypot(p.x - a.x, p.y - a.y);
  let whole = 0;
  for (let i = 1; i < n; i++) whole += Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y);
  // the beginning of the line: as much of it as a tail may lie on
  let lead = 1;
  for (let s = 0; lead < n - 1 && s < whole * 0.15 + near; lead++) s += Math.hypot(pts[lead].x - pts[lead - 1].x, pts[lead].y - pts[lead - 1].y);
  const onLead = (p: Pt): boolean => { for (let i = 1; i < lead; i++) if (offSegment(p, pts[i - 1], pts[i]) <= near) return true; return false; };
  let k = n - 1;
  for (let i = n - 1, s = 0; i > lead && s <= whole * 0.15 && onLead(pts[i]); i--) {
    if (far(pts[i]) < far(pts[k])) k = i;
    s += Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y);
  }
  if (far(pts[k]) > near) return n;
  let ahead = 1;
  while (ahead < lead && far(pts[ahead]) < near / 2) ahead++;
  const on = unit(a, pts[ahead]), behind = (p: Pt): number => (a.x - p.x) * on.x + (a.y - p.y) * on.y;
  const beside = Math.abs((pts[k].x - a.x) * on.y - (pts[k].y - a.y) * on.x);
  // a last step much shorter than the ones before it makes the fit overshoot
  const step = Math.min(near, Math.hypot(pts[k].x - pts[k - 1].x, pts[k].y - pts[k - 1].y)), room = Math.max(1.5 * beside, Math.min(err, near) / 2, step / 2);
  for (let i = k, s = 0; i > lead && s <= 3 * (room + near); i--) {
    if (behind(pts[i]) >= room) return i + 1;
    s += Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y);
  }
  return k + 1;
}

/** The curve through a stroke's points; with `join` it ends on its own start, closed or left open there. `near` is how
 *  close to the start counts as having come back to it. A long stroke is fitted in runs that share their tangent where they meet, so
 *  each new point costs the same however long the stroke is, and the part drawn long ago no longer moves. */
export function liveFit(drawn: Pt[], err: number, join: false | 'closed' | 'open' = false, near = 0): PathData {
  const end = drawn[drawn.length - 1];
  if (FIT.pts !== drawn || FIT.err !== err || drawn.length <= FIT.at) Object.assign(FIT, { pts: drawn, err, done: [], at: 0 });
  else if (FIT.n === drawn.length && FIT.end === end && FIT.join === join) return FIT.d;
  const ahead = (k: number): Pt | undefined => (k ? unit(drawn[k - 1], drawn[k + 1]) : undefined);
  const run = (from: number): Anchor[] => fitCurve(drawn.slice(from, from + CHUNK + 1), err, ahead(from), unit(drawn[from + CHUNK + 1], drawn[from + CHUNK - 1]));
  while (drawn.length - FIT.at > 2 * CHUNK) { FIT.done = weld(FIT.done, run(FIT.at)); FIT.at += CHUNK; }
  const n = join && drawn.length > 4 ? keptPoints(drawn, err, near) : drawn.length;
  let { done, at } = FIT;
  if (n < at + 2) for (done = [], at = 0; n - at > 2 * CHUNK; at += CHUNK) done = weld(done, run(at));
  const rest = drawn.slice(at, n), all = weld(done, fitCurve(join ? [...rest, drawn[0]] : rest, err, ahead(at)));
  FIT.n = drawn.length; FIT.end = end; FIT.join = join;
  const back = all[all.length - 1];
  FIT.d = [{ closed: join === 'closed', pts: join === 'closed' ? [{ ...all[0], ix: back.ix, iy: back.iy }, ...all.slice(1, -1)] : all }];
  return FIT.d;
}

function liveContext(ctx: ToolContext): RenderContext {
  const e = ctx.engine, v = ctx.view(), p = e.current;
  return { doc: e.doc as Doc, scale: v.zoom, pixelRatio: v.dpr, outline: e.view.outline, outlineColor: layerColor(e), assets: (k) => p?.bitmaps.get(k) ?? null, overprint: e.view.overprintPreview, separation: e.view.separation, pen: e.pen };
}

function layerAlpha(e: Engine): number {
  const p = e.current;
  return (p && findNode(p.doc, p.activeLayer)?.opacity) ?? 1;
}

function asArt(ctx: ToolContext, g: CanvasRenderingContext2D, draw: () => void): void {
  // setting the matrix again as a DOMMatrix makes the Stage's overlay treat it as artwork, not as a hairline
  inView(ctx, g, () => { g.setTransform(g.getTransform()); g.globalAlpha = layerAlpha(ctx.engine); draw(); });
}

function plainLine(ctx: ToolContext, g: CanvasRenderingContext2D, d: PathData, width: number, paint: Paint): void {
  const style = paintStyle(g, liveContext(ctx), paint, inflate(pathBounds(d), width / 2));
  if (!style) return;
  const pen = ctx.engine.pen;
  g.save();
  g.lineCap = 'round'; g.lineJoin = 'round'; g.lineWidth = width; g.strokeStyle = style;
  if (pen) g.transform(pen.l[0], pen.l[1], pen.l[2], pen.l[3], 0, 0);
  g.stroke(cachedPath(pen ? penPath(d, pen) : d));
  g.restore();
}

const SLOW = 8, STOP = 80;
const HEAVY = { pts: null as Pt[] | null, layer: null as ReturnType<typeof canvas2d> | null, view: '', upto: 0, cost: 0, at: 0 };
export function endLive(): void { Object.assign(HEAVY, { pts: null, layer: null, view: '', upto: 0, cost: 0, at: 0 }); }

/** Draws the stroke as its finished node. A brush too slow for every frame is drawn as often as there is time for, and
 *  the newest part of the line is a plain stroke of the brush's width until the next time. */
export function drawLive(ctx: ToolContext, g: CanvasRenderingContext2D, pts: Pt[], node: () => PathNode, paint: Paint, width: number, brushed: boolean): void {
  if (HEAVY.pts !== pts) { endLive(); HEAVY.pts = pts; }
  const H = HEAVY, now = (): number => performance.now(), t0 = now();
  // many small pieces cost most after the drawing calls are made; how late the next frame comes tells
  const late = (add: (ms: number) => void): void => { requestAnimationFrame(() => { if (H.pts === pts) add(now() - t0 - 17); }); };
  if (!brushed || (!H.layer && H.cost < SLOW)) {
    asArt(ctx, g, () => renderNode(g, node(), liveContext(ctx)));
    const own = now() - t0;
    if (brushed) late((ms) => { H.cost += (Math.max(own, ms) - H.cost) * 0.1; });
    return;
  }
  const v = ctx.view(), o = v.toScreen({ x: 0, y: 0 }), w = g.canvas.width, h = g.canvas.height, view = `${v.zoom}|${o.x}|${o.y}|${w}|${h}`;
  if (!H.layer || H.layer.canvas.width !== w || H.layer.canvas.height !== h) H.layer = canvas2d(w, h);
  const c = H.layer.ctx, stale = H.upto !== pts.length && H.cost < STOP;
  if (view !== H.view || (stale && t0 - H.at >= 2 * H.cost)) {
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.clearRect(0, 0, w, h);
    inView(ctx, g, () => c.setTransform(g.getTransform()));
    renderNode(c, node(), liveContext(ctx));
    H.at = now(); H.cost = H.at - t0; H.upto = pts.length; H.view = view;
    late((ms) => { H.cost = Math.max(H.cost, ms); if (H.cost < SLOW / 2) H.layer = null; });
  } else if (stale) ctx.redraw();
  g.save();
  g.setTransform(1, 0, 0, 1, 0, 0);
  g.globalAlpha = layerAlpha(ctx.engine);
  g.drawImage(H.layer.canvas as CanvasImageSource, 0, 0);
  g.restore();
  if (H.upto < pts.length) asArt(ctx, g, () => plainLine(ctx, g, polyToPath(pts.slice(Math.max(0, H.upto - 1)), false), width, paint));
}

export function drawLiveBlob(ctx: ToolContext, g: CanvasRenderingContext2D, pts: Pt[], size: number, paint: Paint): void {
  asArt(ctx, g, () => plainLine(ctx, g, pts.length > 1 ? liveFit(pts, 0.3 / ctx.view().zoom, false) : polyToPath([pts[0], pts[0]], false), size, paint));
}

const spans = new WeakMap<object, { width: number; span: number }>();
/** How wide a line of this stroke width comes out with the brush. */
export function brushSpan(e: Engine, id: string | null, width: number): number {
  const doc = e.doc, def = id ? doc?.brushes.find((b) => b.id === id) : null;
  if (!doc || !def) return width;
  const b = def.brush;
  if (b.type === 'calligraphic' || b.type === 'bristle') return b.size * width;
  if (b.type === 'art' && !b.stretch) return width;
  const hit = spans.get(def);
  if (hit?.width === width) return hit.span;
  const item: StrokeItem = { ...stroke(solid(BLACK), width), brush: def.id };
  let span = width;
  try {
    const box = pathBounds(brushOutline(doc, def, [{ closed: false, pts: [anchor(0, 0), anchor(100 + width * 40, 0)] }], item).flatMap((x) => x.d));
    if (Number.isFinite(box.h) && box.h > 0) span = box.h;
  } catch { /* the plain width then */ }
  spans.set(def, { width, span });
  return span;
}

/** The ring at the pointer: round for a line, which is even in every view; with `area`, the shape a circle of the
 *  document has in a stretched view, for a tool that works on what is inside it. */
export function sizeRing(ctx: ToolContext, g: CanvasRenderingContext2D, at: Pt | null, size: number, area = false): void {
  if (!at) return;
  const v = ctx.view(), s = v.toScreen(at), r = Math.max(2, (size / 2) * v.zoom), ring = new Path2D(), k = r / v.zoom;
  if (!area || !ctx.engine.shown) ring.arc(s.x, s.y, r, 0, Math.PI * 2);
  else for (let i = 0; i <= 64; i++) { const a = (i * Math.PI) / 32, q = v.toScreen({ x: at.x + Math.cos(a) * k, y: at.y + Math.sin(a) * k }); if (i) ring.lineTo(q.x, q.y); else ring.moveTo(q.x, q.y); }
  g.save();
  for (const [color, w] of [['rgba(0, 0, 0, 0.55)', 3], ['#ffffff', 1]] as const) { g.strokeStyle = color; g.lineWidth = w; g.stroke(ring); }
  g.restore();
}
