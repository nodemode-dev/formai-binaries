import { patchEval } from './mesh';
import type { Mat, MeshNode } from './types';

const CELL = 6;
const MAX_CELLS = 128;

/** Draws a gradient mesh into `w` by `h` straight-alpha pixels under `xf`, every pixel written once, and spreads its rim outward by two pixels for the caller to cut back to the outline. */
export function rasterMesh(m: MeshNode, xf: Mat, w: number, h: number): Uint8ClampedArray<ArrayBuffer> {
  const px = new Uint8ClampedArray(w * h * 4), on = new Uint8Array(w * h);
  const X = (x: number, y: number): number => xf[0] * x + xf[2] * y + xf[4], Y = (x: number, y: number): number => xf[1] * x + xf[3] * y + xf[5];
  const W = m.cols + 1;

  const triangle = (V: Float64Array, a: number, b: number, c: number): void => {
    const ax = V[a], ay = V[a + 1], bx = V[b], by = V[b + 1], cx = V[c], cy = V[c + 1], det = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
    if (Math.abs(det) < 1e-9) return;
    const x0 = Math.max(0, Math.ceil(Math.min(ax, bx, cx) - 0.5)), x1 = Math.min(w - 1, Math.floor(Math.max(ax, bx, cx) - 0.5)), y0 = Math.max(0, Math.ceil(Math.min(ay, by, cy) - 0.5)), y1 = Math.min(h - 1, Math.floor(Math.max(ay, by, cy) - 0.5));
    for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) {
      const dx = x + 0.5 - ax, dy = y + 0.5 - ay, s = (dx * (cy - ay) - (cx - ax) * dy) / det, t = ((bx - ax) * dy - dx * (by - ay)) / det;
      if (s < -1e-6 || t < -1e-6 || s + t > 1 + 1e-6) continue;
      const k = y * w + x, o = k * 4, q = 1 - s - t;
      px[o] = q * V[a + 2] + s * V[b + 2] + t * V[c + 2];
      px[o + 1] = q * V[a + 3] + s * V[b + 3] + t * V[c + 3];
      px[o + 2] = q * V[a + 4] + s * V[b + 4] + t * V[c + 4];
      px[o + 3] = q * V[a + 5] + s * V[b + 5] + t * V[c + 5];
      on[k] = 1;
    }
  };

  for (let r = 0; r < m.rows; r++) for (let c = 0; c < m.cols; c++) {
    const p = [m.points[r * W + c], m.points[r * W + c + 1], m.points[(r + 1) * W + c + 1], m.points[(r + 1) * W + c]];
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity, reach = 0;
    for (const q of p) {
      const x = X(q.x, q.y), y = Y(q.x, q.y);
      x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y);
      for (const v of q.h) reach = Math.max(reach, Math.hypot(xf[0] * v.x + xf[2] * v.y, xf[1] * v.x + xf[3] * v.y));
    }
    reach *= 2;
    if (x0 - reach > w || y0 - reach > h || x1 + reach < 0 || y1 + reach < 0) continue;
    const span = (i: number, j: number, hi: number, hj: number): number => {
      const a = p[i], b = p[j], ah = a.h[hi], bh = b.h[hj], len = (x: number, y: number): number => Math.hypot(xf[0] * x + xf[2] * y, xf[1] * x + xf[3] * y);
      return len(ah.x, ah.y) + len(b.x + bh.x - a.x - ah.x, b.y + bh.y - a.y - ah.y) + len(bh.x, bh.y);
    };
    const cells = (len: number): number => Math.max(1, Math.min(MAX_CELLS, Math.ceil(len / CELL)));
    const nu = cells(Math.max(span(0, 1, 0, 1), span(3, 2, 0, 1))), nv = cells(Math.max(span(0, 3, 2, 3), span(1, 2, 2, 3)));
    const f = patchEval(m, r, c), V = new Float64Array((nu + 1) * (nv + 1) * 6), line = (nu + 1) * 6;
    for (let j = 0, o = 0; j <= nv; j++) for (let i = 0; i <= nu; i++, o += 6) {
      const e = f(i / nu, j / nv), k = e.color as { r: number; g: number; b: number };
      V[o] = X(e.p.x, e.p.y); V[o + 1] = Y(e.p.x, e.p.y); V[o + 2] = k.r; V[o + 3] = k.g; V[o + 4] = k.b; V[o + 5] = e.opacity * 255;
    }
    for (let j = 0; j < nv; j++) for (let i = 0; i < nu; i++) { const a = j * line + i * 6; triangle(V, a, a + 6, a + line + 6); triangle(V, a, a + line + 6, a + line); }
  }

  for (let pass = 0; pass < 2; pass++) {
    const add: number[] = [];
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const k = y * w + x;
      if (on[k]) continue;
      const from = x > 0 && on[k - 1] ? k - 1 : x < w - 1 && on[k + 1] ? k + 1 : y > 0 && on[k - w] ? k - w : y < h - 1 && on[k + w] ? k + w : -1;
      if (from >= 0) add.push(k, from);
    }
    for (let i = 0; i < add.length; i += 2) { const o = add[i] * 4, s = add[i + 1] * 4; px[o] = px[s]; px[o + 1] = px[s + 1]; px[o + 2] = px[s + 2]; px[o + 3] = px[s + 3]; }
    for (let i = 0; i < add.length; i += 2) on[add[i]] = 1;
  }
  return px;
}
