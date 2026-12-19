// The Fill tool's area finder, ported from FormMorpheus 0.91.0 ui/vector-fill.ts: the closed area under a click,
// bounded by brush strokes (gap lines included) and stroked paths, with breaks up to `gap` bridged. The lines are
// drawn into a mask grown by the gap, the area is flooded from the click, grown again so it tucks under the lines,
// and its edges are traced into rings.
import { allNodes, isVisible, type Doc, type PathData, type Rect, type VNode } from '../core';
import { cachedPath } from '../../engine/render';
import { nodePath } from '../../engine/bounds';
import { lowerNode } from '../../engine/kinds';
import { simplify, type Ring } from '../vbrush/outline';
import { brushIn } from '../vbrush/node';

export type FillResult = { rings: Ring[] } | { error: 'leak' | 'line' | 'tiny' };
export const FILL_GAPS: ReadonlyArray<readonly [number, string]> = [[0, 'No gap'], [3, 'Small gaps'], [8, 'Medium gaps'], [16, 'Large gaps']];

const MAX_SIDE = 2048;

type Ctx = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
function surface(w: number, h: number): Ctx | null {
  if (typeof OffscreenCanvas !== 'undefined') return new OffscreenCanvas(w, h).getContext('2d', { willReadFrequently: true });
  const c = document.createElement('canvas');
  c.width = w; c.height = h;
  return c.getContext('2d', { willReadFrequently: true });
}

function grow(m: Uint8Array, w: number, h: number, r: number): Uint8Array {
  if (r <= 0) return m;
  const tmp = new Uint8Array(m.length), out = new Uint8Array(m.length);
  for (let y = 0; y < h; y++) {
    let last = -Infinity;
    for (let x = 0; x < w; x++) { if (m[y * w + x]) last = x; if (x - last <= r) tmp[y * w + x] = 1; }
    last = Infinity;
    for (let x = w - 1; x >= 0; x--) { if (m[y * w + x]) last = x; if (last - x <= r) tmp[y * w + x] = 1; }
  }
  for (let x = 0; x < w; x++) {
    let last = -Infinity;
    for (let y = 0; y < h; y++) { if (tmp[y * w + x]) last = y; if (y - last <= r) out[y * w + x] = 1; }
    last = Infinity;
    for (let y = h - 1; y >= 0; y--) { if (tmp[y * w + x]) last = y; if (last - y <= r) out[y * w + x] = 1; }
  }
  return out;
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
  return allNodes(doc).filter((n) => !n.hidden && !skip?.has(n.id) && (n.kind === 'stroke' || !!brushIn(n) || ((n.kind === 'path' || n.kind === 'compound') && !(n.kind === 'path' && n.guide) && strokeWidth(n) > 0)) && isVisible(doc, n.id));
}

interface Mask { wall: Uint8Array; w: number; h: number; s: number; r: Rect }

function wallMask(doc: Doc, r: Rect, gap: number, skip?: Set<string>): Mask | null {
  const s = Math.min(4, MAX_SIDE / Math.max(r.w, r.h, 1));
  const w = Math.ceil(r.w * s) + 2, h = Math.ceil(r.h * s) + 2;
  const ctx = surface(w, h);
  if (!ctx) return null;
  ctx.setTransform(s, 0, 0, s, 1 - r.x * s, 1 - r.y * s);
  ctx.fillStyle = '#000'; ctx.strokeStyle = '#000'; ctx.lineJoin = 'round'; ctx.lineCap = 'round';
  for (const node of wallNodes(doc, skip)) {
    const n = brushIn(node);
    if (n) {
      const lp = (node.kind === 'path' ? node : lowerNode(n, doc)) as { d: PathData }, p = cachedPath(lp.d);
      ctx.fill(p, 'nonzero');
      if (gap > 0) { ctx.lineWidth = gap * 2; ctx.stroke(p); }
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
    ctx.lineWidth = Math.max(0.5 / s, strokeWidth(node) + gap * 2);
    ctx.stroke(cachedPath(d));
  }
  const img = ctx.getImageData(0, 0, w, h).data;
  const wall = new Uint8Array(w * h);
  for (let i = 0; i < w * h; i++) wall[i] = img[i * 4 + 3] > 96 ? 1 : 0;
  return { wall, w, h, s, r };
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

function areaRings(area: Uint8Array, m: Mask, gap: number): Ring[] {
  const { w, h, s, r } = m;
  const grown = grow(area, w, h, Math.max(1, Math.ceil((gap + 1.5) * s)));
  return trace(grown, w, h)
    .map((ring) => chaikin(simplify(ring.map(([px, py]): [number, number] => [(px - 1) / s + r.x, (py - 1) / s + r.y]), 1.1 / s, true), 2 / s))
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
  const rings = areaRings(area, mk, gap);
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
    const rings = areaRings(area, mk, gap);
    if (rings.length) out.push(rings);
  }
  return out;
}
