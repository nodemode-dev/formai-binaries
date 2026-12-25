// My Styles: brush styles kept on this computer rather than in one document, so the Vector Brush's Brush Style list
// and the Style Palette have them everywhere. A style keeps its id when it goes into a document, which is how the lists
// know it is already there.
import type { Doc } from '../core';
import { styleKind, type BrushStyle, type StampPart } from './kinds';
import { styleById } from './list';
import { addStyle } from './store';

const KEY = 'formvector.myStyles';

function clean(v: unknown): BrushStyle | null {
  const s = v as BrushStyle | null, k = styleKind(s?.kind);
  if (!s || !k || typeof s.id !== 'string' || typeof s.name !== 'string') return null;
  const p = Object.fromEntries(Object.entries(s.p ?? {}).filter(([, x]) => (typeof x === 'number' ? Number.isFinite(x) : typeof x === 'string' && /^#[0-9a-f]{3,8}$/i.test(x))));
  const parts = Array.isArray(s.parts) ? s.parts.filter((x: StampPart) => x && typeof x.d === 'string') : [];
  return { id: s.id, name: s.name, kind: s.kind, ...(Object.keys(p).length ? { p } : {}), ...(typeof s.art === 'string' ? { art: s.art } : {}), ...(parts.length ? { parts } : {}) };
}

let raw: string | null = null, list: BrushStyle[] = [];

export function myStyles(): BrushStyle[] {
  let now: string | null = null;
  try { now = globalThis.localStorage?.getItem(KEY) ?? null; } catch { /* none kept */ }
  if (now !== raw) {
    raw = now;
    try { const v: unknown = JSON.parse(now ?? '[]'); list = Array.isArray(v) ? v.map(clean).filter((s): s is BrushStyle => !!s) : []; } catch { list = []; }
  }
  return list;
}

function write(next: BrushStyle[]): boolean {
  try { globalThis.localStorage?.setItem(KEY, JSON.stringify(next)); return true; } catch { return false; }
}

export const myStyle = (id: string): BrushStyle | undefined => (id ? myStyles().find((s) => s.id === id) : undefined);

/** Keeps the style as it is now, in the place of an earlier copy of it. False where the storage takes no more. */
export function keepMyStyle(s: BrushStyle): boolean {
  const next = clean(s), had = myStyles();
  if (!next) return false;
  return write(had.some((x) => x.id === s.id) ? had.map((x) => (x.id === s.id ? next : x)) : [...had, next]);
}

export function dropMyStyle(id: string): boolean { return write(myStyles().filter((s) => s.id !== id)); }

/** Puts a kept style into the document, under its own id; the document as it is when it has the style. */
export function withMyStyle(doc: Doc, id: string): Doc {
  const s = myStyle(id);
  return !s || styleById(doc, id) ? doc : addStyle(doc, s.kind, s.name, s, id).doc;
}
