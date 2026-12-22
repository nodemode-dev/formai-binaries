// The effects of the Form apps in one registry: each effect describes its values, options, the maths on pixels and the
// GPU passes once, and an app reads it for its keyframe lanes, its cards, its renderer and its compositor. The same
// effect runs on a vector picture and on a painted one, because it works on the finished pixels.
//
//   1. fx/<name>.ts builds an `Effect` and calls `registerEffect(effect)` when it loads.
//   2. One line `import './<name>';` in fx/index.ts.
//   Effect: { id, label, icon, params[], options?, custom?, active(p,o), pad(p,o,ctx), cpu(src,dst,w,h,p,o,ctx,box), gpu[] }
//   - params can be keyed (px values are in document px and are multiplied by ctx.scale by the effect itself); a color is
//     three channels made by colorParams(); options are not keyed (choices or booleans, or a string for `custom`).
//   - cpu: src and dst are straight-alpha RGBA8 w*h, dst is zeroed and only `box` needs writing; pure, no DOM.
//   - gpu: ordered steps on premultiplied surfaces. A `shader` step is the body of `vec4 fx(ivec2 p)` (helpers and
//     uniforms declared above it; `uSrc` is the effect input, `uS0..uS3` earlier step results, `uTable` a float
//     table, `uScale`, `uO` (stage origin px), `uM` (stage size in document px) always exist; `uSize` and `uBox` are
//     taken by the vertex shader). A `blur` step is a Gaussian of the given sigma (px) of an earlier result. The last
//     step is the output of the effect.
//   An app adds effects of its own the same way, and hears of every one, now or later, through `onEffect`.
//   Labels are English keys: the app translates them. Pure, no DOM.

/** A value as a lane and a card show it. */
export interface FxChannel {
  id: string;
  label: string;
  short: string;
  min: number;
  max: number;
  step: number;
  unit: '%' | 'px' | 'deg' | 'x' | '';
  /** Multiply the stored value by this for display (100 for percent). */
  display: number;
  def: number;
  group?: string;
  adv?: boolean;
  swatch?: string;
  demand?: boolean;
}

/** One effect on a block at a frame: its id, its values then and its options. */
export interface FxInst { id: string; p: Record<string, number>; o: Record<string, string | number | boolean> }

export type FxParams = Record<string, number>;
export type FxOpts = Record<string, string | number | boolean>;

/** Surface geometry an effect works in: px on the surface = movie px * scale + origin. */
export interface FxCtx {
  scale: number;
  ox: number;
  oy: number;
  /** The movie's size in movie px (the Stage the effect is framed to). */
  mw: number;
  mh: number;
}

export interface FxBox { x0: number; y0: number; x1: number; y1: number }

export type Uniforms = Record<string, number | number[]>;

export type GpuStep =
  | { kind: 'shader'; glsl: string; reads?: number[]; uniforms?: (p: FxParams, o: FxOpts, c: FxCtx) => Uniforms; table?: (p: FxParams, o: FxOpts) => Float32Array }
  | { kind: 'blur'; from: number; sigma: (p: FxParams, o: FxOpts, c: FxCtx) => number };

export interface FxParam {
  id: string;
  label: string;
  short?: string;
  min: number;
  max: number;
  step: number;
  unit: FxChannel['unit'];
  /** Multiply the stored value by this to display it (100 for percent). */
  display?: number;
  def: number;
  /** Heading of the section the row sits under in the card. */
  group?: string;
  /** Rows of less use sit in the card's Advanced part. */
  adv?: boolean;
  /** First channel of a colour: the card draws a swatch for the channels `${swatch}R`, `G`, `B`. */
  swatch?: string;
  /** Keyed on demand by a card extra (the curve editor): no card row, not keyed with the other channels, listed in a lane only once it has keys. */
  demand?: boolean;
}

/** `hidden`: stored on the lane but drawn by the card's `custom` control, not as a row. */
export interface FxOption { id: string; label: string; choices?: string[]; def: string | number | boolean; hidden?: boolean }

export interface Effect {
  id: string;
  label: string;
  icon: string;
  params: FxParam[];
  options?: FxOption[];
  /** A card extra drawn by ui/fx-card.ts (a curve editor). */
  custom?: 'curves';
  /** False when the values change nothing (the effect is then skipped on both paths). */
  active(p: FxParams, o: FxOpts): boolean;
  /** Surface px the result may reach past the source's own bounds (a shadow, a glow, a blur). */
  pad(p: FxParams, o: FxOpts, c: FxCtx): number;
  cpu(src: Uint8ClampedArray, dst: Uint8ClampedArray, w: number, h: number, p: FxParams, o: FxOpts, c: FxCtx, box: FxBox): void;
  /** The passes, or a function of the values when the pass list depends on them (a mode that skips a blur). */
  gpu: GpuStep[] | ((p: FxParams, o: FxOpts) => GpuStep[]);
}

export function gpuSteps(e: Effect, p: FxParams, o: FxOpts): GpuStep[] {
  return typeof e.gpu === 'function' ? e.gpu(p, o) : e.gpu;
}

const EFFECTS = new Map<string, Effect>();

export function effectOf(id: string): Effect | undefined { return EFFECTS.get(id); }
export function allEffects(): Effect[] { return [...EFFECTS.values()]; }

/** Three channels (`${id}R`, `G`, `B`, 0..1 shown as 0 to 255) for a colour; the first carries the swatch. */
export function colorParams(id: string, label: string, def: [number, number, number], extra: Partial<FxParam> = {}): FxParam[] {
  return (['R', 'G', 'B'] as const).map((k, i) => ({
    id: id + k, label: `${label} ${k === 'R' ? 'red' : k === 'G' ? 'green' : 'blue'}`, short: `${label.slice(0, 3)} ${k}`,
    min: 0, max: 1, step: 0.01, unit: '' as const, display: 255, def: def[i], ...extra, ...(i === 0 ? { swatch: id } : {}),
  }));
}

export function rgbOf(p: FxParams, id: string): [number, number, number] {
  return [p[id + 'R'] ?? 0, p[id + 'G'] ?? 0, p[id + 'B'] ?? 0];
}

/** The values of an effect as lane channels, every default filled in. */
export function channelsOf(e: Effect): FxChannel[] {
  return e.params.map((q) => ({
    id: q.id, label: q.label, short: q.short ?? q.label, min: q.min, max: q.max, step: q.step, unit: q.unit, display: q.display ?? (q.unit === '%' ? 100 : 1), def: q.def,
    ...(q.group ? { group: q.group } : {}), ...(q.adv ? { adv: true } : {}), ...(q.swatch ? { swatch: q.swatch } : {}), ...(q.demand ? { demand: true } : {}),
  }));
}

const listeners: ((e: Effect) => void)[] = [];

/** Calls `fn` for every effect there is and every one added later. */
export function onEffect(fn: (e: Effect) => void): void {
  listeners.push(fn);
  for (const e of EFFECTS.values()) fn(e);
}

/** Adds an effect (once per id). */
export function registerEffect(e: Effect): void {
  if (EFFECTS.has(e.id)) return;
  EFFECTS.set(e.id, e);
  for (const fn of listeners) fn(e);
}

/** The effects a content shows, in order, minus the ones whose values change nothing. */
export function activeFx(list: FxInst[] | null | undefined): { e: Effect; inst: FxInst }[] {
  const out: { e: Effect; inst: FxInst }[] = [];
  if (!list) return out;
  for (const inst of list) {
    const e = EFFECTS.get(inst.id);
    if (e && e.active(inst.p, inst.o)) out.push({ e, inst });
  }
  return out;
}

let spareBuf: Uint8ClampedArray | null = null;

/**
 * CPU path: runs the active effects on straight RGBA8 `data` (w*h). Returns the array holding the result, which is
 * `data` or the internal spare buffer (valid until the next call): the caller copies it back if it is not `data`.
 */
export function applyFxCpu(list: { e: Effect; inst: FxInst }[], data: Uint8ClampedArray, w: number, h: number, c: FxCtx): Uint8ClampedArray {
  if (!list.length) return data;
  if (!spareBuf || spareBuf.length !== data.length) spareBuf = new Uint8ClampedArray(data.length);
  let cur = data;
  let other = spareBuf;
  for (const { e, inst } of list) {
    const box = alphaBox(cur, w, h);
    if (!box) continue;
    const pad = Math.ceil(e.pad(inst.p, inst.o, c));
    box.x0 = Math.max(0, box.x0 - pad); box.y0 = Math.max(0, box.y0 - pad);
    box.x1 = Math.min(w, box.x1 + pad); box.y1 = Math.min(h, box.y1 + pad);
    other.fill(0);
    e.cpu(cur, other, w, h, inst.p, inst.o, c, box);
    const t = cur; cur = other; other = t;
  }
  return cur;
}

/** Bounds of the pixels with alpha, or null for an empty picture. */
export function alphaBox(d: Uint8ClampedArray, w: number, h: number): FxBox | null {
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let y = 0; y < h; y++) {
    let i = y * w * 4 + 3;
    let first = -1, last = -1;
    for (let x = 0; x < w; x++, i += 4) if (d[i] !== 0) { if (first < 0) first = x; last = x; }
    if (first >= 0) { if (first < x0) x0 = first; if (last > x1) x1 = last; if (y < y0) y0 = y; y1 = y; }
  }
  return x1 < 0 ? null : { x0, y0, x1: x1 + 1, y1: y1 + 1 };
}
