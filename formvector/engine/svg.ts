import { geomBounds, selectionBounds, visualBounds } from './bounds';
import { childrenOf, clipParts } from './doc';
import { effectPath, strokeOutline } from './effects';
import { emptyRect, inflate, mul, toSvgD, transformPath, unionRect } from './geometry';
import { glyphBox, glyphMat, glyphOutline, glyphShape, layoutText, weightOf, type Glyph } from './text';
import { lowerDoc } from './kinds';
import { liveChildren } from './live';
import { drawsOwn, ownArt } from './own-paint';
import { meshQuads, meshRim, strayPatches } from './mesh';
import { cssColor, gradientAt, perceptualStops, resolvePaint } from './paint';
import { latticeCopies, patternLattice } from './pattern';
import { gradientGeom } from './render';
import { instanceArt } from './symbolism';
import { BLEND_MODES, type AppearanceItem, type CharStyle, type Doc, type Mat, type MeshNode, type Paint, type PathData, type Rect, type StrokeItem, type TextNode, type VNode } from './types';

export interface DocSvgOptions { width: number; height: number; viewBox?: Rect; precision?: number; guides?: boolean; background?: string | null }

const esc = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const num = (v: number, p: number): string => String(Math.round(v * 10 ** p) / 10 ** p);
const mat = (m: Mat, p: number): string => `matrix(${m.map((v) => num(v, p)).join(' ')})`;

class Writer {
  defs: string[] = [];
  private n = 0;
  constructor(readonly doc: Doc, readonly p: number) {}
  id(prefix: string): string { this.n += 1; return `${prefix}${this.n}`; }

  paint(raw: Paint, b: Rect): { value: string; alpha: number } | null {
    const pt = resolvePaint(this.doc, raw);
    if (pt.type === 'none') return null;
    if (pt.type === 'color') return { value: cssColor(pt.color), alpha: 1 };
    if (pt.type === 'pattern') {
      const def = this.doc.patterns.find((x) => x.id === pt.pattern);
      if (!def) return null;
      const id = this.id('pt'), t = def.tile, l = patternLattice(def), art = this.node(def.art), plain = l.cells.length === 1 && !def.hs && !def.vs;
      const tiles = plain ? art : latticeCopies(def, 1).map((c) => `<g transform="translate(${num(c.x, this.p)} ${num(c.y, this.p)})">${art}</g>`).join('');
      this.defs.push(`<pattern id="${id}" patternUnits="userSpaceOnUse" x="${num(t.x, this.p)}" y="${num(t.y, this.p)}" width="${num(l.w, this.p)}" height="${num(l.h, this.p)}" viewBox="${num(t.x, this.p)} ${num(t.y, this.p)} ${num(l.w, this.p)} ${num(l.h, this.p)}" patternTransform="${mat(pt.xf, this.p)}">${tiles}</pattern>`);
      return { value: `url(#${id})`, alpha: 1 };
    }
    const gr = pt.gradient, g = gradientGeom(gr, b), id = this.id('gr');
    const sorted = [...gr.stops].sort((x, y) => x.offset - y.offset), marks = (perceptualStops(gr) ?? sorted.flatMap((s, i) => {
      const next = sorted[i + 1], here = { t: s.offset, color: s.color, opacity: s.opacity };
      return next && Math.abs(s.mid - 0.5) > 0.01 ? [here, ...[1, 2, 3, 4, 5].map((k) => { const at = s.offset + ((next.offset - s.offset) * k) / 6, c = gradientAt(gr, at); return { t: at, color: c.color, opacity: c.opacity }; })] : [here];
    }));
    const stops = marks.map((s) => `<stop offset="${num(s.t, 4)}" stop-color="${cssColor(s.color)}"${s.opacity < 1 ? ` stop-opacity="${num(s.opacity, 3)}"` : ''}/>`).join('');
    if (gr.kind === 'radial') {
      const r = Math.hypot(g.x2 - g.x1, g.y2 - g.y1), squash = gr.aspect > 0 && Math.abs(gr.aspect - 1) > 1e-3 ? ` gradientTransform="matrix(1 0 0 ${num(gr.aspect, 4)} 0 ${num(g.y1 * (1 - gr.aspect), this.p)})"` : '';
      this.defs.push(`<radialGradient id="${id}" gradientUnits="userSpaceOnUse" cx="${num(g.x1, this.p)}" cy="${num(g.y1, this.p)}" r="${num(r, this.p)}"${g.fx !== undefined ? ` fx="${num(g.fx, this.p)}" fy="${num(g.fy ?? g.y1, this.p)}"` : ''}${squash}>${stops}</radialGradient>`);
    } else {
      this.defs.push(`<linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="${num(g.x1, this.p)}" y1="${num(g.y1, this.p)}" x2="${num(g.x2, this.p)}" y2="${num(g.y2, this.p)}">${stops}</linearGradient>`);
    }
    return { value: `url(#${id})`, alpha: 1 };
  }

  item(it: AppearanceItem, d: PathData, rule: string, b: Rect): string {
    if (!it.visible) return '';
    const ds = toSvgD(d, this.p);
    if (!ds) return '';
    const blend = it.blend !== 'normal' ? ` style="mix-blend-mode:${BLEND_MODES.find((m) => m.id === it.blend)?.css ?? 'normal'}"` : '';
    const op = it.opacity < 1 ? ` opacity="${num(it.opacity, 3)}"` : '';
    if (it.kind === 'fill') {
      const pt = this.paint(it.paint, b);
      return pt ? `<path d="${ds}" fill="${pt.value}" fill-rule="${rule}"${op}${blend}/>` : '';
    }
    return this.stroke(it, d, ds, rule, b, op + blend);
  }

  stroke(s: StrokeItem, d: PathData, ds: string, rule: string, b: Rect, extra: string): string {
    const pt = this.paint(s.paint, b);
    if (!pt || s.width <= 0) return '';
    if (s.profile && s.profile.length) return `<path d="${toSvgD(strokeOutline(d, s), this.p)}" fill="${pt.value}"${extra}/>`;
    const w = s.align === 'center' ? s.width : s.width * 2;
    const dash = s.dash.length ? ` stroke-dasharray="${s.dash.map((v) => num(v, this.p)).join(' ')}"${s.dashOffset ? ` stroke-dashoffset="${num(s.dashOffset, this.p)}"` : ''}` : '';
    const line = (more: string): string => `<path d="${ds}" fill="none" stroke="${pt.value}" stroke-width="${num(w, this.p)}" stroke-linecap="${s.cap}" stroke-linejoin="${s.join}"${s.join === 'miter' ? ` stroke-miterlimit="${num(s.miter, 3)}"` : ''}${dash}${more}/>`;
    if (s.align === 'center') return line(extra);
    if (s.align === 'inside') {
      const id = this.id('cl');
      this.defs.push(`<clipPath id="${id}"><path d="${ds}" clip-rule="${rule}"/></clipPath>`);
      return line(` clip-path="url(#${id})"${extra}`);
    }
    const id = this.id('mk'), pad = s.width * 2 + 2;
    this.defs.push(`<mask id="${id}" maskUnits="userSpaceOnUse" x="${num(b.x - pad, this.p)}" y="${num(b.y - pad, this.p)}" width="${num(b.w + pad * 2, this.p)}" height="${num(b.h + pad * 2, this.p)}"><rect x="${num(b.x - pad, this.p)}" y="${num(b.y - pad, this.p)}" width="${num(b.w + pad * 2, this.p)}" height="${num(b.h + pad * 2, this.p)}" fill="#fff"/><path d="${ds}" fill="#000" fill-rule="${rule}"/></mask>`);
    return line(` mask="url(#${id})"${extra}`);
  }

  shape(n: VNode, d: PathData, rule: string): string {
    const eff = effectPath(d, n.ap.effects), b = geomBounds(this.doc, n);
    return n.ap.items.map((it) => this.item(it, eff, rule, b)).join('');
  }

  wrap(n: VNode, body: string, clip?: string): string {
    if (!body) return '';
    const a: string[] = [];
    if (n.opacity < 1) a.push(`opacity="${num(n.opacity, 3)}"`);
    if (n.blend !== 'normal') a.push(`style="mix-blend-mode:${BLEND_MODES.find((m) => m.id === n.blend)?.css ?? 'normal'}"`);
    if (clip) a.push(`clip-path="url(#${clip})"`);
    if (n.name) a.push(`data-name="${esc(n.name)}"`);
    return a.length || n.kind === 'layer' || n.kind === 'group' ? `<g${a.length ? ` ${a.join(' ')}` : ''}>${body}</g>` : body;
  }

  clipId(n: VNode): string | undefined {
    const d = this.geometry(n);
    if (!d.length) return undefined;
    const id = this.id('cp');
    this.defs.push(`<clipPath id="${id}"><path d="${toSvgD(d, this.p)}"/></clipPath>`);
    return id;
  }

  geometry(n: VNode): PathData {
    if (n.kind === 'path') return n.d;
    if (n.kind === 'compound') return n.children.flatMap((c) => c.d);
    return (childrenOf(n) ?? []).flatMap((c) => this.geometry(c));
  }

  kids(nodes: VNode[]): string {
    const clips = (n: VNode): boolean => n.kind === 'layer' && !!n.clipBelow;
    if (!nodes.some(clips)) return nodes.map((c) => this.node(c)).join('');
    let out = '';
    for (let i = 0; i < nodes.length; i++) {
      const base = nodes[i];
      let j = i + 1;
      while (j < nodes.length && clips(nodes[j])) j++;
      const below = this.node(base), run = nodes.slice(i + 1, j).filter((k) => !k.hidden);
      out += below;
      i = j - 1;
      if (!run.length || !below) continue;
      const b = inflate(run.reduce((r, k) => unionRect(r, visualBounds(this.doc, k)), emptyRect()), 2), id = this.id('mk');
      this.defs.push(`<mask id="${id}" mask-type="alpha" maskUnits="userSpaceOnUse" x="${num(b.x, this.p)}" y="${num(b.y, this.p)}" width="${num(b.w, this.p)}" height="${num(b.h, this.p)}">${below}</mask>`);
      out += `<g mask="url(#${id})">${run.map((k) => this.node(k)).join('')}</g>`;
    }
    return out;
  }

  fillOf(raw: Paint, b: Rect): string { return this.paint(raw, b)?.value ?? 'none'; }

  text(n: TextNode): string {
    const lay = layoutText(n), b = selectionBounds(this.doc, [n]), p = this.p, tp = p + 2;
    const plain = n.xf[0] === 1 && n.xf[1] === 0 && n.xf[2] === 0 && n.xf[3] === 1 && !n.xf[4] && !n.xf[5];
    const xfAttr = plain ? '' : ` transform="${mat(n.xf, tp)}"`;
    const css = (st: CharStyle, feats: boolean): string => {
      const ft = feats ? st.features.filter((t) => /^[a-z0-9]{4}$/.test(t)) : [], ax = Object.entries(st.axes ?? {}).filter(([k, v]) => /^[A-Za-z0-9 ]{4}$/.test(k) && Number.isFinite(v));
      const rules = [ft.length ? `font-feature-settings:${ft.map((t) => `'${t}'`).join(',')}` : '', ax.length ? `font-variation-settings:${ax.map(([k, v]) => `'${k}' ${num(v, 3)}`).join(',')}` : ''].filter(Boolean);
      return rules.length ? ` style="${rules.join(';')}"` : '';
    };
    const face = (st: CharStyle): string => {
      const { weight, italic } = weightOf(st.style), ax = st.axes ?? {}, w = Number.isFinite(ax.wght) ? Math.round(ax.wght) : weight;
      const slant = Number.isFinite(ax.slnt) && ax.slnt ? ` font-style="oblique ${num(-ax.slnt, 3)}deg"` : italic || ax.ital ? ' font-style="italic"' : '';
      return `${w !== 400 ? ` font-weight="${w}"` : ''}${slant}${Number.isFinite(ax.wdth) && ax.wdth !== 100 ? ` font-stretch="${num(ax.wdth, 3)}%"` : ''}`;
    };
    const ink = (st: CharStyle): string => {
      const stroked = st.stroke.type !== 'none' && st.strokeWidth > 0;
      return ` fill="${this.fillOf(st.fill, b)}"${stroked ? ` stroke="${this.fillOf(st.stroke, b)}" stroke-width="${num(st.strokeWidth, 3)}" stroke-linejoin="round"` : ''}`;
    };
    const deco = (st: CharStyle): string => { const v = [st.underline ? 'underline' : '', st.strike ? 'line-through' : ''].filter(Boolean).join(' '); return v ? ` text-decoration="${v}"` : ''; };
    const outlineOnly = (g: Glyph): boolean => g.gid !== undefined && Object.keys(g.style.axes ?? {}).some((k) => !['wght', 'wdth', 'slnt', 'ital'].includes(k));
    const one = (g: Glyph): string => {
      const st = g.style, m = mul(glyphMat(g), [st.hscale / 100, 0, 0, st.vscale / 100, 0, 0]), parts: string[] = [];
      const shape = g.gid !== undefined ? glyphOutline(st, g.gid) : g.t || g.parts ? glyphShape(g) : null;
      if (shape && shape.length) parts.push(`<path d="${toSvgD(transformPath(shape, mul(m, [g.size, 0, 0, g.size, 0, 0])), p)}"${ink(st)}/>`);
      else parts.push(`<text transform="${mat(m, tp)}" font-family="${esc(st.font)}" font-size="${num(g.size, 3)}"${face(st)}${ink(st)}${g.up ? '' : deco(st)}${css(st, false)}>${esc(g.mir ?? g.ch)}</text>`);
      if (g.up && (st.underline || st.strike)) {
        const bx = glyphBox(g), t = Math.max(0.5, g.size * 0.06), gm = mat(glyphMat(g), tp), f = this.fillOf(st.fill, b);
        if (st.underline) parts.push(`<rect transform="${gm}" x="${num(bx.x + bx.w - t, p)}" y="${num(bx.y, p)}" width="${num(t, p)}" height="${num(bx.h, p)}" fill="${f}"/>`);
        if (st.strike) parts.push(`<rect transform="${gm}" x="${num(bx.x + bx.w / 2 - t / 2, p)}" y="${num(bx.y, p)}" width="${num(t, p)}" height="${num(bx.h, p)}" fill="${f}"/>`);
      }
      return parts.join('');
    };
    const glyphRuns = (gs: Glyph[], bidi: boolean): string => {
      const parts: string[] = [], loose: string[] = [];
      let cur: Glyph[] = [];
      const flush = (): void => {
        if (!cur.length) return;
        const st = cur[0].style;
        parts.push(`<tspan x="${cur.map((g) => num(g.x, p)).join(' ')}" y="${num(cur[0].y, p)}" font-family="${esc(st.font)}" font-size="${num(cur[0].size, 3)}"${face(st)}${ink(st)}${deco(st)}${css(st, true)}>${esc(cur.map((g) => g.mir ?? g.ch).join(''))}</tspan>`);
        cur = [];
      };
      for (const g of gs) {
        if (g.t || bidi || outlineOnly(g)) { if (g.ch !== ' ' && g.ch !== '\t') loose.push(one(g)); continue; }
        if (cur.length && (cur[0].style !== g.style || g.style.features.length || cur[cur.length - 1].y !== g.y)) flush();
        cur.push(g);
      }
      flush();
      return parts.join('') + (loose.length ? `</text><g${xfAttr} style="font-kerning:none">${loose.join('')}</g><text xml:space="preserve"${xfAttr}>` : '');
    };
    if (n.mode === 'path' || lay.vertical) {
      const glyphs = lay.glyphs.filter((g) => g.ch !== ' ' && g.ch !== '\t').map(one).join('');
      const runs = n.spans.map((s) => { const fv = this.fillOf(s.style.fill, b); return { t: s.text, ft: s.style.font, fs: s.style.style, z: s.style.size, c: fv.startsWith('#') ? fv : '#000000', k: s.style.tracking, b: s.style.baseline }; });
      const hint = n.mode === 'path' && n.path ? ` data-formpath-textpath="${esc(JSON.stringify({ d: toSvgD(n.path, p), s: n.pathStart ?? 0, e: n.pathEnd ?? 1, f: n.pathFlip ? 1 : 0, fx: n.pathEffect ?? 'rainbow', al: n.pathAlign ?? 'baseline', sp: n.pathSpacing ?? 0, pa: n.para.align, r: runs }))}"` : '';
      return `<g${n.mode === 'path' ? '' : xfAttr}${hint} style="font-kerning:none">${glyphs}</g>`;
    }
    const lines = lay.lines.filter((l) => l.glyphs.length).map((l) => glyphRuns(l.glyphs, !!l.bidi)).join('');
    return lines ? `<text xml:space="preserve"${xfAttr}>${lines}</text>` : '';
  }

  mesh(n: MeshNode): string {
    const cells = meshQuads(n, Math.max(4, Math.min(16, Math.round(64 / Math.max(n.rows, n.cols))))).map((c) => `<path d="M${c.pts.map((v) => `${num(v.x, this.p)} ${num(v.y, this.p)}`).join('L')}Z" fill="${cssColor(c.color)}"${c.opacity < 1 ? ` fill-opacity="${num(c.opacity, 3)}"` : ` stroke="${cssColor(c.color)}" stroke-width="0.25"`}/>`).join('');
    if (strayPatches(n).length) return `<g shape-rendering="crispEdges">${cells}</g>`;
    const id = this.id('cp');
    this.defs.push(`<clipPath id="${id}"><path d="${toSvgD(meshRim(n), this.p)}"/></clipPath>`);
    return `<g shape-rendering="crispEdges" clip-path="url(#${id})">${cells}</g>`;
  }

  node(n: VNode): string {
    if (n.hidden) return '';
    switch (n.kind) {
      case 'path': return n.guide ? '' : this.wrap(n, this.shape(n, n.d, n.rule));
      case 'compound': return this.wrap(n, this.shape(n, n.children.flatMap((c) => c.d), n.rule));
      case 'layer': case 'group': {
        const kids = n.children;
        if (n.clip && kids.length > 1 && n.clipUnder) {
          const { shape, clipped } = clipParts(n), cp = this.clipId(shape);
          const only = (strokes: boolean): VNode => ({ ...shape, ap: { ...shape.ap, items: shape.ap.items.filter((i) => (i.kind === 'stroke') === strokes) } }) as VNode;
          return this.wrap(n, this.node(only(false)) + (cp ? `<g clip-path="url(#${cp})">${this.kids(clipped)}</g>` : this.kids(clipped)) + this.node(only(true)));
        }
        if (n.clip && kids.length > 1) return this.wrap(n, this.kids(kids.slice(0, -1)), this.clipId(kids[kids.length - 1]));
        const own = n.ap.items.length && drawsOwn(n) ? ownArt(n) : null;
        return this.wrap(n, this.kids(kids) + (own ? (own.d.length ? this.shape(n, own.d, 'nonzero') : '') + own.type.map((c) => this.node(c)).join('') : ''));
      }
      case 'blend': case 'envelope': case 'repeat': return this.wrap(n, this.kids(liveChildren(this.doc, n)));
      case 'symbol': { const art = instanceArt(this.doc, n); return art ? this.wrap(n, `<g transform="${mat(n.xf, this.p)}">${this.node(art)}</g>`) : ''; }
      case 'mesh': return this.wrap(n, this.mesh(n));
      case 'text': return this.wrap(n, this.text(n));
      case 'image': return this.wrap(n, /^data:|^https?:/.test(n.src) ? `<image href="${esc(n.src)}" width="${num(n.w, this.p)}" height="${num(n.h, this.p)}" transform="${mat(n.xf, this.p)}"/>` : '');
      default: return '';
    }
  }
}

export function docSvg(doc: Doc, o: DocSvgOptions): string {
  const p = o.precision ?? 3, src = lowerDoc(doc, { guides: o.guides }), w = new Writer(src, p);
  const vb = o.viewBox ?? src.artboards[0] ?? { x: 0, y: 0, w: o.width, h: o.height };
  const body = w.kids(src.layers);
  const bg = o.background ? `<rect x="${num(vb.x, p)}" y="${num(vb.y, p)}" width="${num(vb.w, p)}" height="${num(vb.h, p)}" fill="${esc(o.background)}"/>` : '';
  const defs = w.defs.length ? `<defs>${w.defs.join('')}</defs>` : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${num(o.width, p)}" height="${num(o.height, p)}" viewBox="${num(vb.x, p)} ${num(vb.y, p)} ${num(vb.w, p)} ${num(vb.h, p)}">${defs}${bg}${body}</svg>`;
}
