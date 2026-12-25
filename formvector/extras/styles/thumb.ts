// A style's thumbnail for the Styles panel: a brush or stamp style drawn along a sample wave, a tile style as a patch
// of its pattern. Plain SVG markup in currentColor (a stamp's own colors kept), kept per style object.
import { toSvgD } from '../../engine/geometry';
import { strokeRings, type StrokeGeom } from '../vbrush/outline';
import { ringsToPath } from '../vbrush/node';
import { pcolor, pnum, styleKind, type BrushStyle } from './kinds';

const W = 56, H = 28;

function wave(w: number, h: number, steps: number): StrokeGeom {
  const pts: number[] = [];
  for (let i = 0; i <= steps; i++) { const x = 6 + (i / steps) * (w - 12); pts.push(x, h / 2 + Math.sin((i / steps) * Math.PI * 2) * 6, 0.55 + 0.45 * Math.sin((i / steps) * Math.PI)); }
  return { pts, size: 6 };
}
const WAVE = wave(W, H, 24), LONG_W = 324, LONG_H = 72, LONG = wave(LONG_W, LONG_H, 96);

const kept = new WeakMap<BrushStyle, string>();

const esc = (v: string): string => v.replace(/[^#0-9a-zA-Z]/g, '');

function tileSvg(s: BrushStyle): string {
  const t = styleKind(s.kind)?.tile?.(s);
  if (!t) return '';
  const k = Math.min(1, 16 / Math.max(t.w, t.h, 1)), id = `fvt${Math.random().toString(36).slice(2, 8)}`;
  const bg = esc(pcolor(s, 'color', '#5b7cfa')), fg = esc(pcolor(s, 'color2', '#ffffff'));
  const prims = t.prims.map((p) => (p.kind === 'rect' ? `<rect x="${p.x}" y="${p.y}" width="${p.w}" height="${p.h}"` : `<circle cx="${p.x}" cy="${p.y}" r="${p.r}"`) + ` fill="${fg}"${p.a !== undefined ? ` fill-opacity="${p.a}"` : ''}/>`).join('');
  return `<defs><pattern id="${id}" width="${t.w}" height="${t.h}" patternUnits="userSpaceOnUse" patternTransform="scale(${k}) rotate(${t.angle})"><rect width="${t.w}" height="${t.h}" fill="${bg}"/>${prims}</pattern></defs><rect x="2" y="2" width="${W - 4}" height="${H - 4}" rx="3" fill="url(#${id})"/>`;
}

/** A line with the style. In a thumbnail large stamps are brought down to fit; `line` shows them at their size. */
function lineSvg(s: BrushStyle, line?: StrokeGeom): string {
  const k = styleKind(s.kind);
  if (!k) return '';
  const g = line ?? { ...WAVE, size: WAVE.size * (k.group === 'stamp' ? Math.min(1.6, 100 / Math.max(40, pnum(s, 'scale', 100))) : 1) };
  const looks = k.parts?.(g, s);
  if (looks?.length) return looks.map((p) => `<path d="${toSvgD(p.d, 2)}" fill="${p.color ? esc(p.color) : 'currentColor'}"${p.alpha !== undefined ? ` fill-opacity="${p.alpha}"` : ''}/>`).join('');
  const d = k.stamps ? k.stamps(g, s) : k.outline ? ringsToPath(k.outline(g, s)) : ringsToPath(strokeRings(g));
  return `<path d="${toSvgD(d, 2)}" fill="currentColor"/>`;
}

/** The thumbnail of a style, 56 by 28. */
export function styleThumb(s: BrushStyle): string {
  const hit = kept.get(s);
  if (hit !== undefined) return hit;
  const body = styleKind(s.kind)?.tile ? tileSvg(s) : lineSvg(s);
  const out = `<svg viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" aria-hidden="true">${body}</svg>`;
  kept.set(s, out);
  return out;
}

/** A longer line with a brush or stamp style at its true size, for a form that sets the style up. */
export const styleLine = (s: BrushStyle): string => `<svg viewBox="0 0 ${LONG_W} ${LONG_H}" width="${LONG_W}" height="${LONG_H}" aria-hidden="true">${lineSvg(s, LONG)}</svg>`;

const defaults = new Map<string, BrushStyle>();

/** The thumbnail of a kind at its default settings. */
export function kindThumb(kind: string): string {
  let s = defaults.get(kind);
  if (!s) { s = { id: `kind-${kind}`, name: kind, kind }; defaults.set(kind, s); }
  return styleThumb(s);
}
