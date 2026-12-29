// The outline of a line with width points: its two sides with the stroke's own corners, and its caps.
import { anchor, bezTangent, dist, reversePath, segments } from './geometry';
import type { Anchor, Pt, StrokeItem, SubPath } from './types';

type Look = Pick<StrokeItem, 'cap' | 'join' | 'miter'>;

const unit = (a: Pt, b: Pt): Pt => { const x = b.x - a.x, y = b.y - a.y, l = Math.hypot(x, y); return l > 1e-9 ? { x: x / l, y: y / l } : { x: 0, y: 0 }; };
const turnOf = (a: Pt, b: Pt): number => Math.atan2(a.x * b.y - a.y * b.x, a.x * b.x + a.y * b.y);
const at = (p: Pt, v: Pt, k: number): Anchor => anchor(p.x + v.x * k, p.y + v.y * k);
const lift = (d: Pt): Pt => ({ x: -d.y, y: d.x });

/** An arc round `c` that starts at `c + v` and goes on by `turn` radians, as curves of at most a quarter turn. */
function arc(c: Pt, v: Pt, turn: number): Anchor[] {
  const n = Math.max(1, Math.ceil(Math.abs(turn) / (Math.PI / 2) - 1e-6)), step = turn / n, k = (4 / 3) * Math.tan(step / 4);
  return Array.from({ length: n + 1 }, (_, i) => {
    const s = Math.sin(step * i), o = Math.cos(step * i), x = v.x * o - v.y * s, y = v.x * s + v.y * o, px = c.x + x, py = c.y + y;
    const a = anchor(px, py, i ? px + y * k : px, i ? py - x * k : py, i < n ? px - y * k : px, i < n ? py + x * k : py);
    return i && i < n ? { ...a, smooth: true } : a;
  });
}

/** Which points of a flattened line are corners of the path. The steps of a flattened curve turn as well, but nothing
 *  is joined there. `pts` holds the start of each segment, in order. */
function cornerPoints(sp: SubPath, pts: readonly Pt[]): boolean[] {
  const out = pts.map(() => false), segs = segments(sp), sharp = (i: number, j: number): boolean => Math.abs(turnOf(bezTangent(segs[i], 1), bezTangent(segs[j], 0))) > 0.02;
  for (let k = 1, from = 1; k < segs.length; k++) {
    let i = from;
    while (i < pts.length && dist(pts[i], segs[k][0]) > 1e-6) i++;
    if (i >= pts.length) continue;
    out[i] = sharp(k - 1, k);
    from = i + 1;
  }
  if (sp.closed && segs.length > 1) out[0] = sharp(segs.length - 1, 0);
  return out;
}

/** Where the line through `a0` and `a` meets the one through `b0` and `b`, ahead of both. */
function meet(a0: Pt, a: Pt, b0: Pt, b: Pt): Pt | null {
  const ux = a.x - a0.x, uy = a.y - a0.y, vx = b.x - b0.x, vy = b.y - b0.y, den = ux * vy - uy * vx;
  if (Math.abs(den) < 1e-9) return null;
  const t = ((b0.x - a0.x) * vy - (b0.y - a0.y) * vx) / den, u = ((b0.x - a0.x) * uy - (b0.y - a0.y) * ux) / den;
  return t >= 1 - 1e-6 && u >= 1 - 1e-6 ? { x: a0.x + ux * t, y: a0.y + uy * t } : null;
}

interface Line { pts: readonly Pt[]; corner: readonly boolean[]; ring: boolean }

/** One side of the line: `sign` 1 is the left one, `h` how far it is from each point and `other` how far the opposite
 *  side is. `last` is the width a closed line comes back to its first point with. */
function side({ pts, corner, ring }: Line, h: readonly number[], other: readonly number[], last: number, sign: 1 | -1, s: Look): Anchor[] {
  const n = pts.length, out: Array<Anchor[] | null> = pts.map(() => []), step = (i: number, d: number): number => (ring ? (i + d + n) % n : i + d);
  const off = (i: number, v: Pt): Anchor => at(pts[i], v, h[i] * sign);
  // the points within `need` of corner `i` one way, or null where the straight stretch is shorter than that
  const near = (i: number, d: 1 | -1, need: number): number[] | null => {
    const way = unit(pts[i], pts[step(i, d)]), got: number[] = [];
    for (let j = step(i, d), k = 0; k < n && pts[j]; j = step(j, d), k++) {
      if (Math.abs(turnOf(way, unit(pts[i], pts[j]))) > 1e-3) return null;
      if (dist(pts[i], pts[j]) >= need) return got;
      if (corner[j]) return null;
      got.push(j);
    }
    return null;
  };
  for (let i = 0; i < n; i++) {
    if (!out[i]) continue;
    const p = pts[i], prev = pts[step(i, -1)], next = pts[step(i, 1)], a = prev && unit(prev, p), b = next && unit(p, next), turn = a && b ? turnOf(a, b) : 0, r = h[i];
    const came = ring && i === 0 ? last : r, jump = Math.abs(came - r) > 1e-6;
    if (!a || !b || ((!corner[i] || Math.abs(turn) < 1e-3) && !jump)) { out[i] = [off(i, lift(unit(prev ?? p, next ?? p)))]; continue; }
    const va = lift(a), vb = lift(b), pa = at(p, va, came * sign), pb = off(i, vb);
    if (turn * sign > 0) {
      const need = r * Math.tan(Math.abs(turn) / 2), back = jump ? null : near(i, -1, need), on = back && near(i, 1, need);
      if (back && on) { out[i] = [at(p, unit({ x: 0, y: 0 }, { x: va.x + vb.x, y: va.y + vb.y }), (r * sign) / Math.cos(turn / 2))]; for (const j of [...back, ...on]) out[j] = null; continue; }
      // too short for the two edges to cross: by way of the corner, no farther out than the other side covers
      out[i] = [at(p, va, Math.min(came, other[i]) * sign), anchor(p.x, p.y), at(p, vb, Math.min(r, other[i]) * sign)];
    } else if (s.join === 'round' && !jump) out[i] = arc(p, { x: va.x * r * sign, y: va.y * r * sign }, turn);
    else {
      const tip = s.join === 'miter' && !jump ? meet(off(step(i, -1), va), pa, off(step(i, 1), vb), pb) : null;
      out[i] = tip && dist(tip, p) <= s.miter * r ? [anchor(tip.x, tip.y)] : [pa, pb];
    }
  }
  // on the inside of a bend tighter than the line is wide, the edge runs backwards and would cut a hole: it goes by way
  // of the line there
  return out.flatMap((x, i) => {
    const j = step(i, -1), was = out[j]?.length === 1 && x?.length === 1 && (ring || i > 0) ? out[j][0] : null;
    return was && x && (x[0].x - was.x) * (pts[i].x - pts[j].x) + (x[0].y - was.y) * (pts[i].y - pts[j].y) < 0 ? [anchor(pts[i].x, pts[i].y), ...x] : x ?? [];
  });
}

/** The end of a line whose sides end at `a` and `b` and which leaves in the direction `u`: what goes between the two. */
function cap(a: Anchor, b: Anchor, u: Pt, kind: StrokeItem['cap']): Anchor[] {
  const c = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }, r = dist(a, b) / 2;
  if (kind === 'butt' || r < 1e-3) return [a, b];
  if (kind === 'square') return [a, at(a, u, r), at(b, u, r), b];
  return arc(c, { x: a.x - c.x, y: a.y - c.y }, -Math.PI);
}

/** The outline of a flattened line, `l` and `r` wide to its left and right at each point; on a closed one the last
 *  point is the first again. The Cap and Corner of the stroke hold as they do for a line without width points. */
export function widthOutline(sp: SubPath, pts: readonly Pt[], l: readonly number[], r: readonly number[], s: Look): SubPath[] {
  const n = pts.length, line: Line = { pts: sp.closed ? pts.slice(0, -1) : pts, corner: cornerPoints(sp, pts), ring: sp.closed };
  const left = side(line, l, r, l[n - 1], 1, s), right = reversePath([{ closed: false, pts: side(line, r, l, r[n - 1], -1, s) }])[0].pts;
  if (sp.closed) return [{ closed: true, pts: left }, { closed: true, pts: right }];
  const end = cap(left[left.length - 1], right[0], unit(pts[n - 2], pts[n - 1]), s.cap), start = cap(right[right.length - 1], left[0], unit(pts[1], pts[0]), s.cap), last = start[start.length - 1];
  return [{ closed: true, pts: [{ ...left[0], ix: last.ix, iy: last.iy }, ...left.slice(1, -1), ...end, ...right.slice(1, -1), ...start.slice(0, -1)] }];
}
