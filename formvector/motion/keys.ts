// Keyed values over time: a channel is a list of keys in frame order, and its value at any frame, also between frames,
// comes from the span it falls in, or from an earlier stretch that plays again (KeyLoop). Pure, no DOM, and nothing is
// allocated while playing but a small record for a loop.
import { bezierSeg, spanValue, type Ease, type EaseHandle } from './easing';

/** What a channel needs of a key; an app's own key may carry more. */
export interface MotionKey {
  frame: number;
  value: number;
  ease: Ease;
  /** Only with ease `custom`: the Bezier handles of the span that leaves this key. */
  out?: EaseHandle;
  in?: EaseHandle;
  /** From this key to the next one, or for ever after the last, the stretch before the key plays again. */
  loop?: KeyLoop;
}

/** How a stretch of keys repeats. `back` is where it begins, in frames before the key that loops, so it moves along with
 *  the key; `from` is a fixed frame instead. `add` starts every pass where the last one ended, so a step becomes a walk. */
export interface KeyLoop { mode: 'repeat' | 'add' | 'pingpong'; back?: number; from?: number }

/** A key as a loop sees it: the keys of a shape, or of anything else, loop as numbers do. */
export type LoopKey = Pick<MotionKey, 'frame' | 'loop'>;

const LIN_OUT: EaseHandle = [1 / 3, 1 / 3];
const LIN_IN: EaseHandle = [2 / 3, 2 / 3];
const unit = (v: number): number => (v < 0 ? 0 : v > 1 ? 1 : v);

/** The index of the last key at or before `frame` (0 before the first). */
export function spanAt(keys: readonly LoopKey[], frame: number): number {
  let lo = 0, hi = keys.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (keys[mid].frame <= frame) lo = mid;
    else hi = mid;
  }
  return lo;
}

/** The frame the loop of key `k` begins at: the first key's when the loop names none. */
export function loopStart(keys: readonly LoopKey[], k: LoopKey): number {
  const l = k.loop;
  return l ? Math.min(k.frame, l.from ?? (l.back === undefined ? keys[0]?.frame ?? k.frame : k.frame - l.back)) : k.frame;
}

/** Where a looping channel is at `frame`: the frame of the stretch that plays, how many passes were added up before it,
 *  and the two ends of the stretch. Null where nothing loops. The key's own frame still shows the key. */
export function loopAt(keys: readonly LoopKey[], frame: number): { frame: number; passes: number; start: number; end: number } | null {
  if (keys.length < 2 || frame <= keys[0].frame) return null;
  const k = frame >= keys[keys.length - 1].frame ? keys[keys.length - 1] : keys[spanAt(keys, frame)];
  if (!k.loop || frame <= k.frame) return null;
  const start = loopStart(keys, k), span = k.frame - start;
  if (!(span > 0)) return null;
  const pass = Math.ceil((frame - k.frame) / span) - 1, into = frame - k.frame - pass * span;
  return { frame: k.loop.mode === 'pingpong' && pass % 2 === 0 ? k.frame - into : start + into, passes: k.loop.mode === 'add' ? pass + 1 : 0, start, end: k.frame };
}

/** The value past `k`, whose stretch plays again. */
function looped(keys: readonly MotionKey[], frame: number, k: MotionKey): number {
  const at = loopAt(keys, frame);
  if (!at) return k.value;
  const v = evalChannel(keys, at.frame) ?? k.value;
  return at.passes ? v + at.passes * (k.value - (evalChannel(keys, at.start) ?? k.value)) : v;
}

/** The value of a channel at `frame`; null without keys. */
export function evalChannel(keys: readonly MotionKey[], frame: number): number | null {
  const n = keys.length;
  if (n === 0) return null;
  const first = keys[0];
  if (frame <= first.frame) return first.value;
  const last = keys[n - 1];
  if (frame >= last.frame) return last.loop && frame > last.frame ? looped(keys, frame, last) : last.value;
  const lo = spanAt(keys, frame), a = keys[lo], b = keys[lo + 1];
  if (a.loop && frame > a.frame) return looped(keys, frame, a);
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
