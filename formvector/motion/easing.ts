// Easing between two keys, as every Form timeline plays it: Bezier spans with the leaving and arriving side eased or
// not, free Bezier handles, hold, and the settling curves (bounce, elastic, overshoot). Pure maths, no DOM.

/** Easing of the span that leaves a key; `hold` keeps the value until the next key. */
export type Ease = 'linear' | 'in' | 'out' | 'inout' | 'hold' | 'custom' | 'bounce' | 'elastic' | 'overshoot';

/** A Bezier handle of a span as a point in the unit square of the span: x is the time fraction (0..1), y the value
 *  fraction (may leave 0..1 to overshoot). */
export type EaseHandle = [number, number];

/** The stored ids keep their playback (`out` leaves slowly and speeds up, `in` arrives slowly); the labels follow what
 *  the curve does. Labels are English keys: the app translates them. */
export const EASES: { id: Ease; label: string }[] = [
  { id: 'linear', label: 'Linear' },
  { id: 'out', label: 'Ease in' },
  { id: 'in', label: 'Ease out' },
  { id: 'inout', label: 'Ease in & out' },
  { id: 'hold', label: 'Hold' },
  { id: 'bounce', label: 'Bounce' },
  { id: 'elastic', label: 'Elastic' },
  { id: 'overshoot', label: 'Overshoot' },
];

const EASY = 1 / 3;
/** Normalised ease between two values. oe/ie: whether the leaving/arriving side is eased (speed 0, 33% influence). */
function bezierSpan(u: number, y0: number, y1: number, oe: boolean, ie: boolean): number {
  // Handles in x are at 1/3 on both sides, so x(s) = 3(1-s)^2 s x1 + 3(1-s) s^2 x2 + s^3 with x1 = x2 swapped to 1/3, 2/3.
  // A non-eased side has speed = average slope with influence 1/3, which puts its handle on the straight line.
  const d = y1 - y0;
  return bezierSeg(u, y0, y1, EASY, 1 - EASY, oe ? y0 : y0 + d * EASY, ie ? y1 : y1 - d * EASY);
}

/** The same Bezier with free handles: x1, x2 are the handles' time fractions, yy1, yy2 their values. */
export function bezierSeg(u: number, y0: number, y1: number, x1: number, x2: number, yy1: number, yy2: number): number {
  let s = u;
  for (let n = 0; n < 8; n++) {
    const v = 1 - s;
    const e = 3 * v * v * s * x1 + 3 * v * s * s * x2 + s * s * s - u;
    if (e < 1e-9 && e > -1e-9) break;
    const dx = 3 * v * v * x1 + 6 * v * s * (x2 - x1) + 3 * s * s * (1 - x2);
    if (dx < 1e-9 && dx > -1e-9) break;
    s -= e / dx;
    if (s < 0) s = 0;
    else if (s > 1) s = 1;
  }
  {
    const v = 1 - s;
    const e = 3 * v * v * s * x1 + 3 * v * s * s * x2 + s * s * s - u;
    if (e > 1e-6 || e < -1e-6) {
      let lo = 0;
      let hi = 1;
      for (let n = 0; n < 60; n++) {
        s = (lo + hi) / 2;
        const w = 1 - s;
        if (3 * w * w * s * x1 + 3 * w * s * s * x2 + s * s * s < u) lo = s;
        else hi = s;
      }
    }
  }
  const v = 1 - s;
  return v * v * v * y0 + 3 * v * v * s * yy1 + 3 * v * s * s * yy2 + s * s * s * y1;
}

/** Settling curves (0 to 1 at u = 0 and 1): a ball that lands and bounces, a spring, a push past the target and back. */
function bounceOut(u: number): number {
  const n = 7.5625, d = 2.75;
  if (u < 1 / d) return n * u * u;
  if (u < 2 / d) { const v = u - 1.5 / d; return n * v * v + 0.75; }
  if (u < 2.5 / d) { const v = u - 2.25 / d; return n * v * v + 0.9375; }
  const v = u - 2.625 / d;
  return n * v * v + 0.984375;
}

function elasticOut(u: number): number {
  if (u <= 0) return 0;
  if (u >= 1) return 1;
  return Math.pow(2, -10 * u) * Math.sin(((u * 10 - 0.75) * 2 * Math.PI) / 3) + 1;
}

function overshootOut(u: number): number {
  const c1 = 1.70158, c3 = c1 + 1, v = u - 1;
  return 1 + c3 * v * v * v + c1 * v * v;
}

/** Value across a span for a given ease at normalised position u in 0..1 (y0 to y1). */
export function spanValue(ease: Ease, u: number, y0: number, y1: number): number {
  switch (ease) {
    case 'hold':
      return u >= 1 ? y1 : y0;
    case 'in':
      return bezierSpan(u, y0, y1, false, true);
    case 'out':
      return bezierSpan(u, y0, y1, true, false);
    case 'inout':
      return bezierSpan(u, y0, y1, true, true);
    case 'bounce':
      return y0 + (y1 - y0) * bounceOut(u);
    case 'elastic':
      return y0 + (y1 - y0) * elasticOut(u);
    case 'overshoot':
      return y0 + (y1 - y0) * overshootOut(u);
    default:
      return y0 + (y1 - y0) * u;
  }
}

/** The curve of an ease on 0 to 1. */
export function easeCurve(ease: Ease): (t: number) => number {
  return (t) => spanValue(ease, t < 0 ? 0 : t > 1 ? 1 : t, 0, 1);
}
