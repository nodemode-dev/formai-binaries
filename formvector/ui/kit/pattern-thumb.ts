import type { Doc, Rect, VNode } from '../../engine';
import { latticeCopies, patternLattice, type PatternGeometry } from '../../engine/pattern';
import { renderNode } from '../../engine/render';
import { newCanvas } from './host';

const done = new WeakMap<VNode, { key: string; css: string }>();
const SIZE = 64;
const GRID = { type: 'grid', hs: 0, vs: 0 } as const;

/** A pattern swatch’s look: its tiles drawn by the library’s own renderer into a small canvas, in the pattern's own
 *  layout and spacing, once per art and layout (a changed pattern is new art or a new layout, so it is drawn again). */
export function patternThumb(doc: Doc, id: string): string | null {
  const def = doc.patterns.find((d) => d.id === id);
  return def ? tileThumb(doc, def.tile, def.art, def) : null;
}

/** The same picture for a tile and its art that are not in a document yet (a swatch library’s pattern). */
export function tileThumb(doc: Doc, t: Rect, art: VNode, layout: Omit<PatternGeometry, 'tile'> = GRID): string | null {
  const def: PatternGeometry = { tile: t, type: layout.type, hs: layout.hs, vs: layout.vs, brick: layout.brick, overlap: layout.overlap };
  const key = JSON.stringify(def), ready = done.get(art);
  if (ready?.key === key) return ready.css || null;
  let css = '';
  try {
    const l = patternLattice(def), k = SIZE / Math.max(1e-6, 2 * Math.max(t.w + def.hs, t.h + def.vs));
    const tile = newCanvas(Math.max(1, Math.min(512, Math.ceil(l.w * k * 2))), Math.max(1, Math.min(512, Math.ceil(l.h * k * 2))));
    const g = tile.getContext('2d');
    if (g) {
      const sx = tile.width / l.w, sy = tile.height / l.h;
      for (const c of latticeCopies(def, 1)) { g.setTransform(sx, 0, 0, sy, (c.x - t.x) * sx, (c.y - t.y) * sy); renderNode(g, art, { doc, scale: Math.max(sx, sy), outline: false, assets: () => null, pixelRatio: 1 }); }
      const out = newCanvas(SIZE, SIZE);
      const o = out.getContext('2d'), pat = o?.createPattern(tile, 'repeat');
      if (o && pat) { pat.setTransform(new DOMMatrix([k / sx, 0, 0, k / sy, 0, 0])); o.fillStyle = '#ffffff'; o.fillRect(0, 0, SIZE, SIZE); o.fillStyle = pat; o.fillRect(0, 0, SIZE, SIZE); css = `url("${out.toDataURL('image/png')}") 0 0 / 100% 100%`; }
    }
  } catch { css = ''; }
  done.set(art, { key, css });
  return css || null;
}
