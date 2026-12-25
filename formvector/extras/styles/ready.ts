// The styles of My Styles and the built-in brush and stamp kinds, as styles a stroke can be drawn with before the
// document has them. The Vector Brush lists them after the document's own styles; the first stroke adds the style to
// the document.
import { vt } from '../../i18n/text';
import { newId, type Doc } from '../core';
import { styleKind, styleKinds, type BrushStyle } from './kinds';
import { styleById, stylesOf } from './list';
import { myStyle, myStyles } from './mine';

const MARK = 'ready:';

const drawsLines = (kind: string): boolean => { const k = styleKind(kind); return !!k && !k.tile; };

/** The document's style that stands for a built-in kind: it has the kind's own name, so a style someone made of the
 *  kind under another name does not take its place. */
function readyIn(doc: Doc | null, kind: string): BrushStyle | undefined {
  const label = styleKind(kind)?.label ?? '';
  return stylesOf(doc).find((s) => s.kind === kind && (s.name === vt(label) || s.name === label));
}

/** What a list of styles for lines offers: the document's own first, then the ones kept in My Styles, then each
 *  built-in kind, as long as the document does not have them yet. Selection stamp is left out of the kinds: it is
 *  nothing without a stamp, which New Style takes from the selection. */
export function lineStyleChoices(doc: Doc | null): Array<{ id: string; label: string }> {
  return [
    ...stylesOf(doc).filter((s) => drawsLines(s.kind)).map((s) => ({ id: s.id, label: s.name })),
    ...myStyles().filter((s) => drawsLines(s.kind) && !styleById(doc, s.id)).map((s) => ({ id: s.id, label: s.name })),
    ...styleKinds().filter((k) => !k.tile && k.id !== 'stamp-art' && !readyIn(doc, k.id)).map((k) => ({ id: MARK + k.id, label: vt(k.label) })),
  ];
}

/** The entry of lineStyleChoices that `choice` stands for in this document. Undefined for a style that neither the
 *  document nor My Styles has. */
export function lineStyleId(doc: Doc | null, choice: string): string | undefined {
  if (!choice.startsWith(MARK)) { const s = styleById(doc, choice) ?? myStyle(choice); return s && drawsLines(s.kind) ? s.id : undefined; }
  const kind = choice.slice(MARK.length);
  return readyIn(doc, kind)?.id ?? (drawsLines(kind) ? choice : undefined);
}

let fresh: BrushStyle | null = null;

/** The style `choice` draws with, and whether the document still has to get it. The same new style is given until a document has it, so a stroke looks the same while it is drawn and after. */
export function lineStyleFor(doc: Doc | null, choice: string): { style: BrushStyle; add: boolean } | null {
  const id = lineStyleId(doc, choice);
  if (!id) return null;
  const have = styleById(doc, id);
  if (have) return { style: have, add: false };
  const mine = myStyle(id);
  if (mine) return { style: mine, add: true };
  const kind = id.slice(MARK.length);
  if (fresh?.kind !== kind) fresh = { id: newId('bs'), name: vt(styleKind(kind)?.label ?? 'Style'), kind };
  return { style: fresh, add: true };
}

/** After the style of lineStyleFor went into a document: the next document gets one of its own. */
export function lineStyleAdded(): void { fresh = null; }
