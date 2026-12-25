import type { BrushDef, Engine } from '../../../engine';
import { freeName } from '../../../engine/doc';
import { BRISTLE_SHAPES, type BrushKind } from '../../../engine/types';
import { el, patchList, setClass, setDisabled } from '../dom';
import { kit, localized, onLanguage, t, tf } from '../host';
import { askForm, type Field, type FieldValue } from '../form-dialog';
import { iconButton } from './kit';
import { brushRow, drawBrush, dropMyBrush, fillBrushRow, isMyBrush, keepMyBrush, onUserBrushes } from './libraries';

type Kind = BrushKind['type'];
type Values = Record<string, FieldValue>;

const KINDS: ReadonlyArray<readonly [Kind, string]> = [['calligraphic', 'Calligraphic Brush'], ['scatter', 'Scatter Brush'], ['art', 'Art Brush'], ['bristle', 'Bristle Brush'], ['pattern', 'Pattern Brush']];
const COLORIZE: ReadonlyArray<readonly [BrushDef['colorize'], string]> = [['none', 'None'], ['tints', 'Tints'], ['tints_shades', 'Tints and Shades'], ['hue_shift', 'Hue Shift']];
const KEEP = 'Keep in My Brushes';
const noRoom = (): void => kit().notify(t('Not kept for other drawings: the storage is full.'), 'error');

/** The settings of a kind of brush, at `b`'s values or the kind's own. */
function fieldsOf(engine: Engine, kind: Kind, b: BrushDef | null): Field[] {
  const cur = (b?.brush ?? {}) as Record<string, unknown>, n = (k: string, d: number): number => (typeof cur[k] === 'number' ? (cur[k] as number) : d);
  const num = (key: string, label: string, d: number, min: number, max: number, unit = '%'): Field => ({ kind: 'number', key, label, value: n(key, d), min, max, unit });
  const check = (key: string, label: string): Field => ({ kind: 'check', key, label, value: cur[key] === true });
  const colorize: Field = { kind: 'select', key: 'colorize', label: 'Colorization', value: b?.colorize ?? 'none', choices: COLORIZE };
  const guides = Array.isArray(cur.guides) ? (cur.guides as [number, number]) : null;
  const patterns = (engine.doc?.patterns ?? []).map((p) => [p.name, p.name] as const);
  const tile = (key: 'outer' | 'inner' | 'start' | 'end', label: string): Field => ({ kind: 'select', key, label, value: b && cur[key] ? 'keep' : 'none', choices: [['none', 'None'], ...(b && cur[key] ? [['keep', 'Current tile'] as const] : []), ...(b ? [['side', 'Same as side tile'] as const] : []), ...patterns] });
  switch (kind) {
    case 'calligraphic': return [num('angle', 'Angle', 0, -180, 180, '°'), num('roundness', 'Roundness', 100, 1, 100), num('size', 'Size', 3, 0.1, 1296, 'pt'), { kind: 'note', text: 'Drawn with a pen tablet, the Paintbrush varies the size with pressure.' }];
    case 'scatter': return [num('size', 'Size', 100, 1, 1000), num('spacing', 'Spacing', 100, 1, 1000), num('scatter', 'Scatter', 0, -1000, 1000), num('rotation', 'Rotation', 0, -360, 360, '°'), check('relative', 'Rotation relative to path'), colorize];
    case 'art': return [num('width', 'Width', 100, 1, 1000),
      { kind: 'select', key: 'scaleMode', label: 'Brush scale', value: cur.stretch === false ? 'proportional' : guides ? 'guides' : 'stretch', choices: [['proportional', 'Scale proportionately'], ['stretch', 'Stretch to fit stroke length'], ['guides', 'Stretch between guides']] },
      { kind: 'number', key: 'guide1', label: 'Start guide', value: Math.round((guides?.[0] ?? 0.25) * 100), min: 0, max: 100, unit: '%' },
      { kind: 'number', key: 'guide2', label: 'End guide', value: Math.round((guides?.[1] ?? 0.75) * 100), min: 0, max: 100, unit: '%' },
      { kind: 'note', text: 'Between guides, only the art between the start and end guide (a share of the art’s length) stretches; the ends keep their shape.' },
      check('flipAlong', 'Flip along'), check('flip', 'Flip across'), colorize];
    case 'bristle': return [{ kind: 'select', key: 'shape', label: 'Shape', value: typeof cur.shape === 'string' ? cur.shape : 'round_point', choices: BRISTLE_SHAPES },
      num('size', 'Size', 7, 0.5, 72, 'pt'), num('length', 'Bristle length', 100, 25, 300), num('density', 'Bristle density', 50, 1, 100), num('thickness', 'Bristle thickness', 50, 1, 100), num('opacity', 'Paint opacity', 75, 1, 100), num('stiffness', 'Stiffness', 50, 1, 100),
      { kind: 'note', text: 'Each stroke is drawn as many thin, semi-transparent bristle paths; with a pen tablet the spread follows pressure. Expand turns them into paths.' }];
    case 'pattern': return [num('spacing', 'Spacing', 0, 0, 1000), { kind: 'select', key: 'fit', label: 'Fit', value: typeof cur.fit === 'string' ? cur.fit : 'stretch', choices: [['stretch', 'Stretch to fit'], ['space', 'Add space to fit'], ['approximate', 'Approximate path']] },
      tile('outer', 'Outer corner tile'), tile('inner', 'Inner corner tile'), tile('start', 'Start tile'), tile('end', 'End tile'), check('flipAlong', 'Flip along'), check('flip', 'Flip across'), colorize];
  }
}

/** The values of the form without the ones that are not the brush's own options. */
function split(v: Values): { name: string; keep: boolean; colorize: BrushDef['colorize'] | undefined; brush: Values } {
  const { name, keep, colorize, ...brush } = v;
  return { name: typeof name === 'string' ? name.trim() : '', keep: keep === true, colorize: typeof colorize === 'string' ? (colorize as BrushDef['colorize']) : undefined, brush };
}

/** The form for one brush: a picture of it over its name, its settings and whether My Brushes keeps it. */
function ask(engine: Engine, kind: Kind, b: BrushDef | null, name: string, keep: boolean, at: (v: Values) => BrushDef | null): Promise<Values | null> {
  const picture: Field = {
    kind: 'picture',
    draw: (box, v) => {
      let c = box.querySelector('canvas');
      if (!c) { c = document.createElement('canvas'); c.width = 720; c.height = 144; c.style.aspectRatio = '5'; box.appendChild(c); }
      const def = at(v);
      if (def) drawBrush(c, engine.doc, def, 6, '#1a1a1a');
    },
  };
  return askForm('Brush Options', [picture, { kind: 'text', key: 'name', label: 'Name', value: name }, ...fieldsOf(engine, kind, b), { kind: 'check', key: 'keep', label: KEEP, value: keep }], { ok: b ? 'OK' : 'Create' });
}

/** New Brush: its type, then its settings beside a picture of it. A scatter, art or pattern brush is made from the selection. The new brush is the current one. */
export async function newBrush(engine: Engine): Promise<string> {
  if (!engine.doc) return '';
  const first = await askForm('New Brush', [
    { kind: 'select', key: 'kind', label: 'Type', value: engine.hasSelection ? 'art' : 'calligraphic', choices: KINDS },
    { kind: 'note', text: 'Scatter, art and pattern brushes are made from the selected artwork; its strokes become filled shapes. A pattern brush takes its corner, start and end tiles from pattern swatches.' },
  ], { ok: 'Next' });
  if (!first) return '';
  const kind = String(first.kind) as Kind, base = engine.brushFrom(kind);
  if (!base) return '';
  const cur: BrushDef = { id: '', name: '', brush: base, colorize: 'none' }, name = freeName((n) => tf('Brush {n}', { n }), engine.doc.brushes.length + 1, engine.doc.brushes.map((x) => x.name));
  const v = await ask(engine, kind, null, name, true, (x) => { const s = split(x); return engine.brushWith(cur, { colorize: s.colorize, brush: s.brush }); });
  if (!v) return '';
  const s = split(v), id = engine.newBrush(s.name || name, kind, s.brush, s.colorize ?? 'none'), made = engine.doc?.brushes.find((x) => x.id === id);
  if (!made) return '';
  if (s.keep && !keepMyBrush(made)) noRoom();
  if (engine.hasSelection && kind === 'calligraphic') engine.notice('The brush is in the Brushes panel; select a path and click it to apply.');
  return id;
}

/** Brush Options: the current brush's name and settings. Lines painted with it change with it. */
export async function brushOptions(engine: Engine): Promise<boolean> {
  const b = engine.doc?.brushes.find((x) => x.id === engine.currentBrush);
  if (!b) { engine.notice('Click a brush in the Brushes panel first.'); return false; }
  const mine = isMyBrush(b), patch = (s: ReturnType<typeof split>): Parameters<Engine['editBrush']>[1] => ({ name: s.name || undefined, colorize: s.colorize, brush: s.brush });
  const v = await ask(engine, b.brush.type, b, b.name, mine, (x) => engine.brushWith(b, patch(split(x))));
  if (!v) return false;
  const s = split(v);
  engine.editBrush(b.id, patch(s));
  const now = engine.doc?.brushes.find((x) => x.id === b.id);
  if (now && s.keep && !keepMyBrush(now, b)) noRoom();
  if (!s.keep && mine) dropMyBrush(b);
  return true;
}

/** The Brushes panel: the document's brushes, each drawn as a line. A click makes a brush the current one and puts it
 *  on the selection; a double-click opens its options. */
export class BrushesPanel {
  readonly body = el('<div class="cv-kit-page cv-brushp"></div>');
  private readonly list = localized(el('<div class="cv-brushp-list" role="listbox" aria-label="Brushes"></div>'));
  private readonly needs: HTMLButtonElement[] = [];
  private frame = 0;

  constructor(private readonly engine: Engine, private readonly menu: (anchor: HTMLElement) => void) {
    const foot = el('<div class="cv-panel-foot"></div>');
    const mk = (name: string, label: string, run: (b: HTMLButtonElement) => void): HTMLButtonElement => { const b = iconButton(name, label, () => run(b)); foot.appendChild(b); return b; };
    mk('library', 'Brush Libraries menu', (b) => this.menu(b));
    mk('close', 'Remove Brush Stroke', () => engine.applyBrush(null));
    this.needs.push(mk('settings', 'Options of Selected Brush', () => void brushOptions(engine)));
    mk('add', 'New Brush', () => void newBrush(engine));
    this.needs.push(mk('delete', 'Delete Brush', () => { if (engine.currentBrush) engine.deleteBrush(engine.currentBrush); }));
    const rowOf = (e: Event): string => (e.target as HTMLElement).closest<HTMLElement>('.cv-brushp-row')?.dataset.key ?? '';
    this.list.addEventListener('dblclick', (e) => { const id = rowOf(e); if (id) { engine.currentBrush = id; void brushOptions(engine); } });
    this.list.addEventListener('click', (e) => {
      const id = rowOf(e);
      if (!id) return;
      engine.currentBrush = id;
      if (engine.hasSelection) engine.applyBrush(id);
      engine.emit('options', null);
    });
    this.body.append(this.list, foot);
    for (const k of ['doc', 'active', 'options', 'selection'] as const) engine.on(k, () => this.queue());
    onLanguage(() => this.queue());
    onUserBrushes(() => engine.emit('options', null));
    this.sync();
  }

  private queue(): void { if (!this.frame) this.frame = requestAnimationFrame(() => { this.frame = 0; this.sync(); }); }

  private sync(): void {
    const doc = this.engine.doc, brushes = doc?.brushes ?? [], on = (n: HTMLElement, b: BrushDef): void => setClass(n, 'is-on', this.engine.currentBrush === b.id);
    patchList<BrushDef>(this.list, brushes, {
      key: (b) => b.id,
      create: (b) => { const n = brushRow(doc, b); on(n, b); return n; },
      update: (n, b) => { fillBrushRow(n, doc, b); on(n, b); },
    });
    for (const b of this.needs) setDisabled(b, !brushes.some((x) => x.id === this.engine.currentBrush));
  }
}
