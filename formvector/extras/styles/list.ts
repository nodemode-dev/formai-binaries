import type { Doc } from '../core';
import type { BrushStyle } from './kinds';

export const STYLES_KEY = 'formvector.styles';

export function stylesOf(doc: Doc | null): BrushStyle[] {
  const v = doc?.ext?.[STYLES_KEY];
  return Array.isArray(v) ? (v as BrushStyle[]) : [];
}

export function styleById(doc: Doc | null, id: string | undefined): BrushStyle | undefined { return id ? stylesOf(doc).find((s) => s.id === id) : undefined; }

let drawList: BrushStyle[] | null = null;

/** Styles a host draws with in place of the ones in the document, by id (a keyed snapshot on a timeline), or null for the document styles. Only drawing reads them; panels and edits use the document. */
export function setDrawStyles(list: BrushStyle[] | null): void { drawList = list; }

export const drawStyles = (): BrushStyle[] | null => drawList;

/** The style a drawn shape uses: from setDrawStyles first, then from the document. */
export function drawStyleById(doc: Doc | null, id: string | undefined): BrushStyle | undefined {
  if (!id) return undefined;
  return drawList?.find((s) => s.id === id) ?? styleById(doc, id);
}

export function withStyles(doc: Doc, list: BrushStyle[]): Doc { return { ...doc, ext: { ...(doc.ext ?? {}), [STYLES_KEY]: list } }; }
