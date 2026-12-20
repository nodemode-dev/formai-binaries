import type { Doc, Engine } from '../../../engine';
import { askForm, type Field, type FieldValue } from '../form-dialog';

type Built = Doc | { doc: Doc; select?: string[] };

/** FormPath’s live-preview dialog: the edit shows on the drawing while the dialog is open and is one undo step on OK. */
export async function previewEdit(engine: Engine, title: string, fields: Field[], build: (origin: Doc, v: Record<string, FieldValue>) => Built, opts: { ok?: string; extra?: { label: string; build: (origin: Doc, v: Record<string, FieldValue>) => Built } } = {}): Promise<Record<string, FieldValue> | null> {
  if (!engine.current) return null;
  engine.beginDrag(title);
  const origin = engine.dragOrigin as Doc;
  const docOf = (b: Built): Doc => ('layers' in b ? b : b.doc);
  const safe = (f: () => Built): Built | null => { try { return f(); } catch (err) { engine.notice(`${title}: ${err instanceof Error ? err.message : String(err)}`, 'error'); return null; } };
  let usedExtra = false;
  const r = await askForm(title, fields, {
    ok: opts.ok,
    preview: (v) => { const b = safe(() => build(origin, v)); if (b) engine.dragTo(docOf(b)); },
    unpreview: () => engine.dragTo(origin),
    cancel: () => engine.cancelDrag(),
    extra: opts.extra ? { label: opts.extra.label, run: () => { usedExtra = true; } } : undefined,
  });
  if (!r) { if (engine.dragging) engine.cancelDrag(); return null; }
  const b = safe(() => (usedExtra && opts.extra ? opts.extra.build(origin, r) : build(origin, r)));
  if (!b) { engine.cancelDrag(); return null; }
  engine.dragTo(docOf(b));
  engine.commitDrag('layers' in b ? undefined : b.select);
  return r;
}
