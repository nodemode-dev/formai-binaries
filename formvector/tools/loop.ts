import { childrenOf, clipIndexOf } from '../engine/doc';
import { apply, flattenSub, insideFill, mul, rectCorners, rectsTouch } from '../engine/geometry';
import { geomBounds, nodePath } from '../engine/bounds';
import { liveChildren } from '../engine/live';
import { liveArt } from '../engine/pathfinder';
import { instanceArt } from '../engine/symbolism';
import { layoutText } from '../engine/text';
import { brushIn } from '../extras/vbrush/node';
import { loadSettings, saveSettings } from '../extras/settings';
import type { Doc, Engine, Mat, PathData, Pt, Rect, VNode } from '../engine';
import { dashed, type OptionSpec, type ToolContext } from './registry';

const KEY = 'formvector.select';
const pick = loadSettings(KEY, { by: 'rectangle', touch: false });
export const freehand = (): boolean => pick.by === 'freehand';
export const loopTouch = (): boolean => pick.touch;

export function pickOptions(e: Engine, objects: boolean): OptionSpec[] {
  const set = (patch: Partial<typeof pick>): void => { Object.assign(pick, patch); saveSettings(KEY, pick); e.emit('options', null); };
  const by: OptionSpec = { kind: 'segment', label: 'Select by', choices: [{ id: 'rectangle', label: 'Rectangle' }, { id: 'freehand', label: 'Freehand' }], get: () => (freehand() ? 'freehand' : 'rectangle'), set: (v) => set({ by: v }) };
  return objects ? [by, { kind: 'toggle', label: 'Include Intersection', get: loopTouch, set: (v) => set({ touch: v }), when: freehand }] : [by];
}

/** Where a loop drawn past its own start came back to it (in its last quarter), or -1. */
function backAt(pts: Pt[]): number {
  const s = pts[0], run = [0];
  for (let i = 1; i < pts.length; i++) run.push(run[i - 1] + Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y));
  const total = run[run.length - 1];
  let at = -1, best = Math.min(total / 10, Math.hypot(pts[pts.length - 1].x - s.x, pts[pts.length - 1].y - s.y));
  for (let i = pts.length - 2; i > 1 && run[i] >= total * 0.75; i--) { const d = Math.hypot(pts[i].x - s.x, pts[i].y - s.y); if (d < best) { best = d; at = i; } }
  return at;
}

/** The area inside a hand-drawn loop: the loop closed from its end, and, drawn past its start, the full turn before
 *  that too, so the overlap leaves no gap. Edges are sorted into horizontal bands: a test looks at a few of them. */
export class Loop {
  readonly box: Rect;
  private readonly bands: number[][];
  private readonly step: number;
  private readonly back: number;

  constructor(readonly pts: Pt[]) {
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const p of pts) { x0 = Math.min(x0, p.x); y0 = Math.min(y0, p.y); x1 = Math.max(x1, p.x); y1 = Math.max(y1, p.y); }
    this.box = { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
    const n = Math.max(1, Math.min(256, pts.length >> 1));
    this.step = this.box.h / n || 1;
    this.bands = Array.from({ length: n }, () => []);
    this.back = pts.length > 4 ? backAt(pts) : -1;
    for (let i = 0; i < pts.length + (this.back > 0 ? 1 : 0); i++) {
      const a = this.from(i), b = this.end(i), last = this.band(Math.max(a.y, b.y));
      for (let k = this.band(Math.min(a.y, b.y)); k <= last; k++) this.bands[k].push(i);
    }
  }

  private from(i: number): Pt { return this.pts[i] ?? this.pts[this.back]; }
  private end(i: number): Pt { return this.pts[i + 1] ?? this.pts[0]; }
  private band(y: number): number { return Math.max(0, Math.min(this.bands.length - 1, Math.floor((y - this.box.y) / this.step))); }

  has(p: Pt): boolean {
    const r = this.box;
    if (!(p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h)) return false;
    const n = this.pts.length;
    let all = 0, turn = 0;
    for (const i of this.bands[this.band(p.y)]) {
      const a = this.from(i), b = this.end(i), side = (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y);
      const w = a.y <= p.y ? (b.y > p.y && side > 0 ? 1 : 0) : b.y <= p.y && side < 0 ? -1 : 0;
      if (i < n) all += w;
      if (i < this.back || i === n) turn += w;
    }
    return all !== 0 || turn !== 0;
  }

  /** Where the line a-b meets the loop, as parts of its length. */
  private cuts(a: Pt, b: Pt): number[] {
    const out: number[] = [], r = this.box, x0 = Math.min(a.x, b.x), x1 = Math.max(a.x, b.x), y0 = Math.min(a.y, b.y), y1 = Math.max(a.y, b.y);
    if (x1 < r.x || x0 > r.x + r.w || y1 < r.y || y0 > r.y + r.h) return out;
    const dx = b.x - a.x, dy = b.y - a.y, last = this.band(y1);
    for (let k = this.band(y0); k <= last; k++) for (const i of this.bands[k]) {
      const c = this.from(i), d = this.end(i);
      if ((c.x < x0 && d.x < x0) || (c.x > x1 && d.x > x1) || (c.y < y0 && d.y < y0) || (c.y > y1 && d.y > y1)) continue;
      const ex = d.x - c.x, ey = d.y - c.y, den = dx * ey - dy * ex;
      if (!den) continue;
      const t = ((c.x - a.x) * ey - (c.y - a.y) * ex) / den, u = ((c.x - a.x) * dy - (c.y - a.y) * dx) / den;
      if (t >= 0 && t <= 1 && u >= 0 && u <= 1) out.push(t);
    }
    return out;
  }

  /** The whole line lies inside. A loop that overlaps itself has edges inside its own area: meeting one is not leaving. */
  holds(line: Pt[]): boolean {
    if (!line.length || !this.has(line[0]) || !this.has(line[line.length - 1])) return false;
    for (let i = 1; i < line.length; i++) {
      const a = line[i - 1], b = line[i], ts = this.cuts(a, b);
      if (!ts.length) continue;
      ts.push(0, 1);
      ts.sort((p, q) => p - q);
      for (let k = 1; k < ts.length; k++) {
        const t = (ts[k - 1] + ts[k]) / 2;
        if (ts[k] - ts[k - 1] > 1e-6 && !this.has({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t })) return false;
      }
    }
    return true;
  }

  meets(line: Pt[]): boolean { return line.some((p, i) => (i ? this.cuts(line[i - 1], p).length > 0 : this.has(p))); }
}

const ring = (pts: Pt[]): Pt[] => (pts.length > 1 ? [...pts, pts[0]] : pts);
const lines = (d: PathData, tol: number, close: boolean): Pt[][] => d.filter((sp) => sp.pts.length).map((sp) => { const pts = flattenSub(sp, tol); return sp.closed || close ? ring(pts) : pts; });
const filled = (n: VNode): boolean => n.ap.items.some((i) => i.kind === 'fill' && i.paint.type !== 'none');

/** The outline of an object without a path of its own: text, a picture, a mesh. */
function frameOf(doc: Doc, n: VNode): Pt[] {
  if (n.kind === 'text' && n.mode !== 'path') return rectCorners(layoutText(n).bounds).map((p) => apply(n.xf, p.x, p.y));
  if (n.kind === 'image' && n.warp) {
    const { cols, rows, pts } = n.warp, W = cols + 1, out: Pt[] = [];
    for (let i = 0; i < cols; i++) out.push(pts[i]);
    for (let j = 0; j < rows; j++) out.push(pts[j * W + cols]);
    for (let i = cols; i > 0; i--) out.push(pts[rows * W + i]);
    for (let j = rows; j > 0; j--) out.push(pts[j * W]);
    return out;
  }
  if (n.kind === 'image') return rectCorners({ x: 0, y: 0, w: n.w, h: n.h }).map((p) => apply(n.xf, p.x, p.y));
  return rectCorners(geomBounds(doc, n));
}

function partsOf(doc: Doc, n: VNode, touch: boolean): VNode[] | null {
  if (n.kind === 'blend' || n.kind === 'envelope' || n.kind === 'repeat') return liveChildren(doc, n).filter((c) => !c.hidden);
  const ch = childrenOf(n);
  if (!ch) return null;
  if ((n.kind === 'group' || n.kind === 'layer') && n.clip && ch.length) { const shape = ch[clipIndexOf(n)]; return touch ? ch.filter((c) => !c.hidden || c === shape) : [shape]; }
  const art = n.kind === 'group' ? liveArt(n) : null;
  return (art?.length ? art : ch).filter((c) => !c.hidden);
}

/** Whether a loop picks an object: all of it inside, or with `touch` any of it. A brush stroke lies inside when its
 *  centre line does, as a path with a stroke does, and is touched where its ink is. `m` places the art of a symbol. */
export function loopTakes(doc: Doc, n: VNode, loop: Loop, touch: boolean, tol: number, m: Mat | null = null): boolean {
  const put = (line: Pt[]): Pt[] => (m ? line.map((p) => apply(m, p.x, p.y)) : line);
  const centre = brushIn(n);
  if (centre) {
    const pts: Pt[] = [];
    for (let i = 0; i + 2 < centre.pts.length; i += 3) pts.push({ x: centre.pts[i], y: centre.pts[i + 1] });
    const line = put(centre.closed ? ring(pts) : pts);
    if (!touch) return loop.holds(line);
    if (loop.meets(line)) return true;
  }
  if (!m && !rectsTouch(geomBounds(doc, n), loop.box)) return false;
  if (n.kind === 'symbol') { const art = instanceArt(doc, n); if (art) return loopTakes(doc, art, loop, touch, tol, m ? mul(m, n.xf) : n.xf); }
  const d = nodePath(n);
  if (d) {
    const fill = filled(n), ls = lines(d, tol, fill);
    if (!touch) return ls.length > 0 && ls.every((l) => loop.holds(put(l)));
    if (ls.some((l) => loop.meets(put(l)))) return true;
    if (!fill) return false;
    const rule = n.kind === 'path' || n.kind === 'compound' ? n.rule : 'nonzero';
    return m ? new Loop(ls.flatMap(put)).has(loop.pts[0]) : insideFill(d, loop.pts[0], rule);
  }
  const parts = partsOf(doc, n, touch);
  if (parts) return touch ? parts.some((c) => loopTakes(doc, c, loop, touch, tol, m)) : parts.length > 0 && parts.every((c) => loopTakes(doc, c, loop, touch, tol, m));
  const frame = put(ring(frameOf(doc, n)));
  return touch ? loop.meets(frame) || new Loop(frame).has(loop.pts[0]) : loop.holds(frame);
}

export function drawLoop(ctx: ToolContext, g: CanvasRenderingContext2D, pts: Pt[]): void {
  if (pts.length < 2) return;
  const v = ctx.view(), s = pts.map((p) => v.toScreen(p)), first = s[0], last = s[s.length - 1];
  dashed(ctx, g, () => { g.moveTo(last.x, last.y); g.lineTo(first.x, first.y); });
  g.save();
  g.lineJoin = 'round';
  g.beginPath();
  s.forEach((p, i) => (i ? g.lineTo(p.x, p.y) : g.moveTo(p.x, p.y)));
  g.lineWidth = 3; g.strokeStyle = '#fff'; g.stroke();
  g.lineWidth = 1.25; g.strokeStyle = ctx.paint().accent; g.stroke();
  g.restore();
}
