import type { Doc, Rect, VNode } from '../../engine';
import { renderNode } from '../../engine/render';
import { newCanvas } from './host';

const done = new WeakMap<VNode, string>();
const SIZE = 64;

/** A pattern swatch's look: its tile drawn by the library's own renderer, tiled twice each way into a small canvas,
 *  once per pattern definition (a changed pattern is a new definition object, so it is drawn again). */
export function patternThumb(doc: Doc, id: string): string | null {
  const def = doc.patterns.find((d) => d.id === id);
  return def ? tileThumb(doc, def.tile, def.art) : null;
}

/** The same picture for a tile and its art that are not in a document yet (a swatch library's pattern). */
export function tileThumb(doc: Doc, t: Rect, art: VNode): string | null {
  const ready = done.get(art);
  if (ready !== undefined) return ready || null;
  let css = '';
  try {
    const half = SIZE / 2, k = half / Math.max(1e-6, Math.max(t.w, t.h));
    const tile = newCanvas(Math.max(1, Math.round(t.w * k)), Math.max(1, Math.round(t.h * k)));
    const g = tile.getContext('2d');
    if (g) {
      g.setTransform(k, 0, 0, k, -t.x * k, -t.y * k);
      renderNode(g, art, { doc, scale: k, outline: false, assets: () => null, pixelRatio: 1 });
      const out = newCanvas(SIZE, SIZE);
      const o = out.getContext('2d'), pat = o?.createPattern(tile, 'repeat');
      if (o && pat) { o.fillStyle = '#ffffff'; o.fillRect(0, 0, SIZE, SIZE); o.fillStyle = pat; o.fillRect(0, 0, SIZE, SIZE); css = `url("${out.toDataURL('image/png')}") 0 0 / 100% 100%`; }
    }
  } catch { css = ''; }
  done.set(art, css);
  return css || null;
}
