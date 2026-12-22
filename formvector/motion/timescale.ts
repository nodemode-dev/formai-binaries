// The scale of a timeline: pixels per frame, how far it zooms, what is in view and where the numbers go. The same maths
// serves a grid of frame cells and a sequencer of blocks. Pure, no DOM.

/** Pixels per frame at which all `frames` fit in `width`, never wider than `max`. */
export const fitScale = (frames: number, width: number, max: number): number => Math.min(max, width / Math.max(1, frames));

/** The narrowest a frame may get: `least`, or less when the whole length needs it to be in view. */
export const scaleFloor = (frames: number, width: number, least: number): number => (width > 0 ? Math.min(least, width / Math.max(1, frames)) : least);

/** The scroll offset (px) that keeps the frame `px` pixels into the view where it is while the scale changes. */
export const zoomScroll = (scroll: number, px: number, was: number, now: number): number => Math.max(0, ((scroll + px) / was) * now - px);

/** First and last frame wholly in view, or null when that is not a stretch to play. */
export function framesInView(scroll: number, width: number, scale: number): { from: number; to: number } | null {
  if (width <= 0 || scale <= 0) return null;
  const from = Math.ceil(scroll / scale - 1e-6), to = Math.floor((scroll + width) / scale + 1e-6) - 1;
  return to > from ? { from, to } : null;
}

/** Frames between two numbers: the first of `base`, its doubles and whole seconds whose numbers are `room` px apart. */
export function markStep(base: number, fps: number, scale: number, room: number): number {
  const sec = Math.max(1, Math.round(fps));
  for (const s of [base, base * 2, base * 4, sec, sec * 2, sec * 5, sec * 10, sec * 30, sec * 60, sec * 120, sec * 300, sec * 600]) if (s >= base && s * scale >= room) return s;
  return sec * 1800;
}
