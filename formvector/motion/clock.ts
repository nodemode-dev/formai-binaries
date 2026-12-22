// Playback: which frames play, and where the Playhead is after some time. Driven by a clock, so a slow picture drops
// frames and stays in time with the sound. Pure, no DOM; the app owns the timer.

export type PlaybackMode = 'loop' | 'pingpong' | 'oneshot';
export interface Span { lo: number; last: number }

const held = (f: number, last: number): number => Math.max(0, Math.min(last, Math.floor(f)));

/** First and last frame playback runs between: the loop range when there is one, else the frames in view when the
 *  timeline lends them, else all `duration` frames. */
export function playSpan(duration: number, loop: { from: number; to: number } | null, view: { from: number; to: number } | null): Span {
  const last = Math.max(0, duration - 1);
  const r = loop && loop.to >= loop.from ? loop : view;
  if (!r) return { lo: 0, last };
  const lo = held(r.from, last);
  return { lo, last: Math.max(lo, held(r.to, last)) };
}

/** Where playback is: the frame it counts from and which way it runs. */
export interface PlayState { from: number; direction: 1 | -1 }
export interface PlayStep { frame: number; /** Count again from now, from here: playback turned or went back to the start. */ restart: PlayState | null; /** A one-shot reached its end. */ done: boolean }

/** The frame `elapsed` frames after playback started at `s.from`. */
export function playStep(s: PlayState, elapsed: number, span: Span, mode: PlaybackMode): PlayStep {
  const f = s.from + s.direction * Math.floor(elapsed), { lo, last } = span;
  if (f <= last && f >= lo) return { frame: f, restart: null, done: false };
  if (mode === 'oneshot') return { frame: last, restart: null, done: true };
  const over = f > last;
  const next: PlayState = mode === 'pingpong' ? { from: over ? last : lo, direction: over ? -1 : 1 } : { from: lo, direction: s.direction };
  return { frame: next.from, restart: next, done: false };
}
