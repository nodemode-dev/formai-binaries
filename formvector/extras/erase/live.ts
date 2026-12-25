// An eraser drag as it is seen: each new stretch of the trail is cut out of the objects it crosses, at most once per
// animation frame, and shown as a library drag. Letting go cuts the whole trail from the objects as they were at the
// press, one step. Brush strokes keep their cut samples, so their preview is the result itself; shapes are cut
// stretch by stretch for the preview and once, by the whole trail, on release.
import { geomBounds } from '../../engine/bounds';
import { ellipsePath, pathBounds, polyToPath, rectsTouch } from '../../engine/geometry';
import { strokeToPath } from '../../engine/kernel';
import { eraseRegion } from '../../engine/ops/paths';
import { geometryOf } from '../../engine/pathfinder';
import type { LayerNode, StrokeItem, StrokeNode } from '../../engine/types';
import { nearestEnd, snapReach } from '../../tools/snap-ends';
import { updateNodes, type Doc, type Engine, type PathData, type Pt, type Rect, type ToolContext, type VNode } from '../core';
import { brushIn, brushOut } from '../vbrush/node';
import { simplify } from '../vbrush/outline';
import { strokeCut, type StrokeCut } from './erase';

/** Milliseconds one frame may spend on cutting shapes; what is left waits for the next frame. */
const BUDGET = 7;
/** Trail points within reach of one shape before its trail is thinned on release. */
const LONG = 200;

export function trailRegion(pts: Pt[], size: number): PathData {
  if (pts.length === 1) return ellipsePath(pts[0].x - size / 2, pts[0].y - size / 2, size, size);
  return strokeToPath(polyToPath(pts, false), size, 'round', 'round', 4);
}

export function strokeReach(n: VNode): number {
  return Math.max(0, ...n.ap.items.filter((i): i is StrokeItem => i.kind === 'stroke' && i.paint.type !== 'none').map((i) => i.width)) / 2;
}

const grown = (b: Rect, by: number): Rect => ({ x: b.x - by, y: b.y - by, w: b.w + 2 * by, h: b.h + 2 * by });
const around = (a: Pt, b: Pt, r: number): Rect => ({ x: Math.min(a.x, b.x) - r, y: Math.min(a.y, b.y) - r, w: Math.abs(a.x - b.x) + 2 * r, h: Math.abs(a.y - b.y) + 2 * r });

interface Line { node: VNode; cut: StrokeCut; out: VNode[] | null; made: WeakMap<VNode, VNode> }
/** `wide`: how much wider than the eraser a line is cut, by its own width; 0 for a filled closed shape. */
interface Shape { node: VNode; box: Rect; wide: number; at: number; out: VNode[] | null }

function lineWidthOf(n: VNode): number {
  const d = geometryOf(n)?.d ?? [], filled = n.ap.items.some((i) => i.kind === 'fill' && i.paint.type !== 'none' && i.visible !== false);
  return filled && d.every((sp) => sp.closed) ? 0 : 2 * strokeReach(n);
}

let snapped: { doc: Doc; key: string; of: Doc } | null = null;

/** Where an erasing pressed at `p` begins: on the nearest line or end of the objects this eraser cuts, else at `p`. */
export function eraseStart(ctx: ToolContext, p: Pt, key: string, nodes: (doc: Doc) => VNode[]): { p: Pt; on: boolean } {
  const doc = ctx.engine.doc, k = `${key}|${ctx.engine.selectedIds().join(' ')}`;
  if (!doc) return { p, on: false };
  if (snapped?.doc !== doc || snapped.key !== k) snapped = { doc, key: k, of: { ...doc, layers: [{ ...doc.layers[0], hidden: false, locked: false, children: nodes(doc) } as LayerNode] } };
  const at = nearestEnd(snapped.of, p, snapReach(ctx));
  return at ? { p: at, on: true } : { p, on: false };
}

export interface EraseOf { name: string; size: number; lines: VNode[]; shapes: VNode[]; whole?: boolean; select?: boolean }

export class LiveErase {
  private readonly base: Doc;
  private readonly trail: Pt[] = [];
  private readonly lines: Line[] = [];
  private readonly shapes: Shape[] = [];
  private at = 0;
  private frame = 0;
  private held = false;
  private broken = false;

  constructor(private readonly e: Engine, private readonly of: EraseOf) {
    this.base = e.doc as Doc;
    for (const node of of.lines) {
      const s = brushIn(node), cut = s && strokeCut(s, of.size / 2, of.whole);
      if (cut) this.lines.push({ node, cut, out: null, made: new WeakMap() });
    }
    for (const node of of.shapes) this.shapes.push({ node, box: grown(geomBounds(this.base, node), strokeReach(node)), wide: lineWidthOf(node), at: 0, out: null });
    e.beginDrag(of.name);
  }

  get live(): boolean { return this.e.dragOrigin === this.base; }

  add(p: Pt): void { this.trail.push(p); this.queue(); }

  /** While held the drawing shows untouched (the rectangle of an Alt drag is being pulled out). */
  hold(on: boolean): void {
    if (on === this.held) return;
    this.held = on;
    if (this.live) this.show();
    this.queue();
  }

  private queue(): void {
    if (this.frame || this.held || this.broken || typeof requestAnimationFrame !== 'function') return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      if (!this.live || this.held) return;
      try { this.step(); } catch (err) { this.broken = true; console.error(err); }
    });
  }

  private step(): void {
    let changed = this.cutLines();
    const n = this.trail.length, t0 = performance.now(), regions = new Map<string, { d: PathData; box: Rect }>();
    // the shape longest behind goes first, so with too much to do every shape still gets its turn
    for (const s of this.shapes.filter((x) => x.at < n).sort((a, b) => a.at - b.at)) {
      if (!this.near(s.box, Math.max(0, s.at - 1))) { s.at = n; continue; }
      if (performance.now() - t0 > BUDGET) { this.queue(); break; }
      if (this.cutNew(s, regions)) changed = true;
    }
    if (changed) this.show();
  }

  /** Cuts the trail's points that shape `s` has not seen yet out of what is left of it. */
  private cutNew(s: Shape, regions: Map<string, { d: PathData; box: Rect }>): boolean {
    const from = Math.max(0, s.at - 1), key = `${from},${s.wide}`;
    let r = regions.get(key);
    if (!r) { const d = trailRegion(this.trail.slice(from), this.of.size + s.wide); r = { d, box: pathBounds(d) }; regions.set(key, r); }
    s.at = this.trail.length;
    const { d, box } = r;
    let took = false;
    const out = (s.out ?? [s.node]).flatMap((k) => {
      const left = rectsTouch(grown(geomBounds(this.base, k), strokeReach(k)), box) ? this.cutShape(k, d, s.wide > 0) : null;
      took ||= !!left;
      return left ?? [k];
    });
    if (took) s.out = out;
    return took;
  }

  private cutLines(): boolean {
    let changed = false;
    const t = this.trail;
    for (let i = this.at; i < t.length; i++) for (const l of this.lines) if (l.cut.touch(t[Math.max(0, i - 1)], t[i])) { l.out = null; changed = true; }
    this.at = t.length;
    return changed;
  }

  private linesLeft(into: Map<string, VNode[]>): void {
    for (const l of this.lines) {
      if (!l.out) {
        const left = l.cut.left();
        if (!left) continue;
        l.out = left.map((s) => { let v = l.made.get(s); if (!v) { v = brushOut(s, this.base, l.node); l.made.set(s, v); } return v; });
      }
      into.set(l.node.id, l.out);
    }
  }

  private cutShape(node: VNode, region: PathData, bare = false): VNode[] | null {
    // a region already as wide as the line asks for no second, slow widening
    const n = bare ? ({ ...node, ap: { ...node.ap, items: node.ap.items.filter((i) => i.kind !== 'stroke') } } as VNode) : node;
    const doc: Doc = { ...this.base, layers: [{ ...this.base.layers[0], children: [n] } as LayerNode] };
    const r = eraseRegion(doc, [n.id], region);
    if (r.doc === doc) return null;
    const kids = (r.doc.layers[0] as LayerNode).children;
    return bare ? kids.map((k) => ({ ...k, ap: node.ap })) : kids;
  }

  private near(box: Rect, from: number): boolean {
    const t = this.trail, r = this.of.size / 2;
    for (let i = Math.max(1, from + 1); i < t.length; i++) if (rectsTouch(around(t[i - 1], t[i], r), box)) return true;
    return t.length === 1 && rectsTouch(around(t[0], t[0], r), box);
  }

  /** The trail's region where it passes `box`: the stretches out of its reach would only make the cut slower. */
  private regionAt(box: Rect, size: number): PathData {
    const t = this.trail, r = this.of.size / 2;
    if (t.length < 2) return trailRegion(t, size);
    const runs: Pt[][] = [];
    for (let i = 1, cur: Pt[] = []; i <= t.length; i++) {
      if (i < t.length && rectsTouch(around(t[i - 1], t[i], r), box)) { if (!cur.length) cur.push(t[i - 1]); cur.push(t[i]); }
      else if (cur.length) { runs.push(cur); cur = []; }
    }
    // a very long scribble loses the points that no eye could tell, or its outline alone would take seconds
    const long = runs.reduce((n, c) => n + c.length, 0) > LONG, tol = this.of.size * 0.004;
    const thin = (c: Pt[]): Pt[] => (long ? simplify(c.map((p): [number, number] => [p.x, p.y]), tol).map(([x, y]) => ({ x, y })) : c);
    return strokeToPath(runs.flatMap((c) => polyToPath(thin(c), false)), size, 'round', 'round', 4);
  }

  private show(): void {
    const made = new Map<string, VNode[]>();
    if (!this.held) { this.linesLeft(made); for (const s of this.shapes) if (s.out) made.set(s.node.id, s.out); }
    this.e.dragTo(this.docOf(made));
  }

  private docOf(made: Map<string, VNode[]>): Doc {
    return made.size ? updateNodes(this.base, made.keys(), (n) => { const l = made.get(n.id); return l?.length ? l : null; }) : this.base;
  }

  cancel(): void {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = 0;
    if (this.live) this.e.cancelDrag();
  }

  /** Ends the drag as one step: the whole trail, or `box` instead of it, cut from the objects as they were. */
  commit(box?: PathData): boolean {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = 0;
    if (!this.live) return false;
    const e = this.e, made = new Map<string, VNode[]>(), ids: string[] = [];
    try {
      const bb = box && pathBounds(box);
      if (bb) for (const l of this.lines) { l.cut = strokeCut(brushIn(l.node) as StrokeNode, 0) as StrokeCut; l.cut.within(bb); l.out = null; }
      else this.cutLines();
      this.linesLeft(made);
      for (const left of made.values()) ids.push(...left.map((k) => k.id));
      const n = this.trail.length, regions = new Map<string, { d: PathData; box: Rect }>();
      for (const s of this.shapes) {
        if (bb ? !rectsTouch(s.box, bb) : (s.at === n && !s.out) || !this.near(s.box, 0)) continue;
        // a line cut bit by bit keeps its own points and its cut ends only, so what is shown is the result already
        if (!box && s.wide > 0 && s.at > 0) {
          if (s.at < n && this.near(s.box, s.at - 1)) this.cutNew(s, regions);
          if (s.out) { made.set(s.node.id, s.out); ids.push(...s.out.map((k) => k.id)); }
          continue;
        }
        const left = box ? this.cutShape(s.node, box) : this.cutShape(s.node, this.regionAt(s.box, this.of.size + s.wide), s.wide > 0);
        if (left) { made.set(s.node.id, left); ids.push(...left.map((n) => n.id)); }
      }
      if (made.size) {
        const was = e.doc;
        e.dragTo(this.docOf(made));
        if (e.doc !== was) return e.commitDrag(this.of.select && ids.length ? ids : undefined);
      }
    } catch (err) { e.notice(`${this.of.name}: ${err instanceof Error ? err.message : String(err)}`, 'error'); }
    e.cancelDrag();
    return false;
  }
}
