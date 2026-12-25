// A line and the fill inside it are two objects that a person sees as one shape. The extras, which make such fills, say
// which objects go together; without them every object stands alone.
import type { Doc } from './types';

export interface ShapeParts {
  /** `ids`, and for each line or fill among them the other parts of its shape. */
  whole(doc: Doc, ids: readonly string[]): string[];
  /** The shapes with both their line and a fill among `ids`. */
  pairs(doc: Doc, ids: readonly string[]): Array<{ line: string; fill: string }>;
  /** A fill with every line that runs along its edge, or a line with the fills it borders and their other lines. */
  around(doc: Doc, id: string): string[];
}

let parts: ShapeParts | null = null;

export function registerShapeParts(p: ShapeParts): void { parts = p; }
export const wholeShapes = (doc: Doc, ids: readonly string[]): string[] => parts?.whole(doc, ids) ?? [...ids];
export const shapePairs = (doc: Doc, ids: readonly string[]): Array<{ line: string; fill: string }> => parts?.pairs(doc, ids) ?? [];
export const shapesAround = (doc: Doc, id: string): string[] => parts?.around(doc, id) ?? [id];
