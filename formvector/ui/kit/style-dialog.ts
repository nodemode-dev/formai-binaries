import type { Engine } from '../../engine';
import { freeName, newId } from '../../engine/doc';
import { partsFromSelection, stampFromSelection } from '../../extras/palette/panel';
import { BOIL_PARAMS, lineBoilEnabled, pcolor, pnum, styleKind, styleKinds, type BrushStyle, type StyleKind, type StyleParam } from '../../extras/styles/kinds';
import { stylesOf, withStyles } from '../../extras/styles/list';
import { keepMyStyle } from '../../extras/styles/mine';
import { lineStyleFor } from '../../extras/styles/ready';
import { styleLine } from '../../extras/styles/thumb';
import { strokeMode } from '../../extras/vbrush/node';
import { brushInHand } from '../../extras/vbrush/tool';
import { setHtml } from './dom';
import { askForm, type Field, type FieldValue } from './form-dialog';
import { kit, t } from './host';

const STAMP = 'stamp-art';
const isSwitch = (p: StyleParam): boolean => p.min === 0 && p.max === 1;

function fieldOf(p: StyleParam, s: BrushStyle): Field {
  if (p.type === 'color') return { kind: 'color', key: p.id, label: p.label, value: pcolor(s, p.id, String(p.def)) };
  const value = pnum(s, p.id, Number(p.def));
  return isSwitch(p) ? { kind: 'check', key: p.id, label: p.label, value: value > 0 } : { kind: 'number', key: p.id, label: p.label, value, min: p.min, max: p.max, step: p.step };
}

/** The settings of the form that are not the kind's own, as a style keeps them. */
function settingsOf(k: StyleKind, v: Record<string, FieldValue>): Record<string, number | string> {
  const out: Record<string, number | string> = {};
  for (const p of k.params) {
    const x = v[p.id], to = typeof x === 'boolean' ? Number(x) : x;
    if (to !== undefined && to !== p.def) out[p.id] = to;
  }
  return out;
}

/** New Style for the Vector Brush or the Blob Brush: its kind, then its settings beside a picture of it, starting from the style in use.
 *  Selection stamp takes the selected artwork. The new style is the Brush Style from then on. */
export async function newLineStyle(engine: Engine): Promise<string> {
  if (!engine.doc) return '';
  const brush = brushInHand(engine), used = lineStyleFor(engine.doc, brush.set.style)?.style, art = stampFromSelection(engine), parts = art && strokeMode.node ? partsFromSelection(engine) : null;
  const kinds = styleKinds().filter((k) => !k.tile && (k.id !== STAMP || art));
  const first = await askForm('New Style', [
    { kind: 'select', key: 'kind', label: 'Kind', value: used && kinds.some((k) => k.id === used.kind) ? used.kind : art ? STAMP : kinds[0].id, choices: kinds.map((k) => [k.id, k.label] as const) },
    { kind: 'note', text: 'To make a brush of your own artwork, select it first and pick Selection stamp.' },
  ], { ok: 'Next' });
  const kind = styleKind(first ? String(first.kind) : undefined);
  if (!kind || !engine.doc) return '';
  const from: BrushStyle = used?.kind === kind.id ? used : { id: '', name: '', kind: kind.id }, have = stylesOf(engine.doc), name = freeName((n) => `${t(kind.label)} ${n}`, have.length + 1, have.map((s) => s.name));
  const stamp = kind.id === STAMP && art ? { art, ...(parts ? { parts } : {}) } : {};
  const styled = (v: Record<string, FieldValue>, id: string): BrushStyle => { const p = settingsOf(kind, v); return { id, name: String(v.name).trim() || name, kind: kind.id, ...(Object.keys(p).length ? { p } : {}), ...stamp }; };
  const v = await askForm('Style Options', [
    { kind: 'picture', draw: (box, x) => { const s = styled(x, ''); setHtml(box, styleLine(s), JSON.stringify(s)); } },
    { kind: 'text', key: 'name', label: 'Name', value: name },
    ...kind.params.filter((p) => !BOIL_PARAMS.includes(p.id) || lineBoilEnabled()).map((p) => fieldOf(p, from)),
    { kind: 'check', key: 'keep', label: 'Keep in My Styles', value: true },
  ], { ok: 'Create' });
  if (!v || !engine.doc) return '';
  const style = styled(v, newId('bs'));
  if (v.keep === true && !keepMyStyle(style)) kit().notify(t('Not kept for other drawings: the storage is full.'), 'error');
  engine.edit('New Custom Style', (d) => withStyles(d, [...stylesOf(d), style]));
  brush.set.style = style.id;
  brush.save();
  engine.emit('options', null);
  return style.id;
}
