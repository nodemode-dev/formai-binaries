import type { Doc } from '../core';
import type { BrushStyle } from './kinds';

export const STYLES_KEY = 'formvector.styles';

export function stylesOf(doc: Doc | null): BrushStyle[] {
  const v = doc?.ext?.[STYLES_KEY];
  return Array.isArray(v) ? (v as BrushStyle[]) : [];
}

export function styleById(doc: Doc | null, id: string | undefined): BrushStyle | undefined { return id ? stylesOf(doc).find((s) => s.id === id) : undefined; }

export function withStyles(doc: Doc, list: BrushStyle[]): Doc { return { ...doc, ext: { ...(doc.ext ?? {}), [STYLES_KEY]: list } }; }
