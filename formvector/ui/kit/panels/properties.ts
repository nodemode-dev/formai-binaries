import type { Engine, PathNode, Pt, Rect, Units } from '../../../engine';
import { nodeLabel, ownLabel } from '../../../engine/doc';
import { CONVERT_KINDS, liveParams, type ConvertKind, type LivePatch } from '../../../engine/ops/live-shapes';
import { fillOf, strokeOf } from '../../../engine/own-paint';
import { UNIT_PT } from '../../../engine/types';
import { pivotIsSet, pivotOf, setPivot, setPivotFraction } from '../../../tools/pivot';
import { el, q, setClass, setDisabled, setHidden, setHtml, setOwnText, setStyleVar, setText } from '../dom';
import { icon, t, tf } from '../host';
import { paintCss } from '../rail';
import { check, iconButton, numField, row, section, selectCtl, slider, type Ctl } from './kit';

type Kind = 'rect' | 'ellipse' | 'polygon' | 'star' | 'line';

/** The live shape's own fields (size, corners, sides, points, pie angles, line length), shown in Properties. */
export class ShapeFields {
  readonly el = el('<div class="cv-shapef"></div>');
  private readonly groups = new Map<Kind, HTMLElement>();
  private readonly lengths: Array<Ctl<number | null>> = [];
  private readonly f: Record<string, Ctl<number | null>> = {};
  private readonly corner;
  private readonly cornerP;
  private readonly cornerS;
  private readonly convert;

  constructor(private readonly engine: Engine) {
    const k = (): number => UNIT_PT[engine.doc?.units ?? 'pt'] ?? 1;
    const send = (p: LivePatch): void => { engine.editLiveShape(p); };
    const len = (key: string, label: string, make: (v: number) => LivePatch, o: { min?: number; title?: string } = {}): Ctl<number | null> => { const c = numField(label, 'pt', (v) => send(make(v * k())), { min: o.min ?? 0, max: 100000, title: o.title }); this.lengths.push(c); this.f[key] = c; return c; };
    const plain = (key: string, label: string, unit: string, make: (v: number) => LivePatch, o: { min?: number; max?: number; title?: string } = {}): Ctl<number | null> => { const c = numField(label, unit, (v) => send(make(v)), o); this.f[key] = c; return c; };
    const radii = (i: number) => (v: number): LivePatch => { const n = this.node(); const p = n?.live ? liveParams(n.live) : null; const r: [number, number, number, number] = p ? [Number(p.r0), Number(p.r1), Number(p.r2), Number(p.r3)] : [0, 0, 0, 0]; r[i] = v; return { radii: r }; };
    this.corner = selectCtl('Corners', [['round', 'Round'], ['inverted', 'Inverted Round'], ['chamfer', 'Chamfer']], (v) => send({ corner: v as 'round' }));
    const rect = el('<div class="cv-shapef-group"></div>');
    rect.append(row(len('w', 'W', (v) => ({ w: v }), { min: 0.01 }).el, len('h', 'H', (v) => ({ h: v }), { min: 0.01 }).el), this.corner.el, row(len('all', 'Radius', (v) => ({ radius: v }), { title: 'Every corner radius' }).el));
    const grid = el('<div class="cv-props-grid cv-shapef-radii"></div>');
    grid.append(len('r0', '', radii(0), { title: 'Top-left corner radius' }).el, len('r1', '', radii(1), { title: 'Top-right corner radius' }).el, len('r3', '', radii(3), { title: 'Bottom-left corner radius' }).el, len('r2', '', radii(2), { title: 'Bottom-right corner radius' }).el);
    for (const [key, label] of [['r0', 'TL'], ['r1', 'TR'], ['r3', 'BL'], ['r2', 'BR']] as const) setText(q(this.f[key].el, '.cv-pf-label'), label);
    rect.appendChild(grid);
    const ellipse = el('<div class="cv-shapef-group"></div>');
    ellipse.append(row(len('ew', 'W', (v) => ({ w: v }), { min: 0.01 }).el, len('eh', 'H', (v) => ({ h: v }), { min: 0.01 }).el), row(plain('start', 'Pie start', '°', (v) => ({ start: v }), { min: -360, max: 360 }).el, plain('end', 'Pie end', '°', (v) => ({ end: v }), { min: -360, max: 720 }).el));
    const types = [['round', 'Round'], ['inverted', 'Inverted Round'], ['chamfer', 'Chamfer']] as const;
    this.cornerP = selectCtl('Corners', types, (v) => send({ corner: v as 'round' }));
    this.cornerS = selectCtl('Corners', types, (v) => send({ corner: v as 'round' }));
    const polygon = el('<div class="cv-shapef-group"></div>');
    polygon.append(row(len('pr', 'Radius', (v) => ({ r: v }), { min: 0.01 }).el, plain('sides', 'Sides', '', (v) => ({ sides: v }), { min: 3, max: 1000 }).el), this.cornerP.el, len('pc', 'Corner radius', (v) => ({ radius: v })).el);
    const star = el('<div class="cv-shapef-group"></div>');
    star.append(plain('points', 'Points', '', (v) => ({ points: v }), { min: 3, max: 1000 }).el, row(len('r1s', 'Radius 1', (v) => ({ r1: v }), { min: 0.01 }).el, len('r2s', 'Radius 2', (v) => ({ r2: v }), { min: 0.01 }).el), this.cornerS.el, len('sc', 'Corner radius', (v) => ({ radius: v })).el);
    this.convert = selectCtl('Convert to', [['', 'Choose a shape'], ...CONVERT_KINDS], (v) => { if (v) { engine.convertLiveShape(v as ConvertKind); this.convert.set(''); } });
    const line = el('<div class="cv-shapef-group"></div>');
    line.append(row(len('length', 'Length', (v) => ({ length: v }), { min: 0.01 }).el, plain('angle', 'Angle', '°', (v) => ({ angle: v }), { min: -360, max: 360 }).el));
    for (const [kind, g] of [['rect', rect], ['ellipse', ellipse], ['polygon', polygon], ['star', star], ['line', line]] as const) { this.groups.set(kind, g); this.el.appendChild(g); }
    this.el.prepend(this.convert.el);
  }

  node(): PathNode | null { const s = this.engine.selected(); const n = s.length === 1 ? s[0] : null; return n?.kind === 'path' && n.live ? n : null; }

  reserve(): void {
    setHidden(this.el, false);
    for (const [key, g] of this.groups) setHidden(g, key !== 'rect');
  }

  sync(): boolean {
    const n = this.node();
    if (!n?.live) { setHidden(this.el, true); return false; }
    setHidden(this.el, false);
    const kind = n.live.kind, p = liveParams(n.live), k = UNIT_PT[this.engine.doc?.units ?? 'pt'] ?? 1, u = this.engine.doc?.units ?? 'pt';
    for (const [key, g] of this.groups) setHidden(g, key !== kind);
    const r = (v: unknown, unit = true): number => Math.round((Number(v) / (unit ? k : 1)) * 100) / 100;
    const map: Record<Kind, Array<[string, string, boolean]>> = {
      rect: [['w', 'w', true], ['h', 'h', true], ['r0', 'r0', true], ['r1', 'r1', true], ['r2', 'r2', true], ['r3', 'r3', true]],
      ellipse: [['ew', 'w', true], ['eh', 'h', true], ['start', 'start', false], ['end', 'end', false]],
      polygon: [['pr', 'r', true], ['sides', 'sides', false], ['pc', 'radius', true]],
      star: [['points', 'points', false], ['r1s', 'r1', true], ['r2s', 'r2', true], ['sc', 'radius', true]],
      line: [['length', 'length', true], ['angle', 'angle', false]],
    };
    for (const [field, key, unit] of map[kind]) this.f[field].set(r(p[key], unit));
    if (kind === 'rect') { const all = [p.r0, p.r1, p.r2, p.r3].map(Number); this.f.all.set(all.every((v) => Math.abs(v - all[0]) < 1e-6) ? r(all[0]) : null); this.corner.set(String(p.corner)); }
    if (kind === 'polygon') this.cornerP.set(String(p.corner));
    if (kind === 'star') this.cornerS.set(String(p.corner));
    this.convert.enable(kind !== 'line');
    for (const c of this.lengths) setText(q(c.el, '.cv-unit'), u);
    return true;
  }
}

/** The reference point the Transform fields measure from and scale, rotate and shear about; shared by both panels. */
export const refPoint = { x: 0.5, y: 0.5 };

function unit(e: Engine): { k: number; name: string } { const u = e.doc?.units ?? 'pt'; return { k: UNIT_PT[u] ?? 1, name: u }; }

function refGrid(onPick: () => void): HTMLElement {
  const g = el('<div class="cv-refpt" role="group"></div>');
  g.setAttribute('aria-label', t('Reference point'));
  for (let j = 0; j < 3; j++) for (let i = 0; i < 3; i++) {
    const b = el<HTMLButtonElement>('<button type="button"></button>');
    b.setAttribute('aria-label', tf('Reference point {row} {column}', { row: t(['Top', 'Middle', 'Bottom'][j]), column: t(['Left', 'Center', 'Right'][i]) }));
    b.dataset.x = String(i / 2); b.dataset.y = String(j / 2);
    b.addEventListener('click', () => { refPoint.x = i / 2; refPoint.y = j / 2; onPick(); });
    g.appendChild(b);
  }
  return g;
}

function syncRef(g: HTMLElement): void { for (const b of Array.from(g.children) as HTMLElement[]) setClass(b, 'is-on', Number(b.dataset.x) === refPoint.x && Number(b.dataset.y) === refPoint.y); }

class TransformFields {
  readonly el = el('<div class="cv-xform"></div>');
  private readonly x; private readonly y; private readonly w; private readonly h; private readonly rot; private readonly shear;
  private readonly grid: HTMLElement;
  private readonly link: HTMLButtonElement;
  private linked = false;

  constructor(private readonly engine: Engine, full: boolean) {
    const at = (b: Rect): { x: number; y: number } => ({ x: b.x + b.w * refPoint.x, y: b.y + b.h * refPoint.y });
    const ab = (): { x: number; y: number } => { const p = engine.current; const a = p?.doc.artboards[p.activeArtboard]; return a ?? { x: 0, y: 0 }; };
    const apply = (r: Partial<Rect>): void => { engine.setBounds(r); };
    this.x = numField('X', '', (v) => { const b = engine.selectionBounds(); if (b) apply({ x: v * unit(engine).k + ab().x - b.w * refPoint.x }); });
    this.y = numField('Y', '', (v) => { const b = engine.selectionBounds(); if (b) apply({ y: v * unit(engine).k + ab().y - b.h * refPoint.y }); });
    this.w = numField('W', '', (v) => this.resize(v * unit(engine).k, null), { min: 0 });
    this.h = numField('H', '', (v) => this.resize(null, v * unit(engine).k), { min: 0 });
    // round the mark on the canvas when it has been moved, and the mark stays where it is
    const round = (run: (o: Pt) => void): void => { const b = engine.selectionBounds(), kept = pivotIsSet(engine) ? pivotOf(engine) : null, o = kept ?? (b && at(b)); if (!o) return; run(o); if (kept) setPivot(engine, kept); };
    this.rot = numField('', '°', (v) => { if (v) { round((o) => engine.rotateBy(v, o)); this.rot.set(0); } }, { title: 'Rotate' });
    this.shear = numField('', '°', (v) => { if (v) { round((o) => engine.shear(v, 'horizontal', o)); this.shear.set(0); } }, { title: 'Shear' });
    q(this.rot.el, '.cv-pf-label').innerHTML = icon('vRotate', 14);
    q(this.shear.el, '.cv-pf-label').innerHTML = icon('vShear', 14);
    this.grid = refGrid(() => { syncRef(this.grid); setPivotFraction(engine, refPoint.x, refPoint.y); this.sync(); });
    this.link = el<HTMLButtonElement>(`<button class="cv-link-btn" type="button">${icon('link', 14)}</button>`);
    this.link.title = t('Constrain width and height proportions');
    this.link.setAttribute('aria-label', t('Constrain proportions'));
    this.link.addEventListener('click', () => { this.linked = !this.linked; setClass(this.link, 'is-on', this.linked); });
    const grid = el('<div class="cv-props-grid"></div>');
    grid.append(this.x.el, this.w.el, this.y.el, this.h.el);
    const top = el('<div class="cv-props-transform"></div>');
    top.append(this.grid, grid, this.link);
    this.el.append(top, row(this.rot.el, this.shear.el));
    if (full) {
      const flips = row(iconButton('flipH', 'Flip Horizontal', () => { const b = engine.selectionBounds(); if (b) engine.reflect('horizontal', at(b)); }), iconButton('flipV', 'Flip Vertical', () => { const b = engine.selectionBounds(); if (b) engine.reflect('vertical', at(b)); }));
      const strokes = check('Scale Strokes & Effects', (v) => engine.setView({ scaleStrokes: v }));
      const pats = check('Transform Patterns', (v) => engine.setView({ transformPatterns: v }));
      const corners = check('Use Preview Bounds', (v) => engine.setView({ previewBounds: v }));
      this.el.append(flips, strokes.el, pats.el, corners.el);
      engine.on('options', () => { strokes.set(engine.view.scaleStrokes); pats.set(engine.view.transformPatterns); corners.set(engine.view.previewBounds); });
      strokes.set(engine.view.scaleStrokes); pats.set(engine.view.transformPatterns); corners.set(engine.view.previewBounds);
    }
    syncRef(this.grid);
  }

  private resize(w: number | null, h: number | null): void {
    const e = this.engine, b = e.selectionBounds();
    if (!b) return;
    let nw = w ?? b.w, nh = h ?? b.h;
    if (this.linked && b.w > 0 && b.h > 0) { if (w !== null) nh = b.h * (nw / b.w); else if (h !== null) nw = b.w * (nh / b.h); }
    e.setBounds({ x: b.x + (b.w - nw) * refPoint.x, y: b.y + (b.h - nh) * refPoint.y, w: nw, h: nh });
  }

  sync(): void {
    const e = this.engine, b = e.selectionBounds(), u = unit(e), p = e.current, a = p?.doc.artboards[p.activeArtboard] ?? { x: 0, y: 0 };
    const r = (v: number): number => Math.round(v * 100) / 100;
    this.x.set(b ? r((b.x + b.w * refPoint.x - a.x) / u.k) : null);
    this.y.set(b ? r((b.y + b.h * refPoint.y - a.y) / u.k) : null);
    this.w.set(b ? r(b.w / u.k) : null);
    this.h.set(b ? r(b.h / u.k) : null);
    this.rot.set(b ? 0 : null);
    this.shear.set(b ? 0 : null);
    for (const f of [this.x, this.y, this.w, this.h, this.rot, this.shear]) { f.enable(!!b); setText(q(f.el, '.cv-unit'), f === this.rot || f === this.shear ? '°' : u.name); }
    syncRef(this.grid);
  }
}

/** Where a Properties panel's Document part and Quick Actions send their commands. `has` says which the app can run;
 *  a button for one it cannot is left out. `document` false leaves out the Document part (an app with no documents or
 *  artboards of its own). */
export interface PropertiesHost { run(cmd: string): void; has?(cmd: string): boolean; document?: boolean; sections?: PropertiesSection[] }

/** A part an app adds under the Quick Actions, such as its type fields. `sync` shows what the selection has and says
 *  whether the part is shown for it; it runs after every change, with something selected. */
export interface PropertiesSection { title: string; el: HTMLElement; sync(): boolean }

/**
 * The Properties panel: the selection's Transform, Appearance (fill, stroke and its weight, opacity), Quick Actions and
 * live shape fields, or the Document's units, artboard and view switches when nothing is selected. The Fill and Stroke
 * chips send `cv-paint-menu` ({slot, anchor}) and the Stroke label `cv-stroke-menu` (the label), both bubbling, for the
 * app to open its color and stroke options there.
 */
export class PropertiesPanel {
  readonly body = el('<div class="cv-kit-page cv-propsp"></div>');
  private readonly head = el('<div class="cv-props-head"><span class="cv-props-tile"></span><span class="cv-props-name"></span></div>');
  private readonly xform: TransformFields;
  private readonly selBox = el('<div class="cv-propsp-sel"></div>');
  private readonly docBox = el('<div class="cv-propsp-doc"></div>');
  private readonly stack = el('<div class="cv-propsp-stack"></div>');
  private floor = 0;
  private readonly docCtls: Array<{ enable(on: boolean): void }> = [];
  private readonly docButtons: HTMLButtonElement[] = [];
  private readonly quick = el('<div class="cv-propsp-quick"></div>');
  private readonly fillChip: HTMLButtonElement;
  private readonly strokeChip: HTMLButtonElement;
  private readonly weight;
  private readonly opacity;
  private readonly units;
  private readonly boards;
  private readonly flags: Array<{ c: ReturnType<typeof check>; key: keyof Engine['view'] }> = [];
  private frame = 0;
  private quickKey = '';
  private readonly shape: ShapeFields;
  private readonly shapeHead = section('Shape');
  private readonly extra: Array<{ s: PropertiesSection; head: HTMLElement }> = [];
  private readonly has: (cmd: string) => boolean;

  constructor(private readonly engine: Engine, private readonly host: PropertiesHost) {
    this.has = host.has ?? ((): boolean => true);
    this.xform = new TransformFields(engine, false);
    this.shape = new ShapeFields(engine);
    const app = el('<div class="cv-propsp-app"><div class="cv-propsp-paint"><span class="cv-pf-label"></span><button class="cv-fs-mini cv-propsp-fill" type="button"></button></div><div class="cv-propsp-paint"><button class="cv-stroke-link cv-pf-label" type="button"></button><button class="cv-fs-mini cv-fs-mini-stroke cv-propsp-stroke" type="button"></button></div></div>');
    setText(q(app, 'span.cv-pf-label'), t('Fill'));
    this.fillChip = q<HTMLButtonElement>(app, '.cv-propsp-fill');
    this.strokeChip = q<HTMLButtonElement>(app, '.cv-propsp-stroke');
    this.fillChip.setAttribute('aria-label', t('Fill color'));
    this.strokeChip.setAttribute('aria-label', t('Stroke color'));
    const strokeLink = q<HTMLButtonElement>(app, '.cv-stroke-link');
    setText(strokeLink, t('Stroke'));
    strokeLink.title = t('Stroke options');
    strokeLink.addEventListener('click', () => strokeLink.dispatchEvent(new CustomEvent('cv-stroke-menu', { bubbles: true, detail: strokeLink })));
    this.fillChip.addEventListener('click', () => { engine.setActiveSlot('fill'); this.fillChip.dispatchEvent(new CustomEvent('cv-paint-menu', { bubbles: true, detail: { slot: 'fill', anchor: this.fillChip } })); });
    this.strokeChip.addEventListener('click', () => { engine.setActiveSlot('stroke'); this.strokeChip.dispatchEvent(new CustomEvent('cv-paint-menu', { bubbles: true, detail: { slot: 'stroke', anchor: this.strokeChip } })); });
    this.weight = numField('', 'pt', (v) => engine.setStroke({ width: v }), { min: 0, max: 1000, step: 0.5, title: 'Stroke weight' });
    q(app, '.cv-propsp-paint:last-child').appendChild(this.weight.el);
    this.opacity = slider(engine, 'Opacity', 0, 100, (v) => engine.setObjectProps({ opacity: v / 100 }), { unit: '%' });
    this.selBox.append(section('Transform'), this.xform.el, section('Appearance'), app, this.opacity.el, section('Quick Actions'), this.quick, this.shapeHead, this.shape.el);
    for (const s of host.sections ?? []) {
      const head = section(s.title);
      setHidden(head, true); setHidden(s.el, true);
      this.extra.push({ s, head });
      this.selBox.append(head, s.el);
    }
    this.units = selectCtl('Units', [['pt', 'Points'], ['px', 'Pixels'], ['in', 'Inches'], ['mm', 'Millimeters'], ['cm', 'Centimeters'], ['pc', 'Picas']], (v) => engine.documentSetup({ units: v as Units }));
    this.boards = selectCtl('Artboard', [], (v) => { engine.setActiveArtboard(Number(v)); engine.fit(); });
    const flagsBox = el('<div class="cv-propsp-flags"></div>');
    for (const [key, label] of [['rulers', 'Rulers'], ['grid', 'Grid'], ['guides', 'Guides'], ['smartGuides', 'Smart Guides'], ['snapGrid', 'Snap to Grid'], ['snapPoint', 'Snap to Point'], ['outline', 'Outline View'], ['transparencyGrid', 'Transparency Grid']] as const) {
      const c = check(label, (v) => engine.setView({ [key]: v } as Partial<Engine['view']>));
      this.flags.push({ c, key });
      this.docCtls.push(c);
      flagsBox.appendChild(c.el);
    }
    const docActions = el('<div class="cv-propsp-buttons"></div>');
    for (const [label, cmd] of [['Document Setup', 'document-setup'], ['Edit Artboards', 'tool-artboard'], ['Preferences', 'settings']] as const) {
      if (!this.has(cmd)) continue;
      const b = el<HTMLButtonElement>('<button class="cv-btn" type="button"></button>');
      setText(b, t(label));
      b.addEventListener('click', () => host.run(cmd));
      docActions.appendChild(b);
      if (cmd !== 'settings') this.docButtons.push(b);
    }
    if (host.document === false) this.docBox.append(section('Document'), el('<p class="cv-propsp-none"></p>'));
    else this.docBox.append(section('Document'), this.units.el, this.boards.el, section('Rulers & Grids'), flagsBox, ...(docActions.childElementCount ? [section('Quick Actions'), docActions] : []));
    if (host.document === false) setText(q(this.docBox, '.cv-propsp-none'), t('Select an object to see its properties.'));
    this.docCtls.push(this.units, this.boards);
    this.stack.append(this.selBox, this.docBox);
    this.body.append(this.head, this.stack);
    const ro = new ResizeObserver(() => {
      const h = Math.max(this.selBox.offsetHeight, this.docBox.offsetHeight);
      if (h > this.floor) { this.floor = h; setStyleVar(this.stack, '--cv-props-floor', `${h}px`); }
    });
    ro.observe(this.selBox);
    ro.observe(this.docBox);
    for (const k of ['selection', 'doc', 'active', 'options', 'colors', 'projects', 'tool'] as const) engine.on(k, () => this.queue());
    this.sync();
  }

  private queue(): void { if (!this.frame) this.frame = requestAnimationFrame(() => { this.frame = 0; this.sync(); }); }

  private actionsFor(): Array<[string, string]> {
    const s = this.engine.selected(), n = s[0];
    if (!n) return [];
    const out: Array<[string, string]> = [];
    if (s.length > 1) out.push(['Group', 'group'], ['Make Clipping Mask', 'make-clip'], ['Unite', 'pf-unite'], ['Minus Front', 'pf-minus_front'], ['Intersect', 'pf-intersect'], ['Exclude', 'pf-exclude'], ['Make Blend', 'blend-make'], ['Make Compound Path', 'compound-make']);
    else if (n.kind === 'group' && n.compoundShape) out.push(['Expand', 'compound-shape-expand'], ['Release', 'compound-shape-release'], ['Isolate Group', 'isolate']);
    else if (n.kind === 'group' && n.livePaint) out.push(['Gap Options', 'live-paint-gap'], ['Expand', 'live-paint-expand'], ['Release', 'live-paint-release']);
    else if (n.kind === 'group' && n.intertwine) out.push(['Edit Interlace', 'intertwine-edit'], ['Expand', 'expand-object'], ['Release', 'intertwine-release']);
    else if (n.kind === 'group' && n.shaper) out.push(['Edit Faces', 'tool-shaper'], ['Expand', 'shaper-expand'], ['Ungroup', 'ungroup']);
    else if (n.kind === 'group' && n.graph) out.push(['Graph Data', 'graph-data'], ['Graph Type', 'graph-type'], ['Ungroup', 'ungroup']);
    else if (n.kind === 'group' && n.trace) out.push(['Trace Image Options', 'panel-image-trace'], ['Expand', 'trace-expand'], ['Release', 'trace-release']);
    else if (n.kind === 'group') out.push(['Ungroup', 'ungroup'], ['Isolate Group', 'isolate'], ...(n.clip ? [['Release Clipping Mask', 'release-clip'] as [string, string]] : []));
    else if (n.kind === 'text') out.push(['Create Outlines', 'create-outlines'], ['Edit Text', 'edit-text'], [n.mode === 'area' ? 'Convert to Point Type' : 'Convert to Area Type', 'toggle-area-type']);
    else if (n.kind === 'image') out.push(['Trace Image', 'image-trace'], ['Embed', 'embed-image']);
    else if (n.kind === 'path') out.push(['Offset Path', 'offset-path'], ['Outline Stroke', 'outline-stroke'], ['Simplify', 'simplify'], ...(n.live ? [['Expand Shape', 'expand-shape'] as [string, string]] : []));
    else if (n.kind === 'compound') out.push(['Release Compound Path', 'compound-release']);
    else if (n.kind === 'blend' || n.kind === 'repeat' || n.kind === 'envelope') out.push(['Expand', 'expand-object'], ['Release', 'release-live'], ...(n.kind === 'blend' ? [['Blend Options', 'blend-options'] as [string, string]] : []), ...(n.kind === 'envelope' ? [['Edit Contents', 'envelope-edit-contents'], ['Envelope Options', 'envelope-options']] as Array<[string, string]> : []));
    else if (n.kind === 'symbol') out.push(['Break Link', 'break-symbol']);
    out.push(['Arrange', 'bring-to-front'], ['Recolor', 'recolor'], ['Expand Appearance', 'expand-appearance']);
    return out.filter(([, cmd]) => this.has(cmd));
  }

  private readonly widest: Array<[string, string]> = [['Group', 'group'], ['Make Clipping Mask', 'make-clip'], ['Unite', 'pf-unite'], ['Minus Front', 'pf-minus_front'], ['Intersect', 'pf-intersect'], ['Exclude', 'pf-exclude'], ['Make Blend', 'blend-make'], ['Make Compound Path', 'compound-make'], ['Arrange', 'bring-to-front'], ['Recolor', 'recolor'], ['Expand Appearance', 'expand-appearance']];

  private fillQuick(acts: Array<[string, string]>): void {
    const key = acts.map((a) => a[1]).join(',');
    if (key === this.quickKey) return;
    this.quickKey = key;
    this.quick.textContent = '';
    for (const [label, cmd] of acts) { const b = el<HTMLButtonElement>('<button class="cv-btn cv-quick-btn" type="button"></button>'); setText(b, t(label)); b.addEventListener('click', () => this.host.run(cmd)); this.quick.appendChild(b); }
  }

  private sync(): void {
    const e = this.engine, sel = e.selected(), n = sel[0], has = sel.length > 0, p = e.current;
    setClass(this.selBox, 'is-off', !has);
    setClass(this.docBox, 'is-off', has);
    if (this.selBox.inert !== !has) this.selBox.inert = !has;
    if (this.docBox.inert !== has) this.docBox.inert = has;
    for (const c of this.docCtls) c.enable(!!p);
    for (const b of this.docButtons) setDisabled(b, !p);
    const tile = q(this.head, '.cv-props-tile');
    setHtml(tile, icon(!p ? 'newFile' : !has ? 'pArtboards' : sel.length > 1 ? 'layers' : n.kind === 'text' ? 'vType' : n.kind === 'group' ? 'folder' : n.kind === 'image' ? 'image' : n.kind === 'symbol' ? 'pSymbols' : 'vPen', 18), !p ? 'none' : !has ? 'doc' : sel.length > 1 ? 'many' : n.kind);
    const shape = e.pickedShape();
    setOwnText(q(this.head, '.cv-props-name'), !p ? t('No Document') : !has ? t('Document') : shape ? t('Shape') : sel.length > 1 ? tf('{n} Objects', { n: sel.length }) : ownLabel(n) ? nodeLabel(n) : t(nodeLabel(n)), !!p && sel.length === 1 && ownLabel(n));
    if (has) {
      this.xform.sync();
      setHidden(this.shapeHead, !this.shape.sync());
      for (const x of this.extra) { const on = x.s.sync(); setHidden(x.head, !on); setHidden(x.s.el, !on); }
      const look = e.appearanceTarget() ?? n, st = shape ? null : strokeOf(look), f = shape ? shape.fill : fillOf(look), s = shape ? shape.stroke : st?.paint;
      setStyleVar(this.fillChip, '--paint', paintCss(f ?? { type: 'none' }, e));
      setStyleVar(this.strokeChip, '--paint', paintCss(s ?? { type: 'none' }, e));
      this.weight.set(shape ? Math.round(shape.width * 100) / 100 : st?.width ?? 0);
      this.opacity.set(Math.round(n.opacity * 100));
      this.fillQuick(this.actionsFor());
    } else {
      setHidden(this.shapeHead, false);
      this.shape.reserve();
      for (const x of this.extra) { setHidden(x.head, true); setHidden(x.s.el, true); }
      this.fillQuick(this.widest.filter(([, cmd]) => this.has(cmd)));
    }
    if (!has && p && this.host.document !== false) {
      this.units.set(p.doc.units);
      this.boards.setChoices(p.doc.artboards.map((a, i) => [String(i), `${i + 1} ${a.name}`] as const));
      this.boards.set(String(p.activeArtboard));
      for (const f of this.flags) f.c.set(!!e.view[f.key]);
    }
  }
}

/** The Transform panel: the reference point, X, Y, W, H, rotate and shear, the flips and the transform options. */
export class TransformPanel {
  readonly body = el('<div class="cv-kit-page cv-xformp"></div>');
  private readonly fields: TransformFields;
  private frame = 0;
  constructor(engine: Engine) {
    this.fields = new TransformFields(engine, true);
    this.body.appendChild(this.fields.el);
    for (const k of ['selection', 'doc', 'active', 'options'] as const) engine.on(k, () => { if (!this.frame) this.frame = requestAnimationFrame(() => { this.frame = 0; this.fields.sync(); }); });
    this.fields.sync();
  }
}
