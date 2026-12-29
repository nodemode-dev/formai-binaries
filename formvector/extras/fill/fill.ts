// The Fill tool's area finder, ported from FormMorpheus 0.91.0 ui/vector-fill.ts: the closed area under a click,
// bounded by brush strokes (gap lines included), painted lines and stroked paths, with breaks up to `gap` bridged. The
// lines are drawn into a mask grown by the gap, the area is flooded from the click and spreads under the lines to the
// paths they run along, and its edges are traced into rings that follow those paths.
import { allNodes, isVisible, type Doc, type PathData, type Rect, type VNode } from '../core';
import { cachedPath } from '../../engine/render';
import { context2d } from '../../engine/canvas';
import { nodePath } from '../../engine/bounds';
import { strokeOutline } from '../../engine/effects';
import { centresOf, followLines, type Centre } from './centre';
import { isInk } from './shapes';
import { simplify, type Ring } from '../vbrush/outline';
import { brushIn, strokePath } from '../vbrush/node';

export type FillResult = { rings: Ring[] } | { error: 'leak' | 'line' | 'tiny' };
export const FILL_GAPS: ReadonlyArray<readonly [number, string]> = [[0, 'No gap'], [3, 'Small gaps'], [8, 'Medium gaps'], [16, 'Large gaps']];

const MAX_SIDE = 2048;

type Ctx = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
function surface(w: number, h: number): Ctx | null {
  return context2d(w, h, { willReadFrequently: true });
}

/** The area with its share of the ink around it: up to the path of each line, and where a line has none, as far as what
 *  lies on the ink's other side has to go. Both sides spread through the ink at one speed, so it is parted in its middle
 *  wherever the paths leave an opening. */
function spread(area: Uint8Array, { wall, path, w, h }: Mask): Uint8Array {
  const n = w * h, side = new Uint8Array(n), queue = new Int32Array(n);
  let end = 0;
  for (let i = 0; i < n; i++) if (!wall[i]) side[i] = area[i] ? 1 : 2;
  const around = (i: number, f: (j: number) => void): void => { const x = i % w; if (x > 0) f(i - 1); if (x < w - 1) f(i + 1); if (i >= w) f(i - w); if (i < n - w) f(i + w); };
  for (let i = 0; i < n; i++) { if (wall[i]) continue; let edge = false; around(i, (j) => { if (wall[j]) edge = true; }); if (edge) queue[end++] = i; }
  for (let k = 0; k < end; k++) {
    const own = side[queue[k]];
    around(queue[k], (j) => {
      if (path[j]) { if (own === 1) side[j] = 1; } else if (!side[j]) { side[j] = own; queue[end++] = j; }
    });
  }
  // a pocket between paths that lie close together, reached from neither side, belongs to the area it borders on
  for (let i = 0; i < n; i++) {
    if (side[i] || path[i]) continue;
    const pocket = [i], rim: number[] = [];
    let mine = false;
    side[i] = 2;
    for (let k = 0; k < pocket.length; k++) around(pocket[k], (j) => { if (path[j]) { rim.push(j); if (side[j] === 1) mine = true; } else if (!side[j]) { side[j] = 2; pocket.push(j); } });
    if (mine) { for (const j of pocket) side[j] = 1; for (const j of rim) side[j] = 1; }
  }
  for (let i = 0; i < n; i++) if (side[i] === 2) side[i] = 0;
  return side;
}

function trace(m: Uint8Array, w: number, h: number): Ring[] {
  const at = (x: number, y: number): boolean => x >= 0 && y >= 0 && x < w && y < h && m[y * w + x] === 1;
  const next = new Map<number, number[]>();
  const key = (x: number, y: number): number => y * (w + 1) + x;
  const edge = (ax: number, ay: number, bx: number, by: number): void => {
    const k = key(ax, ay), list = next.get(k);
    if (list) list.push(key(bx, by)); else next.set(k, [key(bx, by)]);
  };
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    if (!at(x, y)) continue;
    if (!at(x, y - 1)) edge(x + 1, y, x, y);
    if (!at(x, y + 1)) edge(x, y + 1, x + 1, y + 1);
    if (!at(x - 1, y)) edge(x, y, x, y + 1);
    if (!at(x + 1, y)) edge(x + 1, y + 1, x + 1, y);
  }
  const rings: Ring[] = [];
  for (const [start] of next) {
    let list = next.get(start);
    while (list && list.length) {
      const ring: Ring = [];
      let cur = start;
      for (let guard = 0; guard < w * h * 4; guard++) {
        ring.push([cur % (w + 1), Math.floor(cur / (w + 1))]);
        const outs = next.get(cur);
        if (!outs || !outs.length) break;
        cur = outs.pop() as number;
        if (cur === start) break;
      }
      if (ring.length >= 4) rings.push(ring);
      list = next.get(start);
    }
  }
  return rings;
}

function chaikin(r: Ring, most: number): Ring {
  if (r.length < 3) return r;
  const out: Ring = [];
  for (let i = 0; i < r.length; i++) {
    const [ax, ay] = r[i], [bx, by] = r[(i + 1) % r.length];
    const len = Math.hypot(bx - ax, by - ay), k = len > 0 ? Math.min(0.25, most / len) : 0.25;
    out.push([ax + (bx - ax) * k, ay + (by - ay) * k], [bx + (ax - bx) * k, by + (ay - by) * k]);
  }
  return out;
}

const strokeWidth = (n: VNode): number => n.ap.items.reduce((m, i) => (i.kind === 'stroke' && i.visible && i.paint.type !== 'none' ? Math.max(m, i.width) : m), 0);

export function wallNodes(doc: Doc, skip?: Set<string>): VNode[] {
  return allNodes(doc).filter((n) => !n.hidden && !skip?.has(n.id) && (n.kind === 'stroke' || !!brushIn(n) || isInk(n) || ((n.kind === 'path' || n.kind === 'compound') && !(n.kind === 'path' && n.guide) && strokeWidth(n) > 0)) && isVisible(doc, n.id));
}

interface Mask { wall: Uint8Array; path: Uint8Array; lines: Centre[]; w: number; h: number; s: number; r: Rect }

function wallMask(doc: Doc, r: Rect, gap: number, skip?: Set<string>): Mask | null {
  const s = Math.min(4, MAX_SIDE / Math.max(r.w, r.h, 1));
  const w = Math.ceil(r.w * s) + 2, h = Math.ceil(r.h * s) + 2;
  const ctx = surface(w, h);
  if (!ctx) return null;
  ctx.setTransform(s, 0, 0, s, 1 - r.x * s, 1 - r.y * s);
  ctx.fillStyle = '#000'; ctx.strokeStyle = '#000'; ctx.lineJoin = 'round'; ctx.lineCap = 'round';
  const nodes = wallNodes(doc, skip);
  const ink = (d: PathData): void => { const p = cachedPath(d); ctx.fill(p, 'nonzero'); if (gap > 0) { ctx.lineWidth = gap * 2; ctx.stroke(p); } };
  for (const node of nodes) {
    const n = brushIn(node);
    if (n) {
      ink((node.kind === 'path' ? node : strokePath(n, doc)).d);
      if (n.pts.length >= 6) {
        const c = new Path2D();
        for (let k = 0; k + 2 < n.pts.length; k += 3) (k ? c.lineTo(n.pts[k], n.pts[k + 1]) : c.moveTo(n.pts[k], n.pts[k + 1]));
        if (n.closed) c.closePath();
        ctx.lineWidth = Math.max(0.5 / s, gap * 2);
        ctx.stroke(c);
      }
      continue;
    }
    const d = nodePath(node);
    if (!d) continue;
    if (isInk(node)) { ink(d); continue; }
    for (const i of node.ap.items) if (i.kind === 'stroke' && i.visible && i.profile?.length) ink(strokeOutline(d, i));
    ctx.lineWidth = Math.max(0.5 / s, strokeWidth(node) + gap * 2);
    ctx.stroke(cachedPath(d));
  }
  const read = (): Uint8Array => { const img = ctx.getImageData(0, 0, w, h).data, out = new Uint8Array(w * h); for (let i = 0; i < w * h; i++) out[i] = img[i * 4 + 3] > 96 ? 1 : 0; return out; };
  const wall = read(), lines = nodes.flatMap((n) => (isInk(n) ? [] : centresOf(n)));
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, w, h);
  ctx.restore();
  ctx.lineWidth = 1 / s;
  for (const { pts } of lines) { ctx.beginPath(); pts.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.stroke(); }
  const path = read();
  for (let i = 0; i < w * h; i++) if (path[i]) wall[i] = 1;
  return { wall, path, lines, w, h, s, r };
}

function flood(wall: Uint8Array, area: Uint8Array, w: number, h: number, sx: number, sy: number, seen?: Uint8Array): number {
  const stack: number[] = [sx, sy];
  let count = 0, leak = false;
  while (stack.length) {
    const py = stack.pop() as number, px0 = stack.pop() as number;
    if (area[py * w + px0]) continue;
    let lx = px0;
    while (lx > 0 && !wall[py * w + lx - 1] && !area[py * w + lx - 1]) lx--;
    let rx = px0;
    while (rx < w - 1 && !wall[py * w + rx + 1] && !area[py * w + rx + 1]) rx++;
    if (lx <= 0 || rx >= w - 1 || py <= 0 || py >= h - 1) { if (!seen) return -1; leak = true; }
    for (let xx = lx; xx <= rx; xx++) {
      if (area[py * w + xx]) continue;
      area[py * w + xx] = 1;
      if (seen) seen[py * w + xx] = 1;
      count++;
      for (const ny of [py - 1, py + 1]) {
        if (ny < 0 || ny >= h) continue;
        const i = ny * w + xx;
        if (!wall[i] && !area[i] && (xx === lx || wall[i - 1] || area[i - 1])) stack.push(xx, ny);
      }
    }
  }
  return leak ? -1 : count;
}

const sizeOf = (r: Ring): number => Math.abs(r.reduce((a, [x, y], i) => { const [u, v] = r[(i + 1) % r.length]; return a + x * v - u * y; }, 0)) / 2;

function areaRings(area: Uint8Array, m: Mask): Ring[] {
  const { w, h, s, r, lines } = m;
  return trace(spread(area, m), w, h)
    .filter((ring) => sizeOf(ring) > 6)
    .map((ring) => {
      const edge = simplify(ring.map(([px, py]): [number, number] => [(px - 1) / s + r.x, (py - 1) / s + r.y]), 1.1 / s, true);
      return followLines(edge, lines, 2.5 / s) ?? chaikin(edge, 2 / s);
    })
    .filter((ring) => ring.length >= 3);
}

export function fillAt(doc: Doc, region: Rect, x: number, y: number, gap: number, skip?: Set<string>): FillResult {
  const mk = wallMask(doc, region, gap, skip);
  if (!mk) return { error: 'leak' };
  const { wall, w, h, s } = mk;
  const sx = Math.round((x - region.x) * s + 1), sy = Math.round((y - region.y) * s + 1);
  if (sx <= 0 || sy <= 0 || sx >= w - 1 || sy >= h - 1) return { error: 'leak' };
  if (wall[sy * w + sx]) return gap > 0 ? fillAt(doc, region, x, y, Math.floor(gap / 2), skip) : { error: 'line' };
  const area = new Uint8Array(w * h);
  const count = flood(wall, area, w, h, sx, sy);
  if (count < 0) return { error: 'leak' };
  if (count < 4) return { error: 'tiny' };
  const rings = areaRings(area, mk);
  return rings.length ? { rings } : { error: 'tiny' };
}

export function fillAllIn(doc: Doc, region: Rect, lasso: Ring, gap: number, skip?: Set<string>): Ring[][] {
  const mk = wallMask(doc, region, gap, skip);
  if (!mk || lasso.length < 3) return [];
  const { wall, w, h, s } = mk;
  const lctx = surface(w, h);
  if (!lctx) return [];
  lctx.setTransform(s, 0, 0, s, 1 - region.x * s, 1 - region.y * s);
  lctx.beginPath();
  lasso.forEach(([x, y], i) => (i ? lctx.lineTo(x, y) : lctx.moveTo(x, y)));
  lctx.closePath();
  lctx.fillStyle = '#000';
  lctx.fill();
  const inLasso = lctx.getImageData(0, 0, w, h).data;
  const seen = new Uint8Array(w * h), out: Ring[][] = [];
  for (let i = 0; i < w * h; i++) {
    if (seen[i] || wall[i] || inLasso[i * 4 + 3] < 128) continue;
    const area = new Uint8Array(w * h);
    const count = flood(wall, area, w, h, i % w, Math.floor(i / w), seen);
    if (count < 4) continue;
    const rings = areaRings(area, mk);
    if (rings.length) out.push(rings);
  }
  return out;
}
