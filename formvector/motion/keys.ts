// Keyed values over time: a channel is a list of keys in frame order, and its value at any frame, also between frames,
// comes from the span it falls in. Pure, no DOM, and nothing is allocated while playing.
import { bezierSeg, spanValue, type Ease, type EaseHandle } from './easing';

/** What a channel needs of a key; an app's own key may carry more. */
export interface MotionKey {
  frame: number;
  value: number;
  ease: Ease;
  /** Only with ease `custom`: the Bezier handles of the span that leaves this key. */
  out?: EaseHandle;
  in?: EaseHandle;
}

const LIN_OUT: EaseHandle = [1 / 3, 1 / 3];
const LIN_IN: EaseHandle = [2 / 3, 2 / 3];
const unit = (v: number): number => (v < 0 ? 0 : v > 1 ? 1 : v);

/** The index of the last key at or before `frame` (0 before the first). */
export function spanAt(keys: readonly MotionKey[], frame: number): number {
  let lo = 0, hi = keys.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (keys[mid].frame <= frame) lo = mid;
    else hi = mid;
  }
  return lo;
}

/** The value of a channel at `frame`; null without keys. */
export function evalChannel(keys: readonly MotionKey[], frame: number): number | null {
  const n = keys.length;
  if (n === 0) return null;
  const first = keys[0];
  if (frame <= first.frame) return first.value;
  const last = keys[n - 1];
  if (frame >= last.frame) return last.value;
  const lo = spanAt(keys, frame), a = keys[lo], b = keys[lo + 1];
  const dt = b.frame - a.frame;
  if (dt <= 0) return b.value;
  const e = a.ease;
  if (e === 'hold') return a.value;
  const u = (frame - a.frame) / dt;
  if (e === 'linear') return a.value + (b.value - a.value) * u;
  if (e === 'custom') {
    const o = a.out ?? LIN_OUT, i = a.in ?? LIN_IN, d = b.value - a.value;
    return bezierSeg(u, a.value, b.value, unit(o[0]), unit(i[0]), a.value + d * o[1], a.value + d * i[1]);
  }
  return spanValue(e, u, a.value, b.value);
}
