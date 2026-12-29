// The paths the lines around an area run along, so that a fill ends on them and not beside the ink: the line then covers
// the edge of its fill at any size and however the two are stretched.
import type { VNode } from '../core';
import { nodePath } from '../../engine/bounds';
import { flattenSub } from '../../engine/geometry';
import { brushIn } from '../vbrush/node';
import { samples, simplify, smoothLine, type Ring } from '../vbrush/outline';

export interface Centre { pts: Ring; cum: number[]; closed: boolean; box: [number, number, number, number] }

function centre(pts: Ring, closed: boolean): Centre {
  const all: Ring = closed && pts.length > 2 ? [...pts, pts[0]] : pts, cum = [0], box: Centre['box'] = [Infinity, Infinity, -Infinity, -Infinity];
  all.forEach(([x, y], i) => {
    if (i) cum.push(cum[i - 1] + Math.hypot(x - all[i - 1][0], y - all[i - 1][1]));
    box[0] = Math.min(box[0], x); box[1] = Math.min(box[1], y); box[2] = Math.max(box[2], x); box[3] = Math.max(box[3], y);
  });
  return { pts: all, cum, closed: all !== pts, box };
}

/** The path or paths an object's line is drawn along. */
export function centresOf(n: VNode): Centre[] {
  const s = brushIn(n);
  if (s) return s.pts.length < 6 ? [] : [centre(smoothLine(samples(s), Math.max(0.75, s.size * 0.2), !!s.closed).map(([x, y]): [number, number] => [x, y]), !!s.closed)];
  return (nodePath(n) ?? []).map((sub) => centre(flattenSub(sub, 0.2).map((p): [number, number] => [p.x, p.y]), sub.closed)).filter((c) => c.pts.length > 1);
}

interface Hit { line: Centre; at: number; p: [number, number] }

function nearest([x, y]: [number, number], lines: readonly Centre[], reach: number): Hit | null {
  let best: Hit | null = null, d = reach;
  for (const line of lines) {
    const [x0, y0, x1, y1] = line.box;
    if (x < x0 - d || y < y0 - d || x > x1 + d || y > y1 + d) continue;
    for (let i = 1; i < line.pts.length; i++) {
      const [ax, ay] = line.pts[i - 1], bx = line.pts[i][0] - ax, by = line.pts[i][1] - ay, l2 = bx * bx + by * by;
      const t = l2 ? Math.max(0, Math.min(1, ((x - ax) * bx + (y - ay) * by) / l2)) : 0, px = ax + bx * t, py = ay + by * t, off = Math.hypot(x - px, y - py);
      if (off < d) { d = off; best = { line, at: line.cum[i - 1] + t * (line.cum[i] - line.cum[i - 1]), p: [px, py] }; }
    }
  }
  return best;
}

/** The points of the line that lie between `a` and `b`, the short way round. */
function between(a: Hit, b: Hit, most: number): Ring {
  const { pts, cum, closed } = a.line, total = cum[cum.length - 1], ahead = b.at - a.at;
  const fwd = ahead >= 0 ? ahead : closed ? ahead + total : Infinity, bwd = ahead <= 0 ? -ahead : closed ? total - ahead : Infinity;
  if (Math.min(fwd, bwd) > most) return [];
  const [from, to, back] = fwd <= bwd ? [a.at, a.at + fwd, false] : [a.at - bwd, a.at, true], out: Ring = [];
  for (const lap of closed ? [-total, 0, total] : [0]) for (let i = closed ? 1 : 0; i < pts.length; i++) { const s = cum[i] + lap; if (s > from + 1e-6 && s < to - 1e-6) out.push(pts[i]); }
  return back ? out.reverse() : out;
}

/** An area's traced edge moved onto the lines it runs within `reach` of, with every bend they have on the way. Null for
 *  an edge that runs along none of them. */
export function followLines(ring: Ring, lines: readonly Centre[], reach: number): Ring | null {
  const hits = ring.map((p) => nearest(p, lines, reach));
  if (!hits.some(Boolean)) return null;
  const out: Ring = [];
  hits.forEach((h, i) => {
    const k = hits[(i + 1) % hits.length];
    out.push(h ? h.p : ring[i]);
    if (h && k && h.line === k.line) out.push(...between(h, k, 1.6 * Math.hypot(h.p[0] - k.p[0], h.p[1] - k.p[1]) + reach));
  });
  return simplify(out, reach / 25, true);
}
