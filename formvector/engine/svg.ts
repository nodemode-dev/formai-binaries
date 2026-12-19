import { geomBounds, visualBounds } from './bounds';
import { childrenOf } from './doc';
import { effectPath, strokeOutline } from './effects';
import { emptyRect, inflate, toSvgD, unionRect } from './geometry';
import { lowerDoc } from './kinds';
import { liveChildren } from './live';
import { cssColor, resolvePaint } from './paint';
import { gradientGeom } from './render';
import { instanceArt } from './symbolism';
import { BLEND_MODES, type AppearanceItem, type Doc, type Mat, type Paint, type PathData, type Rect, type StrokeItem, type VNode } from './types';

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
      const id = this.id('pt'), t = def.tile;
      this.defs.push(`<pattern id="${id}" patternUnits="userSpaceOnUse" x="${num(t.x, this.p)}" y="${num(t.y, this.p)}" width="${num(t.w, this.p)}" height="${num(t.h, this.p)}" patternTransform="${mat(pt.xf, this.p)}">${this.node(def.art)}</pattern>`);
      return { value: `url(#${id})`, alpha: 1 };
    }
    const gr = pt.gradient, g = gradientGeom(gr, b), id = this.id('gr');
    const stops = gr.stops.map((s) => `<stop offset="${num(s.offset, 4)}" stop-color="${cssColor(s.color)}"${s.opacity < 1 ? ` stop-opacity="${num(s.opacity, 3)}"` : ''}/>`).join('');
    if (gr.kind === 'radial') {
      const r = Math.hypot(g.x2 - g.x1, g.y2 - g.y1);
      this.defs.push(`<radialGradient id="${id}" gradientUnits="userSpaceOnUse" cx="${num(g.x1, this.p)}" cy="${num(g.y1, this.p)}" r="${num(r, this.p)}"${g.fx !== undefined ? ` fx="${num(g.fx, this.p)}" fy="${num(g.fy ?? g.y1, this.p)}"` : ''}>${stops}</radialGradient>`);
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

  node(n: VNode): string {
    if (n.hidden) return '';
    switch (n.kind) {
      case 'path': return n.guide ? '' : this.wrap(n, this.shape(n, n.d, n.rule));
      case 'compound': return this.wrap(n, this.shape(n, n.children.flatMap((c) => c.d), n.rule));
      case 'layer': case 'group': {
        const kids = n.children;
        if (n.clip && kids.length > 1) return this.wrap(n, this.kids(kids.slice(0, -1)), this.clipId(kids[kids.length - 1]));
        return this.wrap(n, this.kids(kids));
      }
      case 'blend': case 'envelope': case 'repeat': return this.wrap(n, this.kids(liveChildren(this.doc, n)));
      case 'symbol': { const art = instanceArt(this.doc, n); return art ? this.wrap(n, `<g transform="${mat(n.xf, this.p)}">${this.node(art)}</g>`) : ''; }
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
