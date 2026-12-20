// Custom style kinds, ported from FormMorpheus 0.91.0 engine/vector-style-kinds.ts, vector-style-brushes.ts,
// vector-style-stamps.ts and vector-style-fills.ts. A brush kind gives a Vector Brush stroke its outline, a stamp kind
// stamps a shape along it, a tile kind makes a repeating pattern for any fill.
import { parseSvgD, transformPath } from '../../engine/geometry';
import type { PathData } from '../core';
import { outlineAlong, radiusAt, samples, smoothLine, strokeRings, type Ring, type S, type StrokeGeom } from '../vbrush/outline';

export type StyleGroup = 'brush' | 'stamp' | 'tile';

export interface StyleParam { id: string; label: string; type: 'num' | 'color'; def: number | string; min?: number; max?: number; step?: number }

export interface StampPart { d: string; color?: string }
export interface BrushStyle { id: string; name: string; kind: string; p?: Record<string, number | string>; art?: string; parts?: StampPart[]; pattern?: string }

export type TilePrim = { kind: 'rect'; x: number; y: number; w: number; h: number; a?: number } | { kind: 'circle'; x: number; y: number; r: number; a?: number };
export interface Tile { w: number; h: number; angle: number; prims: TilePrim[] }

export interface StyleKind {
  id: string;
  group: StyleGroup;
  label: string;
  params: StyleParam[];
  outline?(st: StrokeGeom, s: BrushStyle): Ring[];
  stamps?(st: StrokeGeom, s: BrushStyle): PathData;
  parts?(st: StrokeGeom, s: BrushStyle): StampLook[] | null;
  /** The shapes stamped over an area (a fill linked to the style), before the area's clip. */
  area?(d: PathData, s: BrushStyle): StampLook[];
  tile?(s: BrushStyle): Tile;
}

/** Stamps drawn as one shape: their own color or the item's, its hue (degrees) and brightness (points) moved by
 *  `shift`, and their opacity times `alpha`. */
export interface StampLook { d: PathData; color?: string; shift?: [number, number]; alpha?: number }

const KINDS = new Map<string, StyleKind>();
const ORDER: string[] = [];

export function registerStyleKind(k: StyleKind): void {
  if (KINDS.has(k.id)) return;
  KINDS.set(k.id, k);
  ORDER.push(k.id);
}

export const styleKind = (id: string | undefined): StyleKind | undefined => (id ? KINDS.get(id) : undefined);
export const styleKinds = (group?: StyleGroup): StyleKind[] => ORDER.map((id) => KINDS.get(id) as StyleKind).filter((k) => !group || k.group === group);

export function pnum(s: BrushStyle, id: string, def: number): number {
  const v = s.p?.[id];
  if (typeof v === 'number' && Number.isFinite(v)) return v;
  const d = styleKind(s.kind)?.params.find((q) => q.id === id)?.def;
  return typeof d === 'number' ? d : def;
}

export function pcolor(s: BrushStyle, id: string, def: string): string {
  const v = s.p?.[id];
  if (typeof v === 'string' && /^#[0-9a-f]{3,8}$/i.test(v)) return v;
  const d = styleKind(s.kind)?.params.find((q) => q.id === id)?.def;
  return typeof d === 'string' ? d : def;
}

export function hash01(i: number, seed: number): number {
  let h = (Math.imul(i | 0, 0x27d4eb2d) ^ Math.imul(seed | 0, 0x165667b1)) >>> 0;
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b) >>> 0;
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35) >>> 0;
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

let boilClock = 0, boilOn = false;

/** The frame a host with a timeline is drawing, for styles with Line boil. */
export function setBoilFrame(frame: number): void { boilClock = Number.isFinite(frame) ? Math.max(0, Math.floor(frame)) : 0; }

/** Whether the host animates: Line boil's settings show only then. */
export function enableLineBoil(on = true): void { boilOn = on; }
export const lineBoilEnabled = (): boolean => boilOn;

/** The step of the boil a style is at (0: it does not boil), part of the key its drawn shapes are kept under. */
export function boilKey(s: BrushStyle | undefined): number {
  if (!s || !boilOn || !(pnum(s, 'boil', 0) > 0)) return 0;
  return Math.floor(boilClock / Math.max(1, Math.round(pnum(s, 'boilrate', 2)))) + 1;
}

export function centreOf(st: StrokeGeom): { pts: S[]; closed: boolean } | null {
  const raw = samples(st);
  if (raw.length < 2) return null;
  const closed = !!st.closed && raw.length > 2;
  return { pts: smoothLine(raw, Math.max(0.75, st.size * 0.2), closed), closed };
}

export function resample(pts: S[], step: number, closed: boolean): S[] {
  const line = closed ? [...pts, pts[0]] : pts;
  const out: S[] = [line[0]];
  let carry = 0;
  for (let i = 1; i < line.length; i++) {
    const a = line[i - 1], b = line[i];
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
    let at = step - carry;
    while (at <= len) {
      const t = at / (len || 1);
      out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]);
      at += step;
    }
    carry = len - (at - step);
    if (out.length > 20000) break;
  }
  const last = line[line.length - 1];
  if (!closed && Math.hypot(last[0] - out[out.length - 1][0], last[1] - out[out.length - 1][1]) > step * 0.25) out.push(last);
  if (closed && out.length > 1 && Math.hypot(out[0][0] - out[out.length - 1][0], out[0][1] - out[out.length - 1][1]) < step * 0.5) out.pop();
  return out;
}

export function dirsOf(pts: Array<[number, number] | S>, closed: boolean): Array<[number, number]> {
  const n = pts.length;
  return pts.map((_, i) => {
    const a = closed ? pts[(i - 1 + n) % n] : pts[Math.max(0, i - 1)];
    const b = closed ? pts[(i + 1) % n] : pts[Math.min(n - 1, i + 1)];
    const dx = b[0] - a[0], dy = b[1] - a[1], l = Math.hypot(dx, dy) || 1;
    return [dx / l, dy / l];
  });
}

function lengths(pts: S[]): number[] {
  const cum = [0];
  for (let i = 1; i < pts.length; i++) cum.push(cum[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  return cum;
}

function valueNoise(x: number, seed: number): number {
  const i = Math.floor(x), f = x - i, u = f * f * (3 - 2 * f);
  return hash01(i, seed) * (1 - u) + hash01(i + 1, seed) * u;
}

const pct = (id: string, label: string, def: number, max = 100, min = 0): StyleParam => ({ id, label, type: 'num', def, min, max, step: 1 });
const seedParam: StyleParam = { id: 'seed', label: 'Seed', type: 'num', def: 1, min: 1, max: 999, step: 1 };

function widthKind(id: string, label: string, params: StyleParam[], width: (st: StrokeGeom, s: BrushStyle, pts: S[], cum: number[], closed: boolean) => { l: number[]; r?: number[] }): void {
  registerStyleKind({
    id, group: 'brush', label, params,
    outline: (st, s) => {
      const c = centreOf(st);
      if (!c) return strokeRings(st);
      const cum = lengths(c.pts);
      const w = width(st, s, c.pts, cum, c.closed);
      return outlineAlong(c.pts, w.l, c.closed, w.r);
    },
  });
}

widthKind('tapered', 'Tapered', [pct('taper', 'Taper', 45, 50, 1)], (st, s, pts, cum) => {
  const t = pnum(s, 'taper', 45) / 100, total = cum[cum.length - 1] || 1;
  return { l: pts.map((p, i) => { const u = cum[i] / total, e = Math.min(u, 1 - u); return radiusAt(st, p[2]) * Math.max(0.04, e >= t ? 1 : Math.sin((e / t) * (Math.PI / 2))); }) };
});

widthKind('rough', 'Rough', [pct('amount', 'Roughness', 45), pct('grain', 'Grain', 60, 400, 5), seedParam], (st, s, pts, cum) => {
  const amt = pnum(s, 'amount', 45) / 100, grain = Math.max(0.5, (st.size * pnum(s, 'grain', 60)) / 100), seed = Math.round(pnum(s, 'seed', 1));
  const side = (k: number): number[] => pts.map((p, i) => {
    const n = valueNoise(cum[i] / grain, seed * 7 + k) * 0.7 + valueNoise((cum[i] / grain) * 3.1, seed * 13 + k) * 0.3;
    return Math.max(0.15, radiusAt(st, p[2]) * (1 + amt * (n - 0.5) * 2));
  });
  return { l: side(1), r: side(2) };
});

widthKind('calligraphic', 'Calligraphic', [{ id: 'angle', label: 'Nib angle', type: 'num', def: 45, min: -90, max: 90, step: 1 }, pct('thin', 'Thinnest', 15, 100, 1)], (st, s, pts, _cum, closed) => {
  const a = (pnum(s, 'angle', 45) * Math.PI) / 180, thin = pnum(s, 'thin', 15) / 100;
  const dirs = dirsOf(pts, closed);
  return { l: pts.map((p, i) => radiusAt(st, p[2]) * (thin + (1 - thin) * Math.abs(Math.sin(Math.atan2(dirs[i][1], dirs[i][0]) - a)))) };
});

registerStyleKind({
  id: 'dashed', group: 'brush', label: 'Dashed',
  params: [pct('dash', 'Dash', 300, 2000, 20), pct('gap', 'Gap', 150, 2000, 20)],
  outline: (st, s) => {
    const c = centreOf(st);
    if (!c) return strokeRings(st);
    const pts = resample(c.pts, Math.max(0.5, st.size * 0.15), c.closed);
    if (c.closed) pts.push(pts[0]);
    const cum = lengths(pts);
    const dash = Math.max(1, (st.size * pnum(s, 'dash', 300)) / 100), gap = Math.max(1, (st.size * pnum(s, 'gap', 150)) / 100);
    const out: Ring[] = [];
    let run: S[] = [];
    const flush = (): void => { if (run.length > 1) out.push(...outlineAlong(run, run.map((p) => radiusAt(st, p[2])), false)); run = []; };
    for (let i = 0; i < pts.length; i++) {
      if (cum[i] % (dash + gap) < dash) run.push(pts[i]); else flush();
    }
    flush();
    return out;
  },
});

function swingKind(id: 'zigzag' | 'wavy', label: string): void {
  registerStyleKind({
    id, group: 'brush', label,
    params: [pct('amp', 'Height', 100, 800, 5), pct('wave', 'Wavelength', 250, 2000, 20), pct('weight', 'Line weight', 35, 100, 5)],
    outline: (st, s) => {
      const c = centreOf(st);
      if (!c) return strokeRings(st);
      const amp = (st.size * pnum(s, 'amp', 100)) / 100, wave = Math.max(2, (st.size * pnum(s, 'wave', 250)) / 100), weight = pnum(s, 'weight', 35) / 100;
      const pts = resample(c.pts, id === 'zigzag' ? wave / 2 : wave / 16, c.closed);
      const dirs = dirsOf(pts, c.closed), cum = lengths(pts);
      const swung = pts.map((p, i): S => {
        const k = id === 'zigzag' ? (i % 2 ? 1 : -1) * (i === 0 || (!c.closed && i === pts.length - 1) ? 0 : 1) : Math.sin((cum[i] / wave) * Math.PI * 2);
        return [p[0] - dirs[i][1] * amp * k, p[1] + dirs[i][0] * amp * k, p[2]];
      });
      return outlineAlong(swung, swung.map((p) => Math.max(0.3, radiusAt(st, p[2]) * weight)), c.closed);
    },
  });
}
swingKind('zigzag', 'Zigzag');
swingKind('wavy', 'Wavy');

const f3 = (v: number): string => String(Math.round(v * 1000) / 1000);

function smoothClosed(p: Array<[number, number]>): string {
  const n = p.length;
  let d = `M${f3(p[0][0])} ${f3(p[0][1])}`;
  for (let i = 0; i < n; i++) {
    const a = p[(i - 1 + n) % n], b = p[i], c = p[(i + 1) % n], e = p[(i + 2) % n];
    d += `C${f3(b[0] + (c[0] - a[0]) / 6)} ${f3(b[1] + (c[1] - a[1]) / 6)} ${f3(c[0] - (e[0] - b[0]) / 6)} ${f3(c[1] - (e[1] - b[1]) / 6)} ${f3(c[0])} ${f3(c[1])}`;
  }
  return `${d}Z`;
}

function starD(points: number, inner: number): string {
  const out: string[] = [];
  for (let i = 0; i < points * 2; i++) {
    const r = i % 2 ? 0.5 * inner : 0.5, a = (i * Math.PI) / points - Math.PI / 2;
    out.push(`${i ? 'L' : 'M'}${f3(Math.cos(a) * r)} ${f3(Math.sin(a) * r)}`);
  }
  return `${out.join('')}Z`;
}

const K = 0.5523 * 0.5;
const CIRCLE = `M0.5 0C0.5 ${K} ${K} 0.5 0 0.5C${-K} 0.5 -0.5 ${K} -0.5 0C-0.5 ${-K} ${-K} -0.5 0 -0.5C${K} -0.5 0.5 ${-K} 0.5 0Z`;

function flowerD(): string {
  const pts: Array<[number, number]> = [];
  for (let i = 0; i < 12; i++) { const a = (i * Math.PI) / 6 - Math.PI / 2, r = i % 2 ? 0.2 : 0.5; pts.push([Math.cos(a) * r, Math.sin(a) * r]); }
  return smoothClosed(pts);
}

export const STAMP_SHAPES: Array<[string, string, string]> = [
  ['circle', 'Dots along', CIRCLE],
  ['star', 'Stars', starD(5, 0.45)],
  ['heart', 'Hearts', 'M0 0.42C-0.52 0.08 -0.5 -0.34 -0.24 -0.42C-0.1 -0.46 0 -0.36 0 -0.26C0 -0.36 0.1 -0.46 0.24 -0.42C0.5 -0.34 0.52 0.08 0 0.42Z'],
  ['leaf', 'Leaves', 'M-0.5 0C-0.3 -0.3 0.2 -0.32 0.5 0C0.2 0.32 -0.3 0.3 -0.5 0Z'],
  ['diamond', 'Diamonds', 'M0 -0.5L0.32 0L0 0.5L-0.32 0Z'],
  ['flower', 'Flowers', flowerD()],
  ['drop', 'Drops', 'M0.5 0C0.2 -0.12 -0.08 -0.3 -0.3 -0.3C-0.46 -0.3 -0.5 -0.14 -0.5 0C-0.5 0.14 -0.46 0.3 -0.3 0.3C-0.08 0.3 0.2 0.12 0.5 0Z'],
];

interface Place { x: number; y: number; s: number; r: number; i: number; a?: number }

/** What changes from stamp to stamp, past size and spacing: size variation and its scale, angle jitter and drift. */
function vary(s: BrushStyle, seed: number, unit: number): (p: Place, at: number, at2?: number) => Place {
  const sv = pnum(s, 'sizevar', 0) / 100, sw = Math.max(0.1, pnum(s, 'sizescale', 300) / 100) * unit;
  const aj = (pnum(s, 'anglejit', 0) * Math.PI) / 180, ad = (pnum(s, 'drift', 0) * Math.PI) / 180;
  const noise = (at: number, at2: number | undefined, k: number): number => (at2 === undefined ? valueNoise(at / sw, seed * k) : (valueNoise(at / sw, seed * k) + valueNoise(at2 / sw, seed * k + 1)) / 2);
  return (p, at, at2) => {
    if (sv) p.s = Math.max(0.5, p.s * (1 + sv * (noise(at, at2, 3) - 0.5) * 2));
    if (aj) p.r += (hash01(p.i, seed * 17 + 3) - 0.5) * 2 * aj;
    if (ad) p.r += (noise(at, at2, 5) - 0.5) * 2 * ad;
    return p;
  };
}

const seedNow = (s: BrushStyle, seed: number): number => seed + boilKey(s) * 7919;

function placesOf(st: StrokeGeom, s: BrushStyle, seed0: number): Place[] {
  const c = centreOf(st), seed = seedNow(s, seed0);
  const scale = pnum(s, 'scale', 100) / 100, gap = Math.max(0.1, pnum(s, 'gap', 120) / 100), turn = pnum(s, 'turn', 1) > 0, jitter = pnum(s, 'jitter', 0) / 100;
  const alpha = pnum(s, 'popacity', 0) > 0;
  if (!c) return st.pts.length >= 3 ? [{ x: st.pts[0], y: st.pts[1], s: radiusAt(st, st.pts[2]) * 2 * scale, r: 0, i: 0, ...(alpha ? { a: Math.max(0.05, Math.min(1, st.pts[2])) } : {}) }] : [];
  const step = Math.max(1, st.size * scale * gap);
  const pts = resample(c.pts, step, c.closed);
  const dirs = dirsOf(pts, c.closed), cum = lengths(pts), more = vary(s, seed, Math.max(1, st.size * scale));
  return pts.slice(0, 4000).map((p, i) => {
    const j = jitter ? (hash01(i, seed * 31 + 7) - 0.5) * 2 * jitter : 0;
    const out: Place = { x: p[0], y: p[1], s: Math.max(0.5, radiusAt(st, p[2]) * 2 * scale * (1 + j * 0.5)), r: (turn ? Math.atan2(dirs[i][1], dirs[i][0]) : 0) + j * Math.PI * 0.5, i };
    if (alpha) out.a = Math.max(0.05, Math.min(1, p[2]));
    return more(out, cum[i]);
  });
}

/** Stamps over an area, on a grid as far apart as Spacing, nudged by Scatter: the area's clip trims them. */
function areaPlaces(d: PathData, s: BrushStyle, seed0: number): Place[] {
  const b = boundsOf(d);
  if (!b) return [];
  const seed = seedNow(s, seed0), size = Math.max(1, (24 * pnum(s, 'scale', 100)) / 100), step = Math.max(2, size * Math.max(0.1, pnum(s, 'gap', 120) / 100));
  const jitter = pnum(s, 'jitter', 0) / 100, more = vary(s, seed, size), out: Place[] = [];
  const cols = Math.ceil((b.w + size) / step) + 1, rows = Math.ceil((b.h + size) / step) + 1;
  if (cols * rows > 6000) return out;
  for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
    const i = y * cols + x, jx = jitter ? (hash01(i, seed * 31 + 7) - 0.5) * jitter * step : 0, jy = jitter ? (hash01(i, seed * 37 + 11) - 0.5) * jitter * step : 0;
    const px = b.x - size / 2 + x * step + (y % 2 ? step / 2 : 0) + jx, py = b.y - size / 2 + y * step + jy;
    out.push(more({ x: px, y: py, s: size * (1 + (jitter ? (hash01(i, seed * 41 + 3) - 0.5) * jitter * 0.5 : 0)), r: jitter ? (hash01(i, seed * 43 + 5) - 0.5) * jitter * Math.PI : 0, i }, px, py));
  }
  return out;
}

function boundsOf(d: PathData): { x: number; y: number; w: number; h: number } | null {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const sp of d) for (const p of sp.pts) for (const [x, y] of [[p.x, p.y], [p.ix, p.iy], [p.ox, p.oy]]) { if (x < x0) x0 = x; if (y < y0) y0 = y; if (x > x1) x1 = x; if (y > y1) y1 = y; }
  return x0 <= x1 ? { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } : null;
}

const flag = (id: string, label: string, def: 0 | 1): StyleParam => ({ id, label, type: 'num', def, min: 0, max: 1, step: 1 });

/** The settings of a stamp style, the Stroke Brush ones of Moho among them; `boil` and `boilrate` show only in a host that animates. */
const stampParams: StyleParam[] = [
  { id: 'scale', label: 'Stamp size', type: 'num', def: 100, min: 10, max: 500, step: 1 },
  pct('sizevar', 'Size variation', 0),
  pct('sizescale', 'Variation scale', 300, 2000, 10),
  { id: 'gap', label: 'Spacing', type: 'num', def: 120, min: 10, max: 1000, step: 1 },
  flag('turn', 'Follow the line', 1),
  { id: 'jitter', label: 'Scatter', type: 'num', def: 0, min: 0, max: 100, step: 1 },
  { id: 'anglejit', label: 'Angle jitter', type: 'num', def: 0, min: 0, max: 180, step: 1 },
  { id: 'drift', label: 'Angle drift', type: 'num', def: 0, min: 0, max: 180, step: 1 },
  { id: 'hue', label: 'Hue drift', type: 'num', def: 0, min: 0, max: 180, step: 1 },
  pct('light', 'Brightness drift', 0, 50),
  flag('popacity', 'Pressure sets opacity', 0),
  flag('merge', 'Merge overlaps', 1),
  flag('each', 'One shape per stamp', 0),
  flag('random', 'Random order', 0),
  flag('boil', 'Line boil', 0),
  { id: 'boilrate', label: 'Boil every (frames)', type: 'num', def: 2, min: 1, max: 24, step: 1 },
];

/** The settings a host shows for a stamp style: Line boil's only where the host animates. */
export const BOIL_PARAMS: readonly string[] = ['boil', 'boilrate'];

/** The stamps split into shapes that differ: in color and opacity (each kept together unless Merge overlaps is off),
 *  and, for a stamp of several shapes, which shape each stamp shows. Null when they are all alike and of one shape. */
function looksOf(shapes: StampPart[], at: Place[], s: BrushStyle, seed0: number): StampLook[] | null {
  const seed = seedNow(s, seed0), hue = pnum(s, 'hue', 0), light = pnum(s, 'light', 0), each = pnum(s, 'each', 0) > 0 && shapes.length > 1;
  const rand = pnum(s, 'random', 0) > 0, merge = pnum(s, 'merge', 1) > 0 || at.length > 1500;
  if (!hue && !light && merge && !each && shapes.length === 1 && !shapes[0].color && !at.some((p) => p.a !== undefined && p.a < 1)) return null;
  const L = 6, q = (v: number): number => Math.round(v * L) / L;
  const groups = new Map<string, { k: number; at: Place[]; shift: [number, number]; alpha?: number }>();
  at.forEach((p, n) => {
    const shift: [number, number] = [hue ? Math.round(q((hash01(p.i, seed * 53 + 5) - 0.5) * 2) * hue) : 0, light ? Math.round(q((hash01(p.i, seed * 59 + 9) - 0.5) * 2) * light) : 0];
    const alpha = p.a !== undefined ? Math.round(p.a * 10) / 10 : undefined;
    const ks = each ? [rand ? Math.floor(hash01(p.i, seed * 61 + 13) * shapes.length) % shapes.length : n % shapes.length] : shapes.map((_, k) => k);
    for (const k of ks) {
      const key = merge ? `${k}|${shift[0]}|${shift[1]}|${alpha ?? ''}` : `${k}|${n}`;
      const g = groups.get(key);
      if (g) g.at.push(p); else groups.set(key, { k, at: [p], shift, ...(alpha !== undefined ? { alpha } : {}) });
    }
  });
  return [...groups.values()].map((g) => ({
    d: placeStamps(shapes[g.k].d, g.at),
    ...(shapes[g.k].color ? { color: shapes[g.k].color } : {}),
    ...(g.shift[0] || g.shift[1] ? { shift: g.shift } : {}),
    ...(g.alpha !== undefined && g.alpha < 1 ? { alpha: g.alpha } : {}),
  }));
}

const parsed = new Map<string, PathData>();
function shapeOf(d: string): PathData {
  let p = parsed.get(d);
  if (!p) { p = parseSvgD(d); if (parsed.size > 64) parsed.clear(); parsed.set(d, p); }
  return p;
}

function seedOf(id: string): number { let h = 7; for (let i = 0; i < id.length; i++) h = (h * 31 + id.charCodeAt(i)) | 0; return h & 0xffff; }

export function placeStamps(d: string, at: Place[]): PathData {
  const unit = shapeOf(d), out: PathData = [];
  for (const p of at) { const c = Math.cos(p.r) * p.s, sn = Math.sin(p.r) * p.s; out.push(...transformPath(unit, [c, sn, -sn, c, p.x, p.y])); }
  return out;
}

/** A stamp kind over its shapes: along a stroke (one shape when nothing differs, else looksOf's parts) and over an area. */
function stampKind(id: string, label: string, shapes: (s: BrushStyle) => StampPart[], params: StyleParam[] = stampParams): void {
  registerStyleKind({
    id, group: 'stamp', label, params,
    stamps: (st, s) => { const sh = shapes(s); return placeStamps(sh.length === 1 ? sh[0].d : sh.map((x) => x.d).join(' '), placesOf(st, s, seedOf(s.id))); },
    parts: (st, s) => looksOf(shapes(s), placesOf(st, s, seedOf(s.id)), s, seedOf(s.id)),
    area: (d, s) => { const sh = shapes(s), at = areaPlaces(d, s, seedOf(s.id)); return looksOf(sh, at, s, seedOf(s.id)) ?? [{ d: placeStamps(sh[0].d, at) }]; },
  });
}

for (const [id, label, d] of STAMP_SHAPES) stampKind(`stamp-${id}`, label, () => [{ d }]);

stampKind('stamp-art', 'Selection stamp', (s) => (s.parts?.length ? s.parts : [{ d: s.art || CIRCLE }]));

/** Every built-in shape in one style, one per stamp by default: Moho's brush of several stamps. */
const MIXED: StampPart[] = STAMP_SHAPES.map(([, , d]) => ({ d }));
stampKind('stamp-mixed', 'Mixed shapes', () => MIXED, stampParams.map((p) => (p.id === 'each' || p.id === 'random' ? { ...p, def: 1 } : p)));

const color2: StyleParam = { id: 'color2', label: 'Second color', type: 'color', def: '#ffffff' };
const size = (def: number): StyleParam => ({ id: 'size', label: 'Scale', type: 'num', def, min: 2, max: 400, step: 1 });
const angle = (def: number): StyleParam => ({ id: 'angle', label: 'Angle', type: 'num', def, min: -180, max: 180, step: 1 });
const ground: StyleParam = { id: 'color', label: 'Color', type: 'color', def: '#5b7cfa' };

registerStyleKind({
  id: 'checker', group: 'tile', label: 'Checker', params: [ground, color2, size(16), angle(0)],
  tile: (s) => { const k = pnum(s, 'size', 16); return { w: k * 2, h: k * 2, angle: pnum(s, 'angle', 0), prims: [{ kind: 'rect', x: k, y: 0, w: k, h: k }, { kind: 'rect', x: 0, y: k, w: k, h: k }] }; },
});

registerStyleKind({
  id: 'stripes', group: 'tile', label: 'Stripes', params: [ground, color2, size(12), { id: 'ratio', label: 'Thickness', type: 'num', def: 50, min: 5, max: 95, step: 1 }, angle(45)],
  tile: (s) => { const k = pnum(s, 'size', 12) * 2, w = (k * pnum(s, 'ratio', 50)) / 100; return { w: k, h: k, angle: pnum(s, 'angle', 45), prims: [{ kind: 'rect', x: 0, y: 0, w, h: k }] }; },
});

registerStyleKind({
  id: 'dots', group: 'tile', label: 'Dots', params: [ground, color2, size(14), { id: 'dot', label: 'Dot size', type: 'num', def: 45, min: 5, max: 100, step: 1 }, angle(45)],
  tile: (s) => { const k = pnum(s, 'size', 14), r = (k * pnum(s, 'dot', 45)) / 200; return { w: k, h: k, angle: pnum(s, 'angle', 45), prims: [{ kind: 'circle', x: k / 2, y: k / 2, r }] }; },
});

registerStyleKind({
  id: 'noise', group: 'tile', label: 'Noise', params: [ground, color2, size(4), { id: 'amount', label: 'Amount', type: 'num', def: 70, min: 0, max: 100, step: 1 }, seedParam],
  tile: (s) => {
    const k = pnum(s, 'size', 4), amt = pnum(s, 'amount', 70) / 100, seed = Math.round(pnum(s, 'seed', 1));
    const prims: TilePrim[] = [];
    for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) {
      const lvl = Math.floor(hash01(y * 8 + x, seed) * 4);
      if (lvl) prims.push({ kind: 'rect', x: x * k, y: y * k, w: k, h: k, a: Math.round((lvl / 3) * amt * 100) / 100 });
    }
    return { w: k * 8, h: k * 8, angle: 0, prims };
  },
});
