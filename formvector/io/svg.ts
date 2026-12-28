import { selectionBounds, visualBounds } from '../engine/bounds';
import { childrenOf, findNode, newDoc, newId } from '../engine/doc';
import { ARROWHEADS, arrowGeometry, brushGeometry, effectPath, has3d, rasterEffects, rasterEffectsOf, strokeOutline, textureImageKeys, threeDFaces, type RasterFx } from '../engine/effects';
import { apply, emptyRect, inflate as inflateRect, isEmptyRect, mul, parseSvgD, pathBounds, toSvgD, transformPath, unionRect, ellipsePath, rectPath, linePath, polyToPath } from '../engine/geometry';
import { liveChildren } from '../engine/live';
import { liveFaceNodes } from '../engine/livepaint';
import { fxNode } from '../engine/groupfx';
import { derivedArt } from '../engine/shaper';
import { meshQuads, meshRim, strayPatches } from '../engine/mesh';
import { isMeshMime } from '../engine/modelmesh';
import { latticeCopies, patternLattice } from '../engine/pattern';
import { instanceArt } from '../engine/symbolism';
import { cssColor, fill, freeformPixels, gradientAt, hex, NONE, perceptualStops, parseColor, resolvePaint, solid, stop, stroke, linearGradient, radialGradient } from '../engine/paint';
import { clipGeometry, docArtBounds, gradientGeom, knockoutShape, knocksOut, renderNode } from '../engine/render';
import { gradientStrokeArt, strokeRegion, type GradientStrokeArt, type StrokePiece } from '../engine/stroke-gradient';
import { glyphBox, glyphMat, glyphOutline, glyphShape, layoutText, weightOf, DEFAULT_CHAR } from '../engine/text';
import { lowerDoc } from '../engine/kinds';
import { BLEND_MODES, UNIT_PT, type AppearanceItem, type Doc, type Effect, type Gradient, type GroupNode, type LayerNode, type Mat, type MeshNode, type Paint, type PathData, type PathNode, type PatternDef, type Project, type Rect, type StrokeItem, type TextNode, type VNode } from '../engine';
import { docFromManifest } from './native';
import { cssFilterEffects, filterChain, filterEffects, filterPrimitives, type FilterScale } from './svg-filter';
import { clipOf, fitViewBox, markers, maskOf, patternPaint, refId, userBox, type MarkerOut, type RefCtx } from './svg-refs';
import { importText, textFromHint, type TextEnv } from './svg-text';

export interface SvgOptions {
  artboard: number | 'all' | 'art';
  precision: number;
  ids?: string[];
  /** The outline of a text object, for text written as paths; left out, or null for one object, it stays text. */
  outlineText?: (n: TextNode) => Promise<PathData | null>;
  /** The app's own document data, kept inside the file so that it opens again as it was. */
  manifest?: (p: Project) => Record<string, unknown>;
  /** Writes the size in the document's own unit (210mm) instead of plain numbers of points. */
  sized?: boolean;
}
const BLEND_CSS = new Map(BLEND_MODES.map((b) => [b.id, b.css === 'source-over' ? 'normal' : b.css]));

const esc = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const num = (v: number, p = 3): string => String(Math.round(v * 10 ** p) / 10 ** p);
const mat = (m: Mat, p: number): string => `matrix(${m.map((v) => num(v, p + 2)).join(' ')})`;

export async function blobToDataUrl(b: Blob): Promise<string> {
  return new Promise((res, rej) => { const r = new FileReader(); r.onload = () => res(String(r.result)); r.onerror = () => rej(r.error); r.readAsDataURL(b); });
}

class Writer {
  private defs: string[] = [];
  private n = 0;
  private gradients = new Map<string, string>();
  private symbolArts = new Map<VNode, string>();
  private patIds = new Map<string, string>();
  private patArts = new Map<string, string>();
  private ko = false;
  readonly emitted = new Set<string>();
  constructor(private readonly p: Project, private readonly o: SvgOptions, private readonly images: Map<string, string>, private readonly outlines: Map<string, PathData>) {}
  get doc(): Doc { return this.p.doc; }
  id(prefix: string): string { this.n++; return `${prefix}${this.n}`; }
  defsXml(): string { return this.defs.length ? `<defs>${this.defs.join('')}</defs>` : ''; }
  d(d: PathData): string { return toSvgD(d, this.o.precision); }

  paint(raw: Paint, b: Rect): { v: string; op: number } {
    const p = resolvePaint(this.doc, raw);
    if (p.type === 'none') return { v: 'none', op: 1 };
    if (p.type === 'color') return { v: hex(p.color), op: 1 };
    if (p.type === 'gradient') return { v: `url(#${this.gradient(p.gradient, b)})`, op: 1 };
    const def = this.doc.patterns.find((x) => x.id === p.pattern);
    if (!def) return { v: 'none', op: 1 };
    const pkey = `${def.id}|${(p.xf ?? []).join(',')}`, hadPat = this.patIds.get(pkey);
    if (hadPat) return { v: `url(#${hadPat})`, op: 1 };
    const id = this.id('pat'), l = patternLattice(def);
    let art = this.patArts.get(def.id);
    if (!art) { art = this.id('patart'); this.patArts.set(def.id, art); this.defs.push(`<g id="${art}">${this.node(def.art)}</g>`); }
    const copies = latticeCopies(def, 1).map((o) => `<use href="#${art}" transform="translate(${num(o.x - def.tile.x)} ${num(o.y - def.tile.y)})"/>`).join('');
    const meta = ` data-name="${esc(def.name)}" data-formpath-art="${art}" data-formpath-pattern="${def.type} ${num(def.tile.x)} ${num(def.tile.y)} ${num(def.tile.w)} ${num(def.tile.h)} ${num(def.hs)} ${num(def.vs)} ${num(def.brick ?? 0.5)} ${(def.overlap ?? ['left', 'top']).join(' ')}"`;
    this.defs.push(`<pattern id="${id}" patternUnits="userSpaceOnUse" x="${num(def.tile.x)}" y="${num(def.tile.y)}" width="${num(l.w)}" height="${num(l.h)}"${p.xf ? ` patternTransform="${mat(p.xf, this.o.precision)}"` : ''}${meta}>${copies}</pattern>`);
    this.patIds.set(pkey, id);
    return { v: `url(#${id})`, op: 1 };
  }

  gradient(gr: Gradient, b: Rect): string {
    const g = gradientGeom(gr, b);
    const sorted = [...gr.stops].sort((a, c) => a.offset - c.offset);
    const stops: string[] = [];
    const pst = perceptualStops(gr);
    if (pst) for (const s of pst) stops.push(`<stop offset="${num(s.t, 4)}" stop-color="${hex(s.color)}"${s.opacity < 1 ? ` stop-opacity="${num(s.opacity)}"` : ''}/>`);
    else sorted.forEach((s, i) => {
      stops.push(`<stop offset="${num(s.offset, 4)}" stop-color="${hex(s.color)}"${s.opacity < 1 ? ` stop-opacity="${num(s.opacity)}"` : ''}/>`);
      const next = sorted[i + 1];
      if (next && Math.abs(s.mid - 0.5) > 0.01) { const t = s.offset + (next.offset - s.offset) * s.mid, c = gradientAt(gr, t); stops.push(`<stop offset="${num(t, 4)}" stop-color="${hex(c.color)}"${c.opacity < 1 ? ` stop-opacity="${num(c.opacity)}"` : ''}/>`); }
    });
    const key = `${gr.kind}|${num(g.x1)},${num(g.y1)},${num(g.x2)},${num(g.y2)}|${stops.join('')}`;
    const had = this.gradients.get(key);
    if (had) return had;
    const id = this.id('grad');
    this.gradients.set(key, id);
    if (gr.kind === 'radial') {
      const r = Math.hypot(g.x2 - g.x1, g.y2 - g.y1);
      const aspect = gr.aspect && gr.aspect !== 1 ? ` gradientTransform="translate(${num(g.x1)} ${num(g.y1)}) scale(1 ${num(gr.aspect)}) translate(${num(-g.x1)} ${num(-g.y1)})"` : '';
      this.defs.push(`<radialGradient id="${id}" gradientUnits="userSpaceOnUse" cx="${num(g.x1)}" cy="${num(g.y1)}" r="${num(r)}"${g.fx !== undefined ? ` fx="${num(g.fx)}" fy="${num(g.fy ?? g.y1)}"` : ''}${aspect}>${stops.join('')}</radialGradient>`);
    } else this.defs.push(`<linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="${num(g.x1)}" y1="${num(g.y1)}" x2="${num(g.x2)}" y2="${num(g.y2)}">${stops.join('')}</linearGradient>`);
    return id;
  }

  freeform(gr: Gradient, b: Rect, d: PathData, rule: string, opacity: number, blend: string): string {
    if (!gr.points?.length || isEmptyRect(b) || typeof document === 'undefined') return '';
    const side = 256, W = Math.max(2, Math.round((side * b.w) / Math.max(b.w, b.h))), H = Math.max(2, Math.round((side * b.h) / Math.max(b.w, b.h)));
    const c = document.createElement('canvas');
    c.width = W; c.height = H;
    const g = c.getContext('2d');
    if (!g) return '';
    const img = g.createImageData(W, H);
    img.data.set(freeformPixels(gr, b, W, H));
    g.putImageData(img, 0, 0);
    const cid = this.id('clip');
    this.defs.push(`<clipPath id="${cid}"><path d="${this.d(d)}"${rule === 'evenodd' ? ' clip-rule="evenodd"' : ''}/></clipPath>`);
    return `<image href="${c.toDataURL('image/png')}" x="${num(b.x)}" y="${num(b.y)}" width="${num(b.w)}" height="${num(b.h)}" preserveAspectRatio="none" clip-path="url(#${cid})"${opacity < 1 ? ` opacity="${num(opacity)}"` : ''}${blend}/>`;
  }

  filter(fx: RasterFx[]): string {
    const id = this.id('fx'), parts: string[] = [];
    let src = 'SourceGraphic';
    fx.forEach((f, i) => {
      const out = `r${i}`;
      if (f.kind === 'blur') parts.push(`<feGaussianBlur in="${src}" stdDeviation="${num(f.blur)}" result="${out}"/>`);
      else if (f.kind === 'drop_shadow' || f.kind === 'outer_glow') parts.push(`<feGaussianBlur in="${src}" stdDeviation="${num(f.blur)}" result="b${i}"/><feOffset in="b${i}" dx="${num(f.dx)}" dy="${num(f.dy)}" result="o${i}"/><feFlood flood-color="${f.color}" flood-opacity="${num(f.opacity)}"/><feComposite in2="o${i}" operator="in" result="s${i}"/><feMerge result="${out}"><feMergeNode in="s${i}"/><feMergeNode in="${src}"/></feMerge>`);
      else if (f.kind === 'inner_glow') parts.push(`<feComponentTransfer in="${src}" result="a${i}"><feFuncA type="table" tableValues="1 0"/></feComponentTransfer><feGaussianBlur in="a${i}" stdDeviation="${num(f.blur)}" result="b${i}"/><feFlood flood-color="${f.color}" flood-opacity="${num(f.opacity)}"/><feComposite in2="b${i}" operator="in" result="c${i}"/><feComposite in="c${i}" in2="${src}" operator="in" result="g${i}"/><feMerge result="${out}"><feMergeNode in="${src}"/><feMergeNode in="g${i}"/></feMerge>`);
      else parts.push(`<feGaussianBlur in="${src}" stdDeviation="${num(f.blur)}" result="b${i}"/><feComposite in="${src}" in2="b${i}" operator="in" result="${out}"/>`);
      src = out;
    });
    this.defs.push(`<filter id="${id}" x="-50%" y="-50%" width="200%" height="200%" color-interpolation-filters="sRGB">${parts.join('')}</filter>`);
    return id;
  }

  wrap(n: VNode, inner: string): string {
    const attrs: string[] = [];
    if (n.opacity < 1) attrs.push(`opacity="${num(n.opacity)}"`);
    if (n.blend !== 'normal') attrs.push(`style="mix-blend-mode:${BLEND_CSS.get(n.blend) ?? 'normal'}"`);
    const fx = rasterEffects(n);
    if (fx.length) attrs.push(`filter="url(#${this.filter(fx)})"`);
    if (n.mask && !n.mask.disabled) { const mid = this.id('mask'); this.defs.push(`<mask id="${mid}" maskUnits="userSpaceOnUse" x="-100000" y="-100000" width="200000" height="200000">${this.node(n.mask.art)}</mask>`); attrs.push(`mask="url(#${mid})"`); }
    if (n.name) attrs.push(`data-name="${esc(n.name)}"`);
    if (!attrs.length) return inner;
    return `<g ${attrs.join(' ')}>${inner}</g>`;
  }

  strokeAttrs(s: StrokeItem, b: Rect): string {
    const pt = this.paint(s.paint, b);
    const a = [`fill="none"`, `stroke="${pt.v}"`, `stroke-width="${num(s.width)}"`];
    if (s.cap !== 'butt') a.push(`stroke-linecap="${s.cap === 'square' ? 'square' : 'round'}"`);
    if (s.join !== 'miter') a.push(`stroke-linejoin="${s.join}"`);
    if (s.join === 'miter' && s.miter !== 4) a.push(`stroke-miterlimit="${num(s.miter)}"`);
    if (s.dash.length) { a.push(`stroke-dasharray="${s.dash.map((v) => num(v)).join(' ')}"`); if (s.dashOffset) a.push(`stroke-dashoffset="${num(s.dashOffset)}"`); }
    if (s.opacity < 1) a.push(`stroke-opacity="${num(s.opacity)}"`);
    return a.join(' ');
  }

  shape(n: VNode, d: PathData, rule: string): string {
    const b = selectionBounds(this.doc, [n]), out: string[] = [];
    for (const it of n.ap.items) {
      if (!it.visible) continue;
      const at = out.length;
      this.item(it, d, rule, b, out);
      const fx = rasterEffectsOf(it.effects).filter((f) => f.kind !== 'filter');
      if (fx.length && out.length > at) out.splice(at, out.length - at, `<g filter="url(#${this.filter(fx)})">${out.slice(at).join('')}</g>`);
    }
    return out.join('');
  }

  item(it: AppearanceItem, d: PathData, rule: string, b: Rect, out: string[]): void {
    const id = it.effects.some((e) => e.visible) ? effectPath(d, it.effects) : d;
    const blend = it.blend !== 'normal' ? ` style="mix-blend-mode:${BLEND_CSS.get(it.blend)}"` : '';
    if (it.kind === 'fill') {
      const rp = resolvePaint(this.doc, it.paint);
      if (rp.type === 'gradient' && rp.gradient.kind === 'freeform') { out.push(this.freeform(rp.gradient, b, id, rule, it.opacity, blend)); return; }
      const pt = this.paint(it.paint, b);
      if (pt.v === 'none') return;
      out.push(`<path d="${this.d(id)}" fill="${pt.v}"${rule === 'evenodd' ? ' fill-rule="evenodd"' : ''}${it.opacity < 1 ? ` fill-opacity="${num(it.opacity)}"` : ''}${blend}/>`);
      return;
    }
    if (it.width <= 0 || it.paint.type === 'none') return;
    const pt = this.paint(it.paint, b);
    if (it.brush) {
      const parts = brushGeometry(this.doc, id, it);
      if (parts) { const op = (part: { opacity?: number }): number => it.opacity * (part.opacity ?? 1); for (const part of parts) out.push(`<path d="${this.d(part.d)}" fill="${part.paint ? this.paint(part.paint, b).v : pt.v}"${op(part) < 1 ? ` fill-opacity="${num(op(part))}"` : ''}${blend}/>`); return; }
    }
    const art = gradientStrokeArt(this.doc, id, it, rule === 'evenodd' ? 'evenodd' : 'nonzero');
    if (art) { out.push(this.gradientStroke(art, strokeRegion(id, rule === 'evenodd' ? 'evenodd' : 'nonzero', it), it, b, blend)); return; }
    const closed = id.every((sp) => sp.closed);
    if ((it.profile && it.profile.length) || (it.align !== 'center' && closed)) {
      const outline = it.profile && it.profile.length ? strokeOutline(id, it) : null;
      if (outline) out.push(`<path d="${this.d(outline)}" fill="${pt.v}"${it.opacity < 1 ? ` fill-opacity="${num(it.opacity)}"` : ''}${blend}/>`);
      else {
        const cid = this.id('clip');
        if (it.align === 'inside') { this.defs.push(`<clipPath id="${cid}"><path d="${this.d(id)}"${rule === 'evenodd' ? ' clip-rule="evenodd"' : ''}/></clipPath>`); out.push(`<path d="${this.d(id)}" ${this.strokeAttrs({ ...it, width: it.width * 2 }, b)} clip-path="url(#${cid})"${blend}/>`); }
        else { const mid = this.id('mask'); this.defs.push(`<mask id="${mid}" maskUnits="userSpaceOnUse" x="-100000" y="-100000" width="200000" height="200000"><rect x="-100000" y="-100000" width="200000" height="200000" fill="#fff"/><path d="${this.d(id)}" fill="#000"${rule === 'evenodd' ? ' fill-rule="evenodd"' : ''}/></mask>`); out.push(`<path d="${this.d(id)}" ${this.strokeAttrs({ ...it, width: it.width * 2 }, b)} mask="url(#${mid})"${blend}/>`); }
      }
    } else out.push(`<path d="${this.d(id)}" ${this.strokeAttrs(it, b)}${blend}/>`);
    const arrows = arrowGeometry(id, it);
    if (arrows) out.push(`<path d="${this.d(arrows)}" fill="${pt.v}" data-arrows="${it.startArrow || 'none'} ${it.endArrow || 'none'} ${num(it.arrowScale[0])} ${num(it.arrowScale[1])} ${it.arrowAlign}"/>`);
  }

  kids(n: VNode, list: VNode[]): string {
    const prev = this.ko, ko = knocksOut(n, prev);
    this.ko = ko;
    const out = ko ? this.knockout(list) : list.map((c) => this.node(c)).join('');
    this.ko = prev;
    return out;
  }

  knockout(list: VNode[]): string {
    const vis = list.filter((c) => !c.hidden), art = vis.map((c) => this.node(c));
    if (vis.length < 2) return art.join('');
    const r = inflateRect(vis.reduce((acc, c) => unionRect(acc, visualBounds(this.doc, c)), emptyRect()), 4);
    const region = `x="${num(r.x)}" y="${num(r.y)}" width="${num(r.w)}" height="${num(r.h)}"`, ink = this.id('ink');
    this.defs.push(`<filter id="${ink}" filterUnits="userSpaceOnUse" ${region} color-interpolation-filters="sRGB"><feColorMatrix type="matrix" values="0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1 0"/></filter>`);
    const union: Array<string | undefined> = [];
    let next: string | undefined;
    for (let k = vis.length - 1; k >= 1; k--) {
      if (!vis[k].knockoutShape) {
        const id = this.id('kos');
        this.defs.push(`<g id="${id}">${this.node(knockoutShape(vis[k]))}${next ? `<use href="#${next}"/>` : ''}</g>`);
        next = id;
      }
      union[k] = next;
    }
    return vis.map((_, i) => {
      if (!union[i + 1] || !art[i]) return art[i];
      const mid = this.id('ko');
      this.defs.push(`<mask id="${mid}" maskUnits="userSpaceOnUse" ${region} color-interpolation="sRGB"><rect ${region} fill="#fff"/><g filter="url(#${ink})"><use href="#${union[i + 1]}"/></g></mask>`);
      return `<g mask="url(#${mid})">${art[i]}</g>`;
    }).join('');
  }

  gradientStroke(art: GradientStrokeArt, region: PathData, s: StrokeItem, b: Rect, blend: string): string {
    const fills = (list: StrokePiece[]): string => list.map((p) => `<path d="${this.d(p.d)}" fill="${this.paint(p.paint, b).v}"/>`).join('');
    const cid = this.id('clip');
    this.defs.push(`<clipPath id="${cid}"><path d="${this.d(region)}"/></clipPath>`);
    let mask = '';
    if (art.alpha) { const mid = this.id('mask'); this.defs.push(`<mask id="${mid}" maskUnits="userSpaceOnUse" x="-100000" y="-100000" width="200000" height="200000"><g clip-path="url(#${cid})">${fills(art.alpha)}</g></mask>`); mask = ` mask="url(#${mid})"`; }
    const body = `<g clip-path="url(#${cid})"${mask}>${fills(art.pieces)}</g>${fills(art.arrows)}`;
    return `<g data-name="Gradient Stroke"${s.opacity < 1 ? ` opacity="${num(s.opacity)}"` : ''}${blend}>${body}</g>`;
  }

  text(n: TextNode): string {
    const outlined = this.outlines.get(n.id);
    if (outlined) {
      const st = n.spans[0]?.style ?? DEFAULT_CHAR, b = selectionBounds(this.doc, [n]);
      const f = this.paint(st.fill, b), s = st.stroke.type !== 'none' ? ` stroke="${this.paint(st.stroke, b).v}" stroke-width="${num(st.strokeWidth)}"` : '';
      return `<path d="${this.d(outlined)}" fill="${f.v}"${s}/>`;
    }
    const lay = layoutText(n), b = selectionBounds(this.doc, [n]), pr = this.o.precision;
    const runs: string[] = [];
    const css = (st: typeof DEFAULT_CHAR, feats: boolean): string => {
      const ft = feats ? st.features.filter((t) => /^[a-z0-9]{4}$/.test(t)) : [], ax = Object.entries(st.axes ?? {}).filter(([k, v]) => /^[A-Za-z0-9 ]{4}$/.test(k) && Number.isFinite(v));
      const rules = [ft.length ? `font-feature-settings:${ft.map((t) => `'${t}'`).join(',')}` : '', ax.length ? `font-variation-settings:${ax.map(([k, v]) => `'${k}' ${num(v)}`).join(',')}` : ''].filter(Boolean);
      return rules.length ? ` style="${rules.join(';')}"` : '';
    };
    const face = (st: typeof DEFAULT_CHAR): string => {
      const { weight, italic } = weightOf(st.style), ax = st.axes ?? {}, w = Number.isFinite(ax.wght) ? Math.round(ax.wght) : weight;
      const slant = Number.isFinite(ax.slnt) && ax.slnt ? ` font-style="oblique ${num(-ax.slnt)}deg"` : italic || ax.ital ? ' font-style="italic"' : '';
      return `${w !== 400 ? ` font-weight="${w}"` : ''}${slant}${Number.isFinite(ax.wdth) && ax.wdth !== 100 ? ` font-stretch="${num(ax.wdth)}%"` : ''}`;
    };
    const outlineOnly = (g: (typeof lay.glyphs)[number]): boolean => g.gid !== undefined && Object.keys(g.style.axes ?? {}).some((k) => !['wght', 'wdth', 'slnt', 'ital'].includes(k));
    const one = (g: (typeof lay.glyphs)[number]): string => {
      const parts: string[] = [];
      const st = g.style, m = mul(glyphMat(g), [st.hscale / 100, 0, 0, st.vscale / 100, 0, 0]), f = this.paint(st.fill, b);
      const stroked = st.stroke.type !== 'none' && st.strokeWidth > 0, sv = stroked ? this.paint(st.stroke, b).v : '';
      const shape = g.gid !== undefined ? glyphOutline(st, g.gid) : g.t || g.parts ? glyphShape(g) : null;
      if (shape && shape.length) parts.push(`<path d="${this.d(transformPath(shape, mul(m, [g.size, 0, 0, g.size, 0, 0])))}" fill="${f.v}"${stroked ? ` stroke="${sv}" stroke-width="${num(st.strokeWidth)}" stroke-linejoin="round"` : ''}/>`);
      else {
        const deco = g.up ? '' : [st.underline ? 'underline' : '', st.strike ? 'line-through' : ''].filter(Boolean).join(' ');
        parts.push(`<text transform="${mat(m, pr)}" font-family="${esc(st.font)}" font-size="${num(g.size)}"${face(st)} fill="${f.v}"${stroked ? ` stroke="${sv}" stroke-width="${num(st.strokeWidth)}" stroke-linejoin="round"` : ''}${deco ? ` text-decoration="${deco}"` : ''}${css(st, false)}>${esc(g.mir ?? g.ch)}</text>`);
      }
      if (g.up && (st.underline || st.strike)) {
        const bx = glyphBox(g), t = Math.max(0.5, g.size * 0.06), gm = mat(glyphMat(g), pr);
        if (st.underline) parts.push(`<rect transform="${gm}" x="${num(bx.x + bx.w - t)}" y="${num(bx.y)}" width="${num(t)}" height="${num(bx.h)}" fill="${f.v}"/>`);
        if (st.strike) parts.push(`<rect transform="${gm}" x="${num(bx.x + bx.w / 2 - t / 2)}" y="${num(bx.y)}" width="${num(t)}" height="${num(bx.h)}" fill="${f.v}"/>`);
      }
      return parts.join('');
    };
    const glyphRuns = (gs: typeof lay.glyphs, bidi = false): string => {
      const parts: string[] = [];
      let cur: typeof lay.glyphs = [];
      const flush = (): void => {
        if (!cur.length) return;
        const st = cur[0].style;
        const f = this.paint(st.fill, b), s = st.stroke.type !== 'none' && st.strokeWidth > 0 ? ` stroke="${this.paint(st.stroke, b).v}" stroke-width="${num(st.strokeWidth)}"` : '';
        const deco = [st.underline ? 'underline' : '', st.strike ? 'line-through' : ''].filter(Boolean).join(' ');
        parts.push(`<tspan x="${cur.map((g) => num(g.x)).join(' ')}" y="${num(cur[0].y)}" font-family="${esc(st.font)}" font-size="${num(cur[0].size)}"${face(st)} fill="${f.v}"${s}${deco ? ` text-decoration="${deco}"` : ''}${css(st, true)}>${esc(cur.map((g) => g.mir ?? g.ch).join(''))}</tspan>`);
        cur = [];
      };
      const loose: string[] = [];
      for (const g of gs) {
        if (g.t || bidi || outlineOnly(g)) { if (g.ch !== ' ' && g.ch !== '\t') loose.push(one(g)); continue; }
        if (cur.length && (cur[0].style !== g.style || g.style.features.length || cur[cur.length - 1].y !== g.y)) flush();
        cur.push(g);
      }
      flush();
      return parts.join('') + (loose.length ? `</text><g${xfAttr} style="font-kerning:none">${loose.join('')}</g><text xml:space="preserve"${xfAttr}>` : '');
    };
    const xfAttr = n.xf[0] === 1 && n.xf[1] === 0 && n.xf[2] === 0 && n.xf[3] === 1 && !n.xf[4] && !n.xf[5] ? '' : ` transform="${mat(n.xf, pr)}"`;
    if (n.mode === 'path' || lay.vertical) {
      const parts: string[] = [];
      for (const g of lay.glyphs) {
        if (g.ch === ' ' || g.ch === '\t') continue;
        parts.push(one(g));
      }
      const xf = n.mode === 'path' || (n.xf[0] === 1 && n.xf[1] === 0 && n.xf[2] === 0 && n.xf[3] === 1 && !n.xf[4] && !n.xf[5]) ? '' : ` transform="${mat(n.xf, pr)}"`;
      const runs = n.spans.map((s) => { const fv = this.paint(s.style.fill, b).v; return { t: s.text, ft: s.style.font, fs: s.style.style, z: s.style.size, c: fv.startsWith('#') ? fv : '#000000', k: s.style.tracking, b: s.style.baseline }; });
      const tp = n.mode === 'path' && n.path ? ` data-formpath-textpath="${esc(JSON.stringify({ d: this.d(n.path), s: n.pathStart ?? 0, e: n.pathEnd ?? 1, f: n.pathFlip ? 1 : 0, fx: n.pathEffect ?? 'rainbow', al: n.pathAlign ?? 'baseline', sp: n.pathSpacing ?? 0, pa: n.para.align, r: runs }))}"` : '';
      return `<g${xf}${tp} style="font-kerning:none">${parts.join('')}</g>`;
    }
    for (const l of lay.lines) if (l.glyphs.length) runs.push(glyphRuns(l.glyphs, !!l.bidi));
    const xf = n.xf[0] === 1 && n.xf[1] === 0 && n.xf[2] === 0 && n.xf[3] === 1 && !n.xf[4] && !n.xf[5] ? '' : ` transform="${mat(n.xf, this.o.precision)}"`;
    return `<text xml:space="preserve"${xf}>${runs.join('')}</text>`;
  }

  baked(n: VNode): string | null {
    const gallery = (fx: RasterFx[]): boolean => fx.some((f) => f.kind === 'filter');
    if (typeof document === 'undefined' || !((n.kind === 'image' && n.warp) || gallery(rasterEffects(n)) || n.ap.items.some((i) => i.visible && gallery(rasterEffectsOf(i.effects))))) return null;
    const b = visualBounds(this.doc, n);
    if (isEmptyRect(b)) return '';
    const k = Math.min(Math.max(1, (this.doc.rasterPpi || 150) / 72), Math.sqrt(16e6 / Math.max(1, b.w * b.h))), W = Math.max(1, Math.ceil(b.w * k)), H = Math.max(1, Math.ceil(b.h * k));
    const c = document.createElement('canvas');
    c.width = W; c.height = H;
    const g = c.getContext('2d');
    if (!g) return '';
    g.setTransform(k, 0, 0, k, -b.x * k, -b.y * k);
    renderNode(g, { ...n, opacity: 1, blend: 'normal' } as VNode, { doc: this.doc, scale: k, outline: false, assets: (key) => this.p.bitmaps.get(key) ?? null, printing: true });
    const attrs = `${n.opacity < 1 ? ` opacity="${num(n.opacity)}"` : ''}${n.blend !== 'normal' ? ` style="mix-blend-mode:${BLEND_CSS.get(n.blend) ?? 'normal'}"` : ''}${n.name ? ` data-name="${esc(n.name)}"` : ''}`;
    return `<image href="${c.toDataURL('image/png')}" x="${num(b.x)}" y="${num(b.y)}" width="${num(b.w)}" height="${num(b.h)}" preserveAspectRatio="none"${attrs}/>`;
  }

  node(n: VNode): string {
    if (n.hidden) return '';
    if (n.ap.effects.length) n = fxNode(this.doc, n) ?? n;
    const baked = this.baked(n);
    if (baked !== null) return n.kind === 'layer' ? `<g id="${esc(n.id)}" data-name="${esc(n.name ?? 'Layer')}">${baked}</g>` : baked;
    const faces = n.kind !== 'layer' && has3d(n) ? threeDFaces(this.doc, n) : null;
    if (faces) return this.wrap(n, `<g>${faces.map((f) => this.node(f)).join('')}</g>`);
    switch (n.kind) {
      case 'layer': case 'group': {
        if (n.clip && n.children.length > 1) {
          const clipper = n.children[n.children.length - 1], geo = clipGeometry(clipper), cid = this.id('clip');
          if (geo) this.defs.push(`<clipPath id="${cid}"><path d="${this.d(geo.d)}"${geo.rule === 'evenodd' ? ' clip-rule="evenodd"' : ''}/></clipPath>`);
          const body = this.kids(n, n.children.slice(0, -1));
          const strokes = geo ? this.shape({ ...clipper, ap: { ...clipper.ap, items: clipper.ap.items.filter((i) => i.kind === 'stroke') } }, geo.d, geo.rule) : '';
          const inner = `<g${geo ? ` clip-path="url(#${cid})"` : ''}>${body}</g>${strokes}`;
          return n.kind === 'layer' ? `<g id="${esc(n.id)}" data-name="${esc(n.name ?? 'Layer')}">${inner}</g>` : this.wrap(n, inner);
        }
        const art = n.kind === 'group' ? derivedArt(n) : null;
        const body = n.kind === 'group' && n.livePaint ? liveFaceNodes(n).map((f) => this.node(f)).join('') + n.children.map((c) => this.node(c)).join('') : art ? art.map((c) => this.node(c)).join('') : this.kids(n, n.children);
        let extra = '';
        if (n.ap.items.length) { const geo: PathData = []; const collect = (x: VNode): void => { if (x.kind === 'path') geo.push(...x.d); else if (x.kind === 'compound') x.children.forEach((c) => geo.push(...c.d)); else childrenOf(x)?.forEach(collect); }; collect(n); if (geo.length) extra = this.shape(n, geo, 'nonzero'); }
        if (n.kind === 'layer') { const fx = rasterEffects(n); return `<g id="${esc(n.id)}" data-name="${esc(n.name ?? 'Layer')}"${n.opacity < 1 ? ` opacity="${num(n.opacity)}"` : ''}${n.blend !== 'normal' ? ` style="mix-blend-mode:${BLEND_CSS.get(n.blend) ?? 'normal'}"` : ''}${fx.length ? ` filter="url(#${this.filter(fx)})"` : ''}>${body}${extra}</g>`; }
        return this.wrap(n, `<g>${body}${extra}</g>`);
      }
      case 'blend': case 'envelope': case 'repeat': return this.wrap(n, `<g>${liveChildren(this.doc, n).map((c) => this.node(c)).join('')}</g>`);
      case 'path': if (n.guide) return ''; return this.wrap(n, this.shape(n, effectPath(n.d, n.ap.effects), n.rule));
      case 'compound': return this.wrap(n, this.shape(n, effectPath(n.children.flatMap((c) => c.d), n.ap.effects), n.rule));
      case 'text': return this.wrap(n, this.text(n));
      case 'image': { const href = this.images.get(n.src); if (href) this.emitted.add(n.src); return href ? this.wrap(n, `<image data-formpath-src="${esc(n.src)}" width="${n.w}" height="${n.h}" transform="${mat(n.xf, this.o.precision)}" preserveAspectRatio="none" href="${href}"/>`) : ''; }
      case 'symbol': {
        const s = this.doc.symbols.find((x) => x.id === n.symbol), art = instanceArt(this.doc, n);
        if (!s || !art) return '';
        let sid = this.symbolArts.get(art);
        if (!sid) { sid = this.id('sym'); this.symbolArts.set(art, sid); this.defs.push(`<symbol id="${sid}" data-name="${esc(s.name)}" overflow="visible">${this.node(art)}</symbol>`); }
        return this.wrap(n, `<use href="#${sid}" transform="${mat(n.xf, this.o.precision)}"/>`);
      }
      case 'mesh': return this.wrap(n, this.mesh(n));
    }
    return '';
  }

  private mesh(n: MeshNode): string {
    const cells = meshQuads(n, Math.max(4, Math.min(16, Math.round(64 / Math.max(n.rows, n.cols))))).map((q) => `<path d="M${q.pts.map((v) => `${num(v.x)} ${num(v.y)}`).join('L')}Z" fill="${cssColor(q.color)}"${q.opacity < 1 ? ` fill-opacity="${num(q.opacity)}"` : ` stroke="${cssColor(q.color)}" stroke-width="0.25"`}/>`).join('');
    if (strayPatches(n).length) return `<g shape-rendering="crispEdges">${cells}</g>`;
    const id = this.id('clip');
    this.defs.push(`<clipPath id="${id}"><path d="${this.d(meshRim(n))}"/></clipPath>`);
    return `<g shape-rendering="crispEdges" clip-path="url(#${id})">${cells}</g>`;
  }
}

export function exportRegion(p: Project, which: SvgOptions['artboard']): Rect {
  const d = p.doc;
  if (which === 'all') return d.artboards.reduce((r, a) => unionRect(r, { x: a.x, y: a.y, w: a.w, h: a.h }), emptyRect());
  if (which === 'art') { const b = docArtBounds(d); return isEmptyRect(b) ? { x: 0, y: 0, w: 1, h: 1 } : b; }
  const a = d.artboards[which] ?? d.artboards[0];
  return { x: a.x, y: a.y, w: a.w, h: a.h };
}

export async function exportSvg(src: Project, o: SvgOptions): Promise<string> {
  const low = lowerDoc(src.doc);
  const p = low === src.doc ? src : Object.assign(Object.create(src) as Project, { doc: low });
  const images = new Map<string, string>();
  for (const key of Object.keys(p.doc.images)) { const b = p.assets.get(key); if (b && !isMeshMime(p.doc.images[key].mime)) images.set(key, await blobToDataUrl(b)); }
  for (const key of textureImageKeys(p.doc)) { const b = p.assets.get(key); if (b && !p.bitmaps.has(key)) try { p.bitmaps.set(key, await createImageBitmap(b)); } catch { } }
  const outlines = new Map<string, PathData>();
  const outline = o.outlineText;
  if (outline) {
    const visit = async (n: VNode): Promise<void> => { if (n.kind === 'text') { const d = await outline(n); if (d) outlines.set(n.id, d); } for (const c of childrenOf(n) ?? []) await visit(c); };
    for (const l of p.doc.layers) await visit(l);
  }
  const w = new Writer(p, o, images, outlines);
  const picked = o.ids?.map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n) ?? null;
  const r = picked?.length ? inflateRect(selectionBounds(p.doc, picked, true), 1) : exportRegion(p, o.artboard);
  const body = (picked?.length ? picked : p.doc.layers).map((l) => w.node(l)).join('');
  let meta = '';
  if (o.manifest) {
    const bytes = new TextEncoder().encode(JSON.stringify(o.manifest(src)));
    let bin = '';
    for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    meta = `<metadata id="formpath-data">${btoa(bin)}</metadata>`;
    const loose = [...images.keys()].filter((k) => !w.emitted.has(k));
    if (loose.length) meta += `<g display="none">${loose.map((k) => `<image data-formpath-src="${esc(k)}" width="1" height="1" href="${images.get(k)}"/>`).join('')}</g>`;
  }
  const bg = typeof o.artboard === 'number' ? p.doc.artboards[o.artboard]?.bg : null;
  const bgRect = bg ? `<rect x="${num(r.x)}" y="${num(r.y)}" width="${num(r.w)}" height="${num(r.h)}" fill="${hex(bg)}"/>` : '';
  const unit = o.sized && p.doc.units !== 'px' ? p.doc.units : '';
  const size = (v: number): string => (unit ? `${num(v / UNIT_PT[p.doc.units], 4)}${unit}` : num(v));
  return `<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" version="1.1" width="${size(r.w)}" height="${size(r.h)}" viewBox="${num(r.x)} ${num(r.y)} ${num(r.w)} ${num(r.h)}">\n<title>${esc(p.doc.title || p.name)}</title>${meta}${w.defsXml()}${bgRect}${body}\n</svg>\n`;
}

type Style = Record<string, string>;
const INHERITED = new Set(['fill', 'stroke', 'stroke-width', 'stroke-linecap', 'stroke-linejoin', 'stroke-miterlimit', 'stroke-dasharray', 'stroke-dashoffset', 'fill-rule', 'fill-opacity', 'stroke-opacity', 'font-family', 'font-size', 'font-weight', 'font-style', 'text-anchor', 'visibility', 'clip-rule', 'letter-spacing', 'word-spacing', 'font-variant', 'text-transform', 'marker-start', 'marker-mid', 'marker-end']);
const OWN_ONLY = new Set(['opacity', 'display', 'mix-blend-mode', 'clip-path', 'mask', 'filter', 'baseline-shift', 'text-decoration', 'text-decoration-line', 'marker']);

function parseTransform(s: string | null): Mat {
  let m: Mat = [1, 0, 0, 1, 0, 0];
  if (!s) return m;
  const re = /(matrix|translate|scale|rotate|skewX|skewY)\s*\(([^)]*)\)/g;
  let k: RegExpExecArray | null;
  while ((k = re.exec(s))) {
    const a = k[2].split(/[\s,]+/).filter(Boolean).map(Number);
    let t: Mat = [1, 0, 0, 1, 0, 0];
    switch (k[1]) {
      case 'matrix': t = [a[0], a[1], a[2], a[3], a[4], a[5]]; break;
      case 'translate': t = [1, 0, 0, 1, a[0] ?? 0, a[1] ?? 0]; break;
      case 'scale': t = [a[0], 0, 0, a[1] ?? a[0], 0, 0]; break;
      case 'rotate': { const r = ((a[0] ?? 0) * Math.PI) / 180, c = Math.cos(r), sn = Math.sin(r), cx = a[1] ?? 0, cy = a[2] ?? 0; t = mul(mul([1, 0, 0, 1, cx, cy], [c, sn, -sn, c, 0, 0]), [1, 0, 0, 1, -cx, -cy]); break; }
      case 'skewX': t = [1, 0, Math.tan(((a[0] ?? 0) * Math.PI) / 180), 1, 0, 0]; break;
      case 'skewY': t = [1, Math.tan(((a[0] ?? 0) * Math.PI) / 180), 0, 1, 0, 0]; break;
    }
    m = mul(m, t);
  }
  return m;
}

const len = (v: string | undefined, d = 0): number => { if (!v) return d; const n = parseFloat(v); if (!Number.isFinite(n)) return d; if (/mm$/.test(v)) return (n * 72) / 25.4; if (/cm$/.test(v)) return (n * 72) / 2.54; if (/in$/.test(v)) return n * 72; if (/pt$/.test(v)) return n; if (/pc$/.test(v)) return n * 12; return n; };

function alphaOf(v: string | undefined): number {
  if (!v) return 1;
  const s = v.trim().toLowerCase();
  let a = NaN, m = /^#([0-9a-f]{4}|[0-9a-f]{8})$/.exec(s);
  if (m) a = (m[1].length === 4 ? parseInt(m[1][3] + m[1][3], 16) : parseInt(m[1].slice(6), 16)) / 255;
  else { m = /^(?:rgb|hsl)a?\([^)]*?(?:,|\/)\s*([\d.]+)(%?)\s*\)$/.exec(s); if (m) a = parseFloat(m[1]) / (m[2] ? 100 : 1); }
  return Number.isFinite(a) ? Math.max(0, Math.min(1, a)) : 1;
}

export interface SvgImport { doc: Doc; assets: Map<string, Blob>; native: boolean; title: string; leftOut: string[] }

export function dataUrlToBlob(u: string): Blob | null {
  const m = /^data:([^;,]+)?(;base64)?,(.*)$/s.exec(u);
  if (!m) return null;
  const mime = m[1] ?? 'application/octet-stream';
  try {
    if (m[2]) { const bin = atob(m[3]); const a = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) a[i] = bin.charCodeAt(i); return new Blob([a], { type: mime }); }
    return new Blob([decodeURIComponent(m[3])], { type: mime });
  } catch { return null; }
}

/** A gradient that mirrors or repeats, with its turns written out as stops as far as the box `b` reaches. */
function spreadOver(g: Gradient, spread: string | null, b: Rect): Gradient {
  const q = g.geom, radial = g.kind === 'radial';
  if (!q || (spread !== 'reflect' && spread !== 'repeat')) return g;
  const dx = q.x2 - q.x1, dy = q.y2 - q.y1, r2 = dx * dx + dy * dy;
  if (r2 < 1e-9 || isEmptyRect(b)) return g;
  const at = [[b.x, b.y], [b.x + b.w, b.y], [b.x, b.y + b.h], [b.x + b.w, b.y + b.h]].map(([x, y]) => (radial ? Math.hypot(x - q.x1, y - q.y1) / Math.sqrt(r2) : ((x - q.x1) * dx + (y - q.y1) * dy) / r2));
  const lo = radial ? 0 : Math.floor(Math.min(...at) + 1e-6), n = Math.min(256, Math.ceil(Math.max(...at) - 1e-6) - lo);
  if (n < 1 || (n === 1 && lo === 0)) return g;
  const s = [...g.stops].sort((a, c) => a.offset - c.offset), first = s[0], last = s[s.length - 1];
  const turn = [...(first.offset > 0 ? [{ ...first, offset: 0 }] : []), ...s, ...(last.offset < 1 ? [{ ...last, offset: 1 }] : [])];
  const stops = Array.from({ length: n }, (_, i) => {
    const back = spread === 'reflect' && Math.abs(lo + i) % 2 === 1;
    return (back ? [...turn].reverse() : turn).map((p) => ({ ...p, offset: (i + (back ? 1 - p.offset : p.offset)) / n }));
  }).flat().filter((p, i, all) => !i || p.offset !== all[i - 1].offset || p.color !== all[i - 1].color || p.opacity !== all[i - 1].opacity);
  return { ...g, stops, geom: { x1: q.x1 + dx * lo, y1: q.y1 + dy * lo, x2: q.x1 + dx * (lo + n), y2: q.y1 + dy * (lo + n) } };
}

export async function importSvg(text: string, name = 'Untitled'): Promise<SvgImport> { return readSvg(text, name); }

/** Reads an SVG as a document. Throws on text that is not an SVG; `leftOut` says in English what could not be kept. */
export function readSvg(text: string, name = 'Untitled'): SvgImport {
  const dom = new DOMParser().parseFromString(text, 'image/svg+xml');
  const svg = dom.documentElement;
  if (!svg || svg.nodeName.toLowerCase() !== 'svg' || dom.querySelector('parsererror')) throw new Error('This file is not a readable SVG.');
  const meta = svg.querySelector('metadata#formpath-data');
  const imgAssets = new Map<string, Blob>();
  for (const im of Array.from(svg.querySelectorAll('image[data-formpath-src]'))) { const key = im.getAttribute('data-formpath-src') ?? '', href = im.getAttribute('href') ?? im.getAttribute('xlink:href') ?? ''; const b = dataUrlToBlob(href); if (key && b) imgAssets.set(key, b); }
  if (meta?.textContent) {
    try {
      const bin = atob(meta.textContent.trim()), bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const manifest = JSON.parse(new TextDecoder().decode(bytes)) as Record<string, unknown>;
      return { doc: docFromManifest(manifest), assets: imgAssets, native: true, title: name, leftOut: [] };
    } catch { }
  }
  const vb = (svg.getAttribute('viewBox') ?? '').split(/[\s,]+/).map(Number);
  const dim = (s: string | null, d: number): number => (s && !/(%|em|ex)\s*$/.test(s) ? len(s, d) : d);
  const W = dim(svg.getAttribute('width'), vb[2] || 612), H = dim(svg.getAttribute('height'), vb[3] || 792);
  let root: Mat = [1, 0, 0, 1, 0, 0];
  if (vb.length === 4 && vb.every(Number.isFinite) && vb[2] > 0 && vb[3] > 0) root = [W / vb[2], 0, 0, H / vb[3], (-vb[0] * W) / vb[2], (-vb[1] * H) / vb[3]];
  const doc = newDoc(W, H, { title: name });
  const assets = new Map<string, Blob>();
  const ids = new Map<string, Element>();
  for (const e of Array.from(svg.querySelectorAll('[id]'))) ids.set(e.getAttribute('id') ?? '', e);
  const cssRules = new Map<string, Style>();
  for (const st of Array.from(svg.querySelectorAll('style'))) {
    const re = /([^{}]+)\{([^}]*)\}/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(st.textContent ?? ''))) for (const sel of m[1].split(',')) { const k = sel.trim(); if (/^\.[\w-]+$/.test(k)) cssRules.set(k.slice(1), { ...(cssRules.get(k.slice(1)) ?? {}), ...styleOf(m[2]) }); }
  }
  function styleOf(s: string): Style { const o: Style = {}; for (const part of s.split(';')) { const i = part.indexOf(':'); if (i > 0) o[part.slice(0, i).trim()] = part.slice(i + 1).trim(); } return o; }
  const own = (e: Element): Style => {
    const s: Style = {};
    for (const a of Array.from(e.attributes)) if (INHERITED.has(a.name) || OWN_ONLY.has(a.name)) s[a.name] = a.value;
    for (const c of (e.getAttribute('class') ?? '').split(/\s+/)) if (c && cssRules.has(c)) Object.assign(s, cssRules.get(c));
    Object.assign(s, styleOf(e.getAttribute('style') ?? ''));
    if (s.marker) { for (const k of ['marker-start', 'marker-mid', 'marker-end']) if (s[k] === undefined) s[k] = s.marker; }
    return s;
  };
  const styleAt = (e: Element): Style => {
    const chain: Element[] = [];
    for (let x: Element | null = e; x; x = x.parentElement) chain.unshift(x);
    let st: Style = {};
    for (const c of chain) st = { ...Object.fromEntries(Object.entries(st).filter(([k]) => INHERITED.has(k))), ...own(c) };
    return st;
  };
  const leftOut = new Set<string>(), patterns = new Map<string, PatternDef>(), patStack: Element[] = [];
  let paintCtx: { fill?: string; stroke?: string } = {};
  const gradPaint = (ref: string, bboxOf: () => Rect, m: Mat, uboxOf?: () => Rect | null): Paint | null => {
    const first = ids.get(ref);
    if (!first) return null;
    const chain: Element[] = [first];
    let el0: Element = first;
    while (true) { const h: string = (el0.getAttribute('href') ?? el0.getAttribute('xlink:href') ?? '').replace(/^#/, ''); const nx: Element | null = h ? ids.get(h) ?? null : null; if (!nx || chain.includes(nx)) break; chain.push(nx); el0 = nx; }
    const attr = (k: string): string | null => { for (const c of chain) { const v = c.getAttribute(k); if (v !== null) return v; } return null; };
    const stopsEl = chain.map((c) => Array.from(c.querySelectorAll('stop'))).find((s) => s.length) ?? [];
    const stops = stopsEl.map((s) => { const st = { ...styleOf(s.getAttribute('style') ?? '') }; const off = s.getAttribute('offset') ?? '0'; const c = parseColor(st['stop-color'] ?? s.getAttribute('stop-color') ?? '#000') ?? { kind: 'rgb' as const, r: 0, g: 0, b: 0 }; return stop(off.endsWith('%') ? parseFloat(off) / 100 : parseFloat(off) || 0, c, parseFloat(st['stop-opacity'] ?? s.getAttribute('stop-opacity') ?? '1') * alphaOf(st['stop-color'] ?? s.getAttribute('stop-color') ?? undefined)); });
    if (stops.length < 2) return stops[0] ? solid(stops[0].color) : null;
    const user = attr('gradientUnits') === 'userSpaceOnUse', gt = parseTransform(attr('gradientTransform'));
    const b = bboxOf(), ub = user ? null : uboxOf?.() ?? null;
    const fr = (s: string | null, d: number): number => (s === null ? d : s.endsWith('%') ? parseFloat(s) / 100 : parseFloat(s));
    const unit = (q: { x: number; y: number }): { x: number; y: number } => (ub ? apply(m, ub.x + q.x * ub.w, ub.y + q.y * ub.h) : { x: b.x + q.x * b.w, y: b.y + q.y * b.h });
    const P = (x: string | null, y: string | null, dx: number, dy: number): { x: number; y: number } => {
      const fx = x === null ? dx : x.endsWith('%') ? parseFloat(x) / 100 : parseFloat(x), fy = y === null ? dy : y.endsWith('%') ? parseFloat(y) / 100 : parseFloat(y);
      const q = apply(gt, fx, fy);
      return user ? apply(m, q.x, q.y) : unit(q);
    };
    if (chain[0].nodeName === 'radialGradient') {
      const c = P(attr('cx'), attr('cy'), 0.5, 0.5), rr = attr('r'), rv = rr === null ? 0.5 : rr.endsWith('%') ? parseFloat(rr) / 100 : parseFloat(rr);
      const edge = user ? (() => { const q = apply(gt, parseFloat(attr('cx') ?? '0') + rv, parseFloat(attr('cy') ?? '0')); return apply(m, q.x, q.y); })() : ub ? P(String(fr(attr('cx'), 0.5) + rv), String(fr(attr('cy'), 0.5)), 0, 0) : { x: c.x + rv * b.w, y: c.y };
      const g = radialGradient(stops);
      return { type: 'gradient', gradient: spreadOver({ ...g, geom: { x1: c.x, y1: c.y, x2: edge.x, y2: edge.y } }, attr('spreadMethod'), b) };
    }
    const a = P(attr('x1'), attr('y1'), 0, 0), z = P(attr('x2'), attr('y2'), 1, 0);
    const g = linearGradient(stops);
    return { type: 'gradient', gradient: spreadOver({ ...g, geom: { x1: a.x, y1: a.y, x2: z.x, y2: z.y } }, attr('spreadMethod'), b) };
  };
  const paintOf = (v0: string | undefined, m: Mat, bbox: () => Rect, ubox?: () => Rect | null): Paint | null => {
    let v = v0;
    if (v === 'context-fill') v = paintCtx.fill;
    else if (v === 'context-stroke') v = paintCtx.stroke;
    if (v === undefined) return null;
    if (v === 'none' || v === 'transparent') return NONE;
    const u = /url\(\s*['"]?#([^'")]+)['"]?\s*\)/.exec(v);
    if (u) {
      const pe = ids.get(u[1]);
      if (pe && pe.nodeName.toLowerCase() === 'pattern') return patternPaint(refCtx, pe, m, ubox ? ubox() : null, 0) ?? NONE;
      const g = gradPaint(u[1], bbox, m, ubox);
      if (g) return g;
      const fb = v.replace(u[0], '').trim();
      const fc = fb && fb !== 'none' ? parseColor(fb === 'currentColor' ? '#000' : fb) : null;
      return fc ? solid(fc) : NONE;
    }
    const c = parseColor(v === 'currentColor' ? '#000' : v);
    return c ? solid(c) : NONE;
  };
  const shapeD = (e: Element): PathData | null => {
    const n = e.nodeName.toLowerCase(), A = (k: string): number => len(e.getAttribute(k) ?? undefined, 0);
    switch (n) {
      case 'path': { const d = e.getAttribute('d'); return d ? parseSvgD(d) : null; }
      case 'rect': { const w = A('width'), h = A('height'); if (w <= 0 || h <= 0) return null; let rx = A('rx'), ry = A('ry'); if (!e.hasAttribute('rx')) rx = ry; if (!e.hasAttribute('ry')) ry = rx; const r = Math.min(rx, w / 2, h / 2); return rectPath(A('x'), A('y'), w, h, [r, r, r, r]); }
      case 'circle': { const r = A('r'); return r > 0 ? ellipsePath(A('cx') - r, A('cy') - r, 2 * r, 2 * r) : null; }
      case 'ellipse': { const rx = A('rx'), ry = A('ry'); return rx > 0 && ry > 0 ? ellipsePath(A('cx') - rx, A('cy') - ry, 2 * rx, 2 * ry) : null; }
      case 'line': return linePath(A('x1'), A('y1'), A('x2'), A('y2'));
      case 'polyline': case 'polygon': { const v = (e.getAttribute('points') ?? '').trim().split(/[\s,]+/).map(Number); const pts = []; for (let i = 0; i + 1 < v.length; i += 2) pts.push({ x: v[i], y: v[i + 1] }); return pts.length > 1 ? polyToPath(pts, n === 'polygon') : null; }
    }
    return null;
  };
  let imgN = 0, visited = 0;
  const walkNode = (e: Element, inherited: Style, m0: Mat, out: VNode[], depth: number): void => {
    if (depth > 64) return;
    if (++visited > 200000) { leftOut.add('The drawing expands to more than 200,000 elements; the rest was left out.'); return; }
    const tag = e.nodeName.toLowerCase();
    if (['defs', 'style', 'metadata', 'title', 'desc', 'clippath', 'mask', 'lineargradient', 'radialgradient', 'pattern', 'symbol', 'marker', 'filter', 'script'].includes(tag)) return;
    const st = { ...Object.fromEntries(Object.entries(inherited).filter(([k]) => INHERITED.has(k))), ...own(e) };
    if (st.display === 'none' || st.visibility === 'hidden') return;
    const m = mul(m0, parseTransform(e.getAttribute('transform')));
    const opacity = st.opacity !== undefined ? Math.max(0, Math.min(1, parseFloat(st.opacity))) : 1;
    const blend = (BLEND_MODES.find((b) => b.css === st['mix-blend-mode'])?.id ?? 'normal');
    const label = e.getAttribute('data-name') ?? e.getAttribute('inkscape:label') ?? e.getAttribute('id') ?? undefined;
    if (tag === 'g' || tag === 'svg' || tag === 'a' || tag === 'switch') {
      const hint = e.getAttribute('data-formpath-textpath');
      if (hint) { const tn = textFromHint(hint, m, opacity, blend, label); if (tn) { out.push(tn); return; } }
      const kids: VNode[] = [];
      for (const c of Array.from(e.children)) walk(c, st, tag === 'svg' && e !== svg ? vbMat(e, e.getAttribute('width'), e.getAttribute('height'), mul(m, [1, 0, 0, 1, len(e.getAttribute('x') ?? undefined), len(e.getAttribute('y') ?? undefined)])) : m, kids, depth + 1);
      if (!kids.length) return;
      out.push({ id: newId('g'), kind: 'group', clip: false, children: kids, opacity, blend, ap: { items: [], effects: [] }, ...(label ? { name: label } : {}) });
      return;
    }
    if (tag === 'use') {
      const ref = ids.get((e.getAttribute('href') ?? e.getAttribute('xlink:href') ?? '').replace(/^#/, ''));
      if (!ref) return;
      if (ref.contains(e) || patStack.includes(ref)) { leftOut.add('A use element that refers to itself was left out.'); return; }
      const um = mul(m, [1, 0, 0, 1, len(e.getAttribute('x') ?? undefined), len(e.getAttribute('y') ?? undefined)]);
      const kids: VNode[] = [];
      patStack.push(ref);
      try {
        if (ref.nodeName.toLowerCase() === 'symbol') { const sm = vbMat(ref, e.getAttribute('width') ?? ref.getAttribute('width'), e.getAttribute('height') ?? ref.getAttribute('height'), um); for (const c of Array.from(ref.children)) walk(c, st, sm, kids, depth + 1); }
        else walk(ref, st, um, kids, depth + 1);
      } finally { patStack.pop(); }
      if (kids.length && (opacity < 1 || blend !== 'normal')) out.push({ id: newId('g'), kind: 'group', clip: false, children: kids, opacity, blend, ap: { items: [], effects: [] } });
      else out.push(...kids);
      return;
    }
    if (tag === 'image') {
      const href = e.getAttribute('href') ?? e.getAttribute('xlink:href') ?? '', blob = dataUrlToBlob(href);
      if (!blob) { if (href) leftOut.add('A picture the file only links to was left out.'); return; }
      const w = len(e.getAttribute('width') ?? undefined, 100), h = len(e.getAttribute('height') ?? undefined, 100), ext = (blob.type.split('/')[1] ?? 'png').replace('jpeg', 'jpg').replace(/[^a-z0-9]/g, '');
      const key = `svg-img-${Date.now().toString(36)}-${imgN++}.${ext}`;
      assets.set(key, blob);
      doc.images[key] = { mime: blob.type || 'image/png', w: Math.round(w), h: Math.round(h) };
      out.push({ id: newId('im'), kind: 'image', src: key, w: Math.round(w), h: Math.round(h), xf: mul(m, [w / Math.round(w), 0, 0, h / Math.round(h), len(e.getAttribute('x') ?? undefined), len(e.getAttribute('y') ?? undefined)]), opacity, blend, ap: { items: [], effects: [] } });
      return;
    }
    if (tag === 'text') {
      const env: TextEnv = { own, inherited: INHERITED, paint: (v, bb) => paintOf(v, m, bb), len };
      const nm = label && !/^(text|tspan)\d*$/i.test(label) ? label : undefined;
      const tps = Array.from(e.children).filter((c) => c.nodeName.toLowerCase().replace(/^.*:/, '') === 'textpath');
      if (!tps.length) { out.push(...importText(e, st, m, env, opacity, blend, nm)); return; }
      for (const tp of tps) {
        const target = ids.get((tp.getAttribute('href') ?? tp.getAttribute('xlink:href') ?? '').replace(/^#/, ''));
        const pd = target ? shapeD(target) : null;
        if (!target || !pd) { leftOut.add('Text on a path whose path could not be found was left out.'); continue; }
        const so = (target.getAttribute('transform') ? parseTransform(target.getAttribute('transform')) : [1, 0, 0, 1, 0, 0]) as Mat;
        const so2 = own(tp), tst = { ...Object.fromEntries(Object.entries(st).filter(([k]) => INHERITED.has(k))), ...so2 };
        const so3 = tp.getAttribute('startOffset') ?? '0';
        out.push(...importText(tp, tst, m, env, opacity, blend, nm, { d: transformPath(pd, mul(m, so)), offset: so3.trim().endsWith('%') ? parseFloat(so3) / 100 : len(so3), pct: so3.trim().endsWith('%') }));
        if (tp.getAttribute('side') === 'right') leftOut.add('Text on the right side of a path is drawn on the left side.');
      }
      return;
    }
    const da = e.getAttribute('data-arrows');
    if (da && tag === 'path') {
      const a = da.trim().split(/\s+/), prev = out[out.length - 1];
      if (prev && prev.kind === 'path' && ARROWHEADS.includes(a[0]) && ARROWHEADS.includes(a[1]) && prev.ap.items.some((i) => i.kind === 'stroke')) {
        const at = prev.ap.items.map((i) => (i.kind === 'stroke' ? { ...i, startArrow: a[0], endArrow: a[1], arrowScale: [Number(a[2]) || 100, Number(a[3]) || 100] as [number, number], arrowAlign: a[4] === 'tip' ? 'tip' as const : 'extend' as const } : i));
        out[out.length - 1] = { ...prev, ap: { ...prev.ap, items: at } };
        return;
      }
    }
    const d0 = shapeD(e);
    if (!d0 || !d0.length) return;
    const d = transformPath(d0, m);
    const bbox = (): Rect => { let r = emptyRect(); for (const sp of d) for (const a of sp.pts) r = unionRect(r, { x: a.x, y: a.y, w: 0, h: 0 }); return r; };
    const ubox = (): Rect | null => { const r = pathBounds(d0); return isEmptyRect(r) ? null : r; };
    const fillP = paintOf(st.fill ?? '#000', m, bbox, ubox) ?? solid({ kind: 'rgb', r: 0, g: 0, b: 0 });
    const strokeP = paintOf(st.stroke ?? 'none', m, bbox, ubox) ?? NONE;
    const scale = Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])) || 1;
    const items: VNode['ap']['items'] = [];
    if (fillP.type !== 'none' && !(tag === 'line' || tag === 'polyline' && st.fill === undefined)) items.push(fill(fillP, (st['fill-opacity'] ? parseFloat(st['fill-opacity']) : 1) * alphaOf(st.fill)));
    if (strokeP.type !== 'none') {
      const dash = st['stroke-dasharray'] && st['stroke-dasharray'] !== 'none' ? st['stroke-dasharray'].split(/[\s,]+/).map((v) => len(v) * scale).filter((v) => Number.isFinite(v)) : [];
      items.push(stroke(strokeP, len(st['stroke-width'], 1) * scale, { cap: st['stroke-linecap'] === 'round' ? 'round' : st['stroke-linecap'] === 'square' ? 'square' : 'butt', join: st['stroke-linejoin'] === 'round' ? 'round' : st['stroke-linejoin'] === 'bevel' ? 'bevel' : 'miter', miter: parseFloat(st['stroke-miterlimit'] ?? '4') || 4, dash, opacity: (st['stroke-opacity'] ? parseFloat(st['stroke-opacity']) : 1) * alphaOf(st.stroke) }));
    }
    let mk: MarkerOut | null = null;
    if ((st['marker-start'] || st['marker-mid'] || st['marker-end']) && ['path', 'line', 'polyline', 'polygon'].includes(tag)) {
      mk = markers(refCtx, { tag, d: d0, st, m, strokeWidth: len(st['stroke-width'], 1), fillValue: st.fill, strokeValue: st.stroke, strokeHex: strokeP.type === 'color' ? hex(strokeP.color) : null, hasStroke: strokeP.type !== 'none' }, depth);
      if (mk.start || mk.end) {
        const si = items.findIndex((i) => i.kind === 'stroke'), it = items[si];
        if (it && it.kind === 'stroke') items[si] = { ...it, startArrow: mk.start?.kind ?? it.startArrow, endArrow: mk.end?.kind ?? it.endArrow, arrowScale: [mk.start?.pct ?? it.arrowScale[0], mk.end?.pct ?? it.arrowScale[1]], arrowAlign: 'tip' };
      }
    }
    const nm = label && !/^(path|rect|circle)\d*$/i.test(label) ? label : undefined;
    const node: PathNode = { id: newId('p'), kind: 'path', d, rule: st['fill-rule'] === 'evenodd' ? 'evenodd' : 'nonzero', opacity, blend, ap: { items, effects: [] }, ...(nm ? { name: nm } : {}) };
    const key = tag === 'path' && e.getAttribute('d') ? `${e.getAttribute('d')}|${m.join(',')}` : '';
    const prev = out[out.length - 1];
    const plain = (n: VNode): boolean => n.opacity === 1 && n.blend === 'normal' && !n.mask && !n.name && !n.ap.effects.length && n.ap.items.every((i) => !i.effects.length);
    if (key && !mk?.art.length && prev && prev.kind === 'path' && rawD.get(prev) === key && prev.rule === node.rule && plain(prev) && plain(node) && prev.ap.items.every((a) => items.every((b) => a.kind !== b.kind))) {
      const merged: PathNode = { ...prev, ap: { ...prev.ap, items: [...prev.ap.items, ...items] } };
      rawD.set(merged, key);
      out[out.length - 1] = merged;
      return;
    }
    if (key) rawD.set(node, key);
    out.push(node);
    if (mk?.art.length) out.push(...mk.art);
  };
  const rawD = new WeakMap<VNode, string>();
  const vbMat = (el: Element, w: string | null, h: string | null, m: Mat): Mat => {
    const v = (el.getAttribute('viewBox') ?? '').trim().split(/[\s,]+/).map(Number);
    if (v.length !== 4 || !v.every(Number.isFinite) || !(v[2] > 0 && v[3] > 0)) return m;
    const L = (s: string | null, d: number): number => (s && !s.trim().endsWith('%') ? len(s, d) : d);
    return mul(m, fitViewBox(v, L(w, v[2]), L(h, v[3]), el.getAttribute('preserveAspectRatio')));
  };
  const refCtx: RefCtx = {
    doc, ids, own, styleAt, shapeD, parseTransform, len, patterns, stack: patStack,
    walk: (el, inh, m0, o, dp) => walk(el, inh, m0, o, dp),
    note: (s) => { leftOut.add(s); },
    setContext: (f, s) => { paintCtx = { fill: f, stroke: s }; },
  };
  const walk = (e: Element, inherited: Style, m0: Mat, out: VNode[], depth: number): void => {
    const so = own(e), cref = refId(so['clip-path']), mref = refId(so.mask), fl = so.filter && so.filter !== 'none' ? so.filter : null;
    if (!cref && !mref && !fl) { walkNode(e, inherited, m0, out, depth); return; }
    const m = mul(m0, parseTransform(e.getAttribute('transform'))), tmp: VNode[] = [];
    walkNode(e, inherited, m0, tmp, depth);
    if (!tmp.length) return;
    const box = (): Rect | null => userBox(refCtx, tmp, m);
    const clipNode = cref ? clipOf(refCtx, cref, m, box) : null;
    const mask = mref ? maskOf(refCtx, mref, m, tmp, depth) : null;
    let fx: Effect[] | null = null;
    if (fl) {
      const sc: FilterScale = { k: Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])) || 1, lin: [m[0], m[1], m[2], m[3]] };
      const fid = refId(fl);
      if (fid) {
        const chain = filterChain(ids.get(fid), ids);
        fx = chain.length ? filterEffects(chain, sc) : null;
        if (!fx) leftOut.add(chain.length ? `Filter "${fid}" uses ${filterPrimitives(chain).filter((n) => !/^fe(GaussianBlur|Offset|Flood|Composite|Merge|MergeNode|DropShadow)$/.test(n)).join(', ') || 'a combination of effects'} that formpath cannot match, so it was left out.` : `Filter "${fid}" was not found and was left out.`);
      } else {
        fx = cssFilterEffects(fl, sc);
        if (!fx) leftOut.add(`The CSS filter "${fl}" was left out.`);
      }
    }
    if (!clipNode && !mask && !fx) { out.push(...tmp); return; }
    if (cref && !clipNode) leftOut.add(`Clip path "${cref}" could not be read and was left out.`);
    const one = tmp.length === 1 ? tmp[0] : null;
    if (clipNode) {
      const g: GroupNode = one && one.kind === 'group' && !one.clip && !one.mask && !one.ap.effects.length && (e.nodeName.toLowerCase() === 'g') ? { ...one, clip: true, children: [...one.children, clipNode] } : { id: newId('g'), kind: 'group', clip: true, children: [...tmp, clipNode], opacity: 1, blend: 'normal', ap: { items: [], effects: [] } };
      out.push({ ...g, ...(mask ? { mask } : {}), ap: { ...g.ap, effects: fx ?? g.ap.effects } });
      return;
    }
    let solo: VNode | null = null;
    if (one && one.kind === 'group' && !one.clip && !one.mask && !one.ap.effects.length && one.blend === 'normal' && one.children.length === 1 && e.parentElement !== svg) {
      const ch = one.children[0];
      if ((ch.kind === 'path' || ch.kind === 'text' || ch.kind === 'image') && ch.blend === 'normal' && !ch.mask) solo = { ...ch, opacity: ch.opacity * one.opacity, ...(one.name && !ch.name ? { name: one.name } : {}) } as VNode;
    } else if (one && one.kind !== 'group' && one.kind !== 'layer') solo = one;
    if (solo && !(mask && solo.mask) && !(fx && solo.ap.effects.length)) { out.push({ ...solo, ...(mask ? { mask } : {}), ap: { ...solo.ap, effects: fx ?? solo.ap.effects } } as VNode); return; }
    out.push({ id: newId('g'), kind: 'group', clip: false, children: tmp, opacity: 1, blend: 'normal', ap: { items: [], effects: fx ?? [] }, ...(mask ? { mask } : {}) });
  };
  const top: VNode[] = [];
  for (const c of Array.from(svg.children)) walk(c, {}, root, top, 0);
  const groups = top.filter((n) => n.kind === 'group');
  const layers: LayerNode[] = [];
  const bare = (g: VNode): boolean => g.kind === 'group' && !g.clip && g.opacity === 1 && g.blend === 'normal' && !g.mask && !g.ap.effects.length;
  if (groups.length >= 1 && groups.length === top.length && groups.every((g) => g.name && (groups.length > 1 || bare(g)))) {
    groups.forEach((g, i) => { const l = { ...doc.layers[0], id: newId('l'), name: g.name ?? `Layer ${i + 1}`, children: g.kind === 'group' && bare(g) ? g.children : [g], color: ['#4f80ff', '#ff4f4f', '#4fbf4f', '#4f4fff', '#ffd400'][i % 5] }; layers.push(l); });
  } else layers.push({ ...doc.layers[0], name: 'Layer 1', children: top });
  doc.layers = layers;
  return { doc, assets, native: false, title: name, leftOut: [...leftOut] };
}
