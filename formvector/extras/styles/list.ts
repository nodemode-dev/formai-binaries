import type { Doc, VNode } from '../core';
import type { BrushStyle } from './kinds';

export const STYLES_KEY = 'formvector.styles';

export function stylesOf(doc: Doc | null): BrushStyle[] {
  const v = doc?.ext?.[STYLES_KEY];
  return Array.isArray(v) ? (v as BrushStyle[]) : [];
}

export function styleById(doc: Doc | null, id: string | undefined): BrushStyle | undefined { return id ? stylesOf(doc).find((s) => s.id === id) : undefined; }

/** Where an object uses a style: its line, its fill, or the profile of a brush stroke. */
export type StyleUse = 'line' | 'fill' | 'brush';
/** The style a host draws `node` with where the document has style `id`, or undefined for the document style. */
export type DrawStyleOf = (id: string, node: VNode, use: StyleUse) => BrushStyle | undefined;

let drawWith: BrushStyle[] | DrawStyleOf | null = null;

/** Styles a host draws with in place of the ones in the document (a keyed snapshot on a timeline): a list matched by id, a function asked for each object, or null for the document styles. Only drawing reads them; panels and edits use the document. */
export function setDrawStyles(styles: BrushStyle[] | DrawStyleOf | null): void { drawWith = styles; }

export const drawStyles = (): BrushStyle[] | DrawStyleOf | null => drawWith;

/** The style a drawn shape uses: from setDrawStyles first, then from the document. */
export function drawStyleById(doc: Doc | null, id: string | undefined, node?: VNode, use: StyleUse = 'line'): BrushStyle | undefined {
  if (!id) return undefined;
  const own = typeof drawWith === 'function' ? (node ? drawWith(id, node, use) : undefined) : drawWith?.find((s) => s.id === id);
  return own ?? styleById(doc, id);
}

export function withStyles(doc: Doc, list: BrushStyle[]): Doc { return { ...doc, ext: { ...(doc.ext ?? {}), [STYLES_KEY]: list } }; }
