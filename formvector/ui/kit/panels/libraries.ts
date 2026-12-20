import type { BrushDef, Doc, Engine, PathData, VNode } from '../../../engine';
import { newDoc, newId } from '../../../engine/doc';
import { anchor, rectPath, toPath2D } from '../../../engine/geometry';
import { cssColor, hex, parseColor, rgb, solid, toCmyk, toRgb, fill as fillItem, stroke as strokeItem } from '../../../engine/paint';
import { brushGeometry } from '../../../engine/effects';
import { geomBounds } from '../../../engine/bounds';
import { textNode } from '../../../engine/text';
import type { BrushLibrary } from '../../../engine/brush-libraries';
import type { SymbolLibrary } from '../../../engine/symbol-libraries';
import { libraryFromDoc, SWATCH_LIBRARIES, type LibSwatch, type SwatchLibrary } from '../../../engine/swatch-libraries';
import { el, patchList, q, setClass, setDisabled, setStyleVar, setText, setTitle } from '../dom';
import { icon, kit, localized, overlayRoot, readStore, t, tf, tn, writeStore, type KitMenuItem } from '../host';
import { readAse, writeAse } from '../ase';
import { askForm } from '../form-dialog';
import { tileThumb } from '../pattern-thumb';
import { paintCss } from '../rail';
import { selectCtl } from './kit';
import { swatchPaint } from './color';

const USER_SW = 'userSwatchLibraries', USER_BR = 'userBrushLibraries', USER_SY = 'userSymbolLibraries';
const read = <T>(key: string): T[] => { try { const v: unknown = JSON.parse(readStore(key) ?? '[]'); return Array.isArray(v) ? (v as T[]) : []; } catch { return []; } };
const write = (key: string, v: unknown): boolean => writeStore(key, JSON.stringify(v));

export const userSwatchLibraries = (): SwatchLibrary[] => read<SwatchLibrary>(USER_SW).filter((l) => l && typeof l.id === 'string' && Array.isArray(l.groups)).map((l) => ({ ...l, user: true }));
export function keepUserSwatchLibrary(lib: SwatchLibrary): boolean { return write(USER_SW, [...userSwatchLibraries().filter((l) => l.id !== lib.id), { ...lib, user: true }]); }
export const userBrushLibraries = (): BrushLibrary[] => read<BrushLibrary>(USER_BR).filter((l) => l && typeof l.id === 'string' && Array.isArray(l.brushes)).map((l) => ({ ...l, user: true }));
export function keepUserBrushLibrary(lib: BrushLibrary): boolean { return write(USER_BR, [...userBrushLibraries().filter((l) => l.id !== lib.id), { ...lib, user: true }]); }
export const userSymbolLibraries = (): SymbolLibrary[] => read<SymbolLibrary>(USER_SY).filter((l) => l && typeof l.id === 'string' && Array.isArray(l.symbols)).map((l) => ({ ...l, user: true }));
export function keepUserSymbolLibrary(lib: SymbolLibrary): boolean { return write(USER_SY, [...userSymbolLibraries().filter((l) => l.id !== lib.id), { ...lib, user: true }]); }

const KIND: Record<string, string> = { spot: 'spot', global: 'global process', color: 'process', gradient: 'gradient', pattern: 'pattern' };
const swatchTitle = (s: LibSwatch): string => tf('{name} · {kind}', { name: s.name, kind: t(KIND[s.spot ? 'spot' : s.global ? 'global' : s.paint.type] ?? 'pattern') });
const libraryName = (l: { name: string; user?: boolean; folder?: string }): string => (l.user ? tf('User Defined · {name}', { name: l.name }) : l.folder ? tf('{folder} · {name}', { folder: t(l.folder), name: t(l.name) }) : t(l.name));
const iconButton = (name: string, label: string): HTMLButtonElement => { const b = el<HTMLButtonElement>(`<button class="cv-icon-btn" type="button">${icon(name, 16)}</button>`); b.title = t(label); b.setAttribute('aria-label', t(label)); return b; };

export class SwatchLibraryPanel {
  readonly body = el('<div class="cv-kit-page cv-libp"></div>');
  private readonly grid = localized(el('<div class="cv-swatch-grid cv-swatchp-grid cv-libp-grid" role="listbox" aria-label="Library swatches"></div>'));
  private readonly pick;
  private readonly note = el('<p class="cv-note cv-libp-note"></p>');
  private readonly addAll: HTMLButtonElement;
  private readonly closeBtn: HTMLButtonElement;
  private readonly blank = newDoc(64, 64);
  private opened: SwatchLibrary[] = [];
  private cur: SwatchLibrary | null = null;

  constructor(private readonly engine: Engine, private readonly menu: (anchor: HTMLElement) => void) {
    this.pick = selectCtl('', [['', 'No library open']], (id) => { const l = this.opened.find((x) => x.id === id); if (l) { this.cur = l; this.sync(); } });
    const head = el('<div class="cv-kit-row cv-libp-head"></div>');
    head.appendChild(this.pick.el);
    const foot = el('<div class="cv-panel-foot"></div>');
    const mk = (name: string, label: string, run: (b: HTMLButtonElement) => void): HTMLButtonElement => { const b = iconButton(name, label); b.addEventListener('click', () => run(b)); foot.appendChild(b); return b; };
    mk('library', 'Swatch Libraries menu', (b) => this.menu(b));
    this.addAll = mk('add', 'Add every swatch of this library to the Swatches panel', () => { if (this.cur) { const ids = this.engine.addLibrarySwatches(this.cur); this.engine.notice(tn(ids.length, 'Added {n} swatch from {library}.', 'Added {n} swatches from {library}.', { library: t(this.cur.name) })); } });
    this.closeBtn = mk('close', 'Close this library', () => this.closeCurrent());
    this.grid.addEventListener('click', (ev) => {
      const lib = this.cur;
      if (!lib) return;
      const h = (ev.target as HTMLElement).closest<HTMLElement>('.cv-sw-group');
      if (h) { const g = lib.groups[Number(h.dataset.g)]; if (g) { const ids = engine.addLibrarySwatches({ ...lib, groups: [g] }); engine.notice(tn(ids.length, 'Added {group} ({n} swatch) to the Swatches panel.', 'Added {group} ({n} swatches) to the Swatches panel.', { group: t(g.name || lib.name) })); } return; }
      const tile = (ev.target as HTMLElement).closest<HTMLElement>('.cv-sw-tile');
      if (!tile) return;
      const [gi, si] = (tile.dataset.at ?? '').split(':').map(Number), g = lib.groups[gi], s = g?.swatches[si];
      if (!g || !s) return;
      if (!engine.doc) { engine.notice('Open a document to use library swatches.'); return; }
      const [id] = engine.addLibrarySwatches({ ...lib, groups: [{ ...g, swatches: [s] }] });
      const sw = engine.doc.swatches.find((x) => x.id === id);
      if (sw) engine.setActivePaint(swatchPaint(sw));
    });
    this.body.append(head, this.grid, this.note, foot);
    engine.on('projects', () => this.sync());
    this.sync();
  }

  show(lib: SwatchLibrary): void {
    this.opened = [...this.opened.filter((l) => l.id !== lib.id), lib];
    this.cur = lib;
    this.sync();
  }
  get current(): SwatchLibrary | null { return this.cur; }
  get openLibraries(): SwatchLibrary[] { return this.opened; }

  private closeCurrent(): void {
    if (!this.cur) return;
    const i = this.opened.findIndex((l) => l.id === this.cur?.id);
    this.opened = this.opened.filter((l) => l.id !== this.cur?.id);
    this.cur = this.opened[Math.max(0, i - 1)] ?? null;
    this.sync();
  }

  private sync(): void {
    const lib = this.cur;
    this.pick.setChoices(this.opened.length ? this.opened.map((l) => [l.id, libraryName(l)] as const) : [['', 'No library open']]);
    this.pick.set(lib?.id ?? '');
    setDisabled(this.addAll, !lib || !this.engine.doc);
    setDisabled(this.closeBtn, !lib);
    const count = lib ? lib.groups.reduce((n, g) => n + g.swatches.length, 0) : 0;
    setText(this.note, lib ? tn(count, '{n} swatch. Click one to add it to the document’s swatches and paint with it; click a group to add the whole group.', '{n} swatches. Click one to add it to the document’s swatches and paint with it; click a group to add the whole group.') : t('Open a library from the Swatch Libraries menu below. Libraries are read-only; their swatches join the document when you use them.'));
    const rows: Array<{ k: string; gi: number; si: number; s?: LibSwatch; name?: string }> = [];
    if (lib) lib.groups.forEach((g, gi) => { if (g.name) rows.push({ k: `${lib.id}|g${gi}`, gi, si: -1, name: g.name }); g.swatches.forEach((s, si) => rows.push({ k: `${lib.id}|${gi}:${si}`, gi, si, s })); });
    patchList(this.grid, rows, {
      key: (r) => r.k,
      create: (r) => {
        if (!r.s) { const h = el(`<div class="cv-sw-group" role="option">${icon('folder', 14)}<span class="cv-sw-group-name"></span></div>`); h.dataset.g = String(r.gi); setText(q(h, '.cv-sw-group-name'), t(r.name ?? '')); setTitle(h, tf('{group} · click to add the group to the Swatches panel', { group: t(r.name ?? '') })); return h; }
        const b = el('<button class="cv-sw-tile" type="button" role="option"></button>');
        b.dataset.at = `${r.gi}:${r.si}`;
        const pat = r.s.pattern, doc = this.engine.doc ?? this.blank;
        setStyleVar(b, '--paint', r.s.paint.type === 'pattern' ? (pat ? tileThumb(doc, pat.tile, pat.art) : null) ?? 'transparent' : paintCss(r.s.paint));
        setTitle(b, swatchTitle(r.s));
        setClass(b, 'is-spot', !!r.s.spot);
        setClass(b, 'is-global', !!r.s.global && !r.s.spot);
        return b;
      },
      update: () => undefined,
    });
  }
}

/** FormPath’s Create Swatch Info: a card for each swatch (the picked ones, or all), beside the artboard, as one group. */
export function swatchInfo(engine: Engine, pickedIds: string[]): void {
  const p = engine.current, a = p?.doc.artboards[p.activeArtboard];
  if (!p || !a) return;
  const all = p.doc.swatches.filter((s) => !s.name.startsWith('['));
  const picked = new Set(pickedIds);
  const list = picked.size ? all.filter((s) => picked.has(s.id)) : all;
  if (!list.length) { kit().notify(t('There are no swatches to describe.'), 'error'); return; }
  const cols = 4, cw = 150, ch = 70, pitch = 170, rowH = 170, x0 = a.x + a.w + 60, y0 = a.y;
  const cards: VNode[] = list.map((s, i) => {
    const x = x0 + (i % cols) * pitch, y = y0 + Math.floor(i / cols) * rowH;
    const lines = [s.name];
    if (s.paint.type === 'color') {
      const c = s.paint.color, v = toRgb(c), k = toCmyk(c);
      lines.push(`HEX ${hex(c).toUpperCase()}`, `RGB ${Math.round(v.r)} ${Math.round(v.g)} ${Math.round(v.b)}`);
      if (k.kind === 'cmyk') lines.push(`CMYK ${Math.round(k.c)} ${Math.round(k.m)} ${Math.round(k.y)} ${Math.round(k.k)}`);
      if (s.spot) lines.push(tf('Spot {name}', { name: s.name }));
    } else lines.push(t(s.paint.type === 'gradient' ? 'Gradient' : 'Pattern'));
    const rect = { id: newId('p'), kind: 'path', name: tf('{name} Swatch', { name: s.name }), d: rectPath(x, y, cw, ch), rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [fillItem(s.paint), strokeItem(solid({ kind: 'rgb', r: 0, g: 0, b: 0 }), 0.5)], effects: [] } } as VNode;
    const text = { ...textNode(lines.join('\n'), x, y + ch + 14, { size: 9, leading: 11 }), id: newId('t'), name: tf('{name} Info', { name: s.name }) } as VNode;
    return { id: newId('g'), kind: 'group', name: s.name, clip: false, children: [rect, text], opacity: 1, blend: 'normal', ap: { items: [], effects: [] } } as VNode;
  });
  const group: VNode = { id: newId('g'), kind: 'group', name: t('Swatch Info'), clip: false, children: cards, opacity: 1, blend: 'normal', ap: { items: [], effects: [] } };
  engine.addNodes('Swatch Info', [group], { select: true });
}

/** FormPath’s Swatch Libraries menu: the built-in libraries by folder, the ones saved under User Defined, opening an
 *  ASE file and saving the document’s swatches as one. Each library opens in the Swatch Libraries panel. */
export class SwatchLibraryMenu {
  private readonly input = el<HTMLInputElement>('<input type="file" accept=".ase" hidden>');

  constructor(private readonly engine: Engine, private readonly open: (lib: SwatchLibrary) => void) {
    overlayRoot().appendChild(this.input);
    this.input.addEventListener('change', () => { const f = this.input.files?.[0]; this.input.value = ''; if (f) void this.load(f); });
  }

  /** The menu’s rows, built at each opening, for a host that shows them in its own menu bar (Window > Swatch Libraries). */
  items(): KitMenuItem[] {
    const lib = (l: SwatchLibrary): KitMenuItem => ({ id: `sw-lib-${l.id}`, label: t(l.name), run: () => this.open(l) });
    const folders = [...new Set(SWATCH_LIBRARIES.map((l) => l.folder ?? 'Other'))], users = userSwatchLibraries().slice(0, 12);
    return [
      ...folders.map((f): KitMenuItem => { const libs = SWATCH_LIBRARIES.filter((l) => (l.folder ?? 'Other') === f); return libs.length === 1 && libs[0].name === f ? lib(libs[0]) : { label: t(f), items: libs.map(lib) }; }),
      '-', { label: t('User Defined'), items: users.length ? users.map((l, i) => ({ id: `sw-user-${i}`, label: l.name, run: () => this.open(l) })) : [{ id: 'sw-user-none', label: t('No saved libraries yet'), enabled: false, run: () => undefined }] },
      '-', { id: 'sw-lib-other', label: t('Other Library...'), run: () => this.input.click() },
      { id: 'sw-lib-save-ase', label: t('Save Swatch Library as ASE...'), enabled: !!this.engine.doc?.swatches.length, run: () => void this.save() },
    ];
  }

  openAt(anchor: HTMLElement): void {
    const r = anchor.getBoundingClientRect();
    kit().menu(this.items(), r.left, r.top - 8);
  }

  private async load(f: File): Promise<void> {
    try {
      const lib = readAse(await f.arrayBuffer(), f.name);
      if (!lib.groups.length) throw new Error(tf('{file} holds no swatches.', { file: f.name }));
      this.open(lib);
    } catch (err) { kit().notify(err instanceof Error ? t(err.message) : String(err), 'error'); }
  }

  private async save(): Promise<void> {
    const p = this.engine.current;
    if (!p) return;
    const v = await askForm('Save Swatch Library as ASE', [{ kind: 'text', key: 'name', label: 'Library name', value: tf('{name} Swatches', { name: p.name }) }, { kind: 'note', text: 'ASE keeps solid colours (process, global and spot) and their groups; gradients and patterns are left out. The library also appears under User Defined.' }], { ok: 'Save' });
    if (!v) return;
    const name = String(v.name).trim() || t('Swatches'), lib = libraryFromDoc(p.doc, name);
    if (!lib.groups.length) { kit().notify(t('The document has no swatches to save.'), 'error'); return; }
    keepUserSwatchLibrary(lib);
    const { blob, skipped } = writeAse(lib);
    await kit().save(blob, `${name}.ase`);
    if (skipped) kit().notify(tn(skipped, '{n} gradient or pattern swatch left out of the ASE file.', '{n} gradient or pattern swatches left out of the ASE file.'));
  }
}

/** FormPath’s Brush Libraries panel: the open libraries in a list, each brush drawn as a stroke, a click adding it to
 *  the Brushes panel and applying it to the selection. */
export class BrushLibraryPanel {
  readonly body = el('<div class="cv-kit-page cv-libp cv-brushlibp"></div>');
  private readonly list = localized(el('<div class="cv-brushp-list" role="listbox" aria-label="Library brushes"></div>'));
  private readonly pick;
  private readonly note = el('<p class="cv-note cv-libp-note"></p>');
  private readonly addAll: HTMLButtonElement;
  private readonly closeBtn: HTMLButtonElement;
  private opened: BrushLibrary[] = [];
  private cur: BrushLibrary | null = null;
  private stub: Doc | null = null;

  constructor(private readonly engine: Engine, private readonly menu: (anchor: HTMLElement) => void) {
    this.pick = selectCtl('', [['', 'No library open']], (id) => { const l = this.opened.find((x) => x.id === id); if (l) { this.cur = l; this.sync(); } });
    const head = el('<div class="cv-kit-row cv-libp-head"></div>');
    head.appendChild(this.pick.el);
    const foot = el('<div class="cv-panel-foot"></div>');
    const mk = (name: string, label: string, run: (b: HTMLButtonElement) => void): HTMLButtonElement => { const b = iconButton(name, label); b.addEventListener('click', () => run(b)); foot.appendChild(b); return b; };
    mk('library', 'Brush Libraries menu', (b) => this.menu(b));
    this.addAll = mk('add', 'Add every brush of this library to the Brushes panel', () => { if (this.cur) { const ids = this.engine.addLibraryBrushes(this.cur.brushes.map((b, i) => ({ ...b, id: `l${i}` }))); this.engine.notice(tn(ids.length, 'Added {n} brush from {library}.', 'Added {n} brushes from {library}.', { library: t(this.cur.name) })); } });
    this.closeBtn = mk('close', 'Close this library', () => { const i = this.opened.findIndex((l) => l.id === this.cur?.id); this.opened = this.opened.filter((l) => l.id !== this.cur?.id); this.cur = this.opened[Math.max(0, i - 1)] ?? null; this.sync(); });
    this.list.addEventListener('click', (ev) => {
      const r = (ev.target as HTMLElement).closest<HTMLElement>('.cv-brushp-row'), lib = this.cur;
      const b = lib && r ? lib.brushes[Number(r.dataset.i)] : null;
      if (!b) return;
      if (!engine.doc) { engine.notice('Open a document to use library brushes.'); return; }
      const [id] = engine.addLibraryBrushes([{ ...b, id: 'l' }]);
      if (!id) return;
      engine.currentBrush = id;
      if (engine.hasSelection) engine.applyBrush(id); else engine.emit('options', null);
    });
    this.body.append(head, this.list, this.note, foot);
    engine.on('projects', () => this.sync());
    this.sync();
  }

  show(lib: BrushLibrary): void { this.opened = [...this.opened.filter((l) => l.id !== lib.id), lib]; this.cur = lib; this.sync(); }
  get current(): BrushLibrary | null { return this.cur; }

  private sync(): void {
    const lib = this.cur;
    this.pick.setChoices(this.opened.length ? this.opened.map((l) => [l.id, libraryName(l)] as const) : [['', 'No library open']]);
    this.pick.set(lib?.id ?? '');
    setDisabled(this.addAll, !lib || !this.engine.doc);
    setDisabled(this.closeBtn, !lib);
    setText(this.note, lib ? tn(lib.brushes.length, '{n} brush. Click one to add it to the Brushes panel and apply it to the selection.', '{n} brushes. Click one to add it to the Brushes panel and apply it to the selection.') : t('Open a library from the Brush Libraries menu below.'));
    const rows = lib ? lib.brushes.map((b, i) => ({ k: `${lib.id}|${i}`, i, b })) : [];
    patchList(this.list, rows, {
      key: (r) => r.k,
      create: (r) => {
        const n = el('<button class="cv-brushp-row" type="button" role="option"><canvas class="cv-brushp-preview" width="120" height="24"></canvas><span class="cv-brushp-name"></span><span class="cv-brushp-kind"></span></button>');
        n.dataset.i = String(r.i);
        setText(q(n, '.cv-brushp-name'), t(r.b.name));
        setText(q(n, '.cv-brushp-kind'), t(r.b.brush.type));
        setTitle(n, tf('{name} ({kind} brush)', { name: t(r.b.name), kind: t(r.b.brush.type) }));
        this.preview(q<HTMLCanvasElement>(n, 'canvas'), { ...r.b, id: 'preview' });
        return n;
      },
      update: () => undefined,
    });
  }

  private preview(c: HTMLCanvasElement, b: BrushDef): void {
    const g = c.getContext('2d'), doc = this.engine.doc ?? (this.stub ??= newDoc(10, 10));
    if (!g) return;
    const ink = (getComputedStyle(document.documentElement).getPropertyValue('--kit-text-secondary') || getComputedStyle(document.documentElement).getPropertyValue('--text-secondary') || '#cccccc').trim(), col = parseColor(ink) ?? rgb(204, 204, 204);
    const d: PathData = [{ closed: false, pts: [anchor(8, 14, 8, 14, 40, 0), anchor(112, 10, 80, 24, 112, 10)] }];
    const art = b.brush.type === 'calligraphic' || b.brush.type === 'bristle' ? null : geomBounds(doc, b.brush.art);
    const h = art && Number.isFinite(art.h) && art.h > 0 ? art.h : 10;
    const width = b.brush.type === 'calligraphic' ? 1 : b.brush.type === 'bristle' ? Math.min(1, 14 / Math.max(1, b.brush.size)) : Math.min(2, 8 / h);
    for (const piece of brushGeometry({ ...doc, brushes: [b] }, d, { ...strokeItem(solid(col), width), brush: b.id }) ?? []) {
      const p = piece.paint ?? solid(col);
      g.fillStyle = p.type === 'color' ? cssColor(p.color) : ink;
      g.globalAlpha = piece.opacity ?? 1;
      g.fill(toPath2D(piece.d), 'nonzero');
    }
    g.globalAlpha = 1;
  }
}
