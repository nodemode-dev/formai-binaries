import { Engine, UNIT_PT, type Doc, type Units } from '../../engine';
import { defaultBrushes } from '../../engine/brushes';
import { newDoc } from '../../engine/doc';
import { defaultGradient, NONE, solid } from '../../engine/paint';
import { registerExtras } from '../../extras';
import { useVectorLanguage, vectorTextLanguage, vf, vt } from '../../i18n/text';
import { vectorLanguage } from '../../i18n';
import { blobToDataUrl, dataUrlToBlob, exportSvg, readSvg } from '../../io/svg';
import { registerBuiltinTools } from '../../tools';
import { setFontSource, typing, type FontSource } from '../../tools/host';
import { panelList, toolHost } from '../../tools/registry';
import { isMac } from '../platform';
import { fitOf } from './coherence';
import { el, q, setClass, setDisabled, setHidden, setText } from './dom';
import { EMBED_ICONS } from './embed-icons';
import { EmbedShell } from './embed-shell';
import { icon, installedKit, installKit, kitScope, listen, t, whenDone, type KitHost } from './host';
import { comboOfTool, keyLabel, toolForCombo } from './keys';
import { OptionsBar } from './options';
import { paintFrom } from './palette';
import { BrushesPanel } from './panels/brushes';
import { ColorPicker } from './panels/color-picker';
import { ColorPanel, GradientPanel, SwatchesPanel } from './panels/color';
import { LayerMenu } from './panels/layer-menu';
import { LayersPanel } from './panels/layers';
import { BrushLibraryMenu, BrushLibraryPanel, SwatchLibraryMenu, SwatchLibraryPanel, swatchInfo } from './panels/libraries';
import { PropertiesPanel } from './panels/properties';
import { registeredPanel } from './panels/registered';
import { StrokePanel } from './panels/stroke';
import { Rail } from './rail';
import { RailDock } from './rail-dock';
import { Stage, stageMarkup } from './stage';
import { TextEditor } from './text-editor';
import { hostToolCommands } from './tool-dialogs';

export interface VectorEditorResult { svg: string; doc: Doc }

export interface VectorEditorOptions {
  /** The artwork to edit. `doc` wins when both are given; with neither the editor opens an empty artboard. */
  svg?: string;
  doc?: Doc;
  /** The size of the empty artboard, and of an SVG that names no size of its own, in `unit`. */
  width: number;
  height: number;
  /** `px` (the default), `pt`, `mm`, `cm`, `in` or `pc`. */
  unit?: string;
  language?: string;
  onDone(result: VectorEditorResult): void;
  onCancel(): void;
  /** The app's icons, by the library's names; an empty string falls back to the editor's own. */
  icon?(name: string, size: number): string;
  fonts?: FontSource;
  /** Shows a short message in the app's own way instead of the editor's status line. */
  notify?(text: string, kind: 'info' | 'error'): void;
  /** Prefix of what the editor keeps in localStorage (rail columns, width profiles). */
  storagePrefix?: string;
}

export interface VectorEditor {
  destroy(): void;
  readonly engine: Engine;
  /** What the SVG held that the document could not keep, in English. */
  readonly leftOut: readonly string[];
}

const ACCENT = 'var(--kit-accent, var(--accent-color))';
const tint = (percent: number): string => `color-mix(in srgb, ${ACCENT} ${percent}%, transparent)`;

/** Tokens an app may lack: the kit's name, the family's shared name and the value used when the page has neither. */
const FALLBACK: ReadonlyArray<readonly [string, string, string]> = [
  ['text-primary', 'text-primary', '#f2f2f3'], ['text-secondary', 'text-secondary', '#b3b3b8'], ['text-muted', 'text-muted', '#85858c'], ['text-on-cta', 'text-on-cta', '#111111'],
  ['accent', 'accent-color', '#f97316'], ['accent-soft', 'accent-soft', tint(18)], ['accent-ink', 'accent-ink', `color-mix(in srgb, ${ACCENT} 60%, var(--kit-text-primary, var(--text-primary)))`], ['accent-line', 'accent-line', tint(50)],
  ['accent-wash', 'accent-wash', tint(12)], ['accent-tint', 'accent-tint', tint(12)], ['accent-tint-strong', 'accent-tint-strong', tint(28)],
  ['cta-bg', 'cta-bg', '#ffffff'], ['cta-bg-hover', 'cta-bg-hover', '#e4e4e7'], ['warn', 'warn', '#eab308'],
  ['surface-0', 'surface-0', '#131214'], ['surface-1', 'surface-1', '#19181c'], ['surface-2', 'surface-2', '#212026'], ['surface-raised', 'surface-raised', '#2b2a31'], ['surface-field', 'surface-field', '#151417'],
  ['line-0', 'line-0', '#242328'], ['line-2', 'line-2', '#34333a'], ['line-3', 'line-3', '#45444c'], ['border-color', 'border-color', '#2a2a2e'], ['border-light', 'border-light', '#3a3940'],
  ['bg-primary', 'bg-primary', '#111112'], ['bg-secondary', 'bg-secondary', '#18171b'], ['bg-tertiary', 'bg-tertiary', '#232228'], ['bg-hover', 'bg-hover', 'rgba(255, 255, 255, 0.05)'],
  ['glass-bg', 'glass-bg', '#212026'], ['glass-border', 'glass-border', '#3a3940'], ['glass-filter', 'glass-filter', 'none'],
  ['shadow-sm', 'shadow-sm', '0 1px 3px rgba(0, 0, 0, 0.4)'], ['shadow-md', 'shadow-md', '0 6px 18px rgba(0, 0, 0, 0.45)'], ['shadow-window', 'shadow-window', '0 24px 60px rgba(0, 0, 0, 0.55)'],
  ['space-1', 'space-1', '4px'], ['space-2', 'space-2', '8px'], ['space-3', 'space-3', '12px'], ['space-4', 'space-4', '16px'],
  ['radius', 'radius', '6px'], ['radius-xs', 'radius-xs', '3px'], ['radius-sm', 'radius-sm', '5px'], ['radius-lg', 'radius-lg', '10px'], ['radius-xl', 'radius-xl', '12px'], ['radius-pill', 'radius-pill', '999px'],
  ['fs-11', 'fs-11', '11px'], ['fs-12', 'fs-12', '12px'],
  ['canvas-bg', 'canvas-bg', '#1c1b1d'], ['danger', 'danger', '#ef4444'], ['cv-handle-fill', 'cv-handle-fill', '#ffffff'], ['cv-ants-a', 'cv-ants-a', '#000000'], ['cv-ants-b', 'cv-ants-b', '#ffffff'],
  ['cv-checker-a', 'cv-checker-a', '#ffffff'], ['cv-checker-b', 'cv-checker-b', '#cccccc'], ['cv-pixel-grid', 'cv-pixel-grid', 'rgba(128, 128, 140, 0.35)'], ['cv-doc-edge', 'cv-doc-edge', 'rgba(0, 0, 0, 0.55)'],
];

const PLAIN_FONTS: FontSource = {
  families: () => {
    const own = typeof document !== 'undefined' && document.fonts ? Array.from(document.fonts, (f) => f.family.replace(/^["']|["']$/g, '')) : [];
    return [...new Set([...own, 'Arial', 'Courier New', 'Georgia', 'Times New Roman', 'Verdana'])].sort((a, b) => a.localeCompare(b));
  },
  stylesOf: () => ['Regular', 'Italic', 'Bold', 'Bold Italic'],
  aliasesOf: () => '',
};

const TYPING = 'textarea, [contenteditable="true"], select, input:not([type="checkbox"], [type="radio"], [type="range"], [type="color"], [type="button"], [type="file"])';
const FLYOUT = '.cv-flyout:not([hidden])';
let open: Engine | null = null;
let spent: KitHost | null = null;

const isUnit = (u: string | undefined): u is Units => !!u && Object.prototype.hasOwnProperty.call(UNIT_PT, u);

/** `value` with every object key and string that `names` lists renamed; parts that hold none of them are shared. */
function renamed(value: unknown, names: ReadonlyMap<string, string>): unknown {
  if (typeof value === 'string') return names.get(value) ?? value;
  if (!value || typeof value !== 'object') return value;
  if (Array.isArray(value)) {
    let out: unknown[] | null = null;
    value.forEach((v, i) => { const w = renamed(v, names); if (w !== v) { out ??= value.slice(); out[i] = w; } });
    return out ?? value;
  }
  let changed = false;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(value)) {
    const key = names.get(k) ?? k, w = renamed(v, names);
    if (key !== k || w !== v) changed = true;
    out[key] = w;
  }
  return changed ? out : value;
}

/**
 * A whole editing surface in `host`: the tool rail, the option bar, the canvas, the panels, Layers, undo, Cancel and
 * Done. One at a time in a page. The app loads `ui/kit/embed.css`, gives `host` a size, and calls `destroy()` when it
 * takes the editor away, after Done and Cancel too.
 */
export function openVectorEditor(host: HTMLElement, options: VectorEditorOptions): VectorEditor {
  if (open) throw new Error('A vector editor is already open: destroy it first.');
  const unit: Units = isUnit(options.unit) ? options.unit : 'px', k = UNIT_PT[unit];
  const width = Math.max(1, options.width * k), height = Math.max(1, options.height * k);
  let doc: Doc, assets = new Map<string, Blob>(), leftOut: string[] = [];
  if (options.doc) {
    doc = options.doc;
  } else if (options.svg) {
    const read = readSvg(sizedSvg(options.svg, width, height));
    doc = read.native ? read.doc : { ...read.doc, units: unit, brushes: read.doc.brushes.length ? read.doc.brushes : defaultBrushes(freshId()) };
    assets = read.assets;
    leftOut = read.leftOut;
  } else {
    doc = newDoc(width, height, { units: unit });
    doc.brushes = defaultBrushes(freshId());
  }

  const now = installedKit();
  const before = { kit: now === spent ? null : now, engine: Engine.attached, run: toolHost.run, editor: typing.editor };
  const engine = new Engine();
  open = engine;
  registerBuiltinTools();
  registerExtras(EMBED_ICONS);
  const project = engine.addProject(doc, doc.title || 'Untitled');
  for (const [key, blob] of assets) project.assets.set(key, blob);
  for (const key of Object.keys(doc.images)) if (key.startsWith('data:') && !project.assets.has(key)) { const b = dataUrlToBlob(key); if (b) project.assets.set(key, b); }

  const end = kitScope();
  const root = el('<div class="fv-embed cv-kit" tabindex="-1" role="application"></div>');
  const page = getComputedStyle(host);
  for (const [name, shared, value] of FALLBACK) if (!page.getPropertyValue(`--${shared}`).trim() && !page.getPropertyValue(`--kit-${name}`).trim()) { root.style.setProperty(`--kit-${name}`, value); if (name === 'accent' || name.startsWith('cv-') || name === 'canvas-bg' || name === 'danger') root.style.setProperty(`--${shared}`, value); }
  const over = el('<div class="fv-over"></div>');
  root.appendChild(over);
  host.appendChild(root);
  if (typeof over.showPopover === 'function') { over.setAttribute('popover', 'manual'); over.showPopover(); }
  const shell = new EmbedShell(over);
  let live = true, held = true, surface: { key(e: KeyboardEvent): void; up(e: KeyboardEvent): void; finish(): Promise<VectorEditorResult>; close(): void } | null = null;

  const lent = before.kit;
  const kitHost: KitHost = {
    prefix: options.storagePrefix ?? lent?.prefix ?? 'formvector.',
    icon: (name, size) => {
      const own = options.icon?.(name, size) || lent?.icon(name, size);
      if (own) return own;
      const svg = EMBED_ICONS[name];
      return svg ? `<span class="icon" style="width:${size}px;height:${size}px" aria-hidden="true">${svg}</span>` : '';
    },
    ...(lent?.t ? { t: (s: string) => lent.t?.(s) ?? s } : {}),
    ...(lent?.canvas ? { canvas: lent.canvas } : {}),
    overlayRoot: () => over,
    dialog: (title, w) => shell.dialog(title, w),
    anyDialogOpen: () => shell.dialogOpen,
    menu: (items, x, y) => shell.menu(items, x, y),
    notify: (text, kind) => notify(text, kind ?? 'info'),
    save: (blob, name) => {
      if (lent) return lent.save(blob, name);
      const a = document.createElement('a'), url = URL.createObjectURL(blob);
      a.href = url;
      a.download = name;
      a.click();
      window.setTimeout(() => URL.revokeObjectURL(url), 10000);
    },
  };
  installKit(kitHost);
  if (options.fonts) setFontSource(options.fonts); else if (!lent) setFontSource(PLAIN_FONTS);
  paintFrom(root);

  const status = el('<span class="fv-status" role="status" aria-live="polite"></span>');
  let said = 0;
  const notify = (text: string, kind: 'info' | 'error'): void => {
    if (options.notify) { options.notify(text, kind); return; }
    setText(status, text);
    setClass(status, 'is-error', kind === 'error');
    window.clearTimeout(said);
    said = window.setTimeout(() => setText(status, ''), 6000);
  };
  engine.on('notice', (n) => notify(vt(n.text), n.kind));

  const fromHere = (e: KeyboardEvent): 'in' | 'loose' | null => {
    const at = e.target instanceof Node ? e.target : null;
    if (at && root.contains(at)) return 'in';
    return held && (!at || at === document || at === document.body || at === document.documentElement) ? 'loose' : null;
  };
  const passes = (e: KeyboardEvent): boolean => {
    const at = e.target instanceof Element ? e.target : null;
    return !!at?.closest(TYPING) || shell.dialogOpen || !!over.querySelector(FLYOUT);
  };
  const onKey = (e: KeyboardEvent): void => {
    const from = live ? fromHere(e) : null;
    if (!from || (from === 'in' && passes(e))) return;
    e.stopImmediatePropagation();
    if (shell.menuOpen) { e.preventDefault(); if (e.type === 'keydown') shell.menuKey(e); return; }
    if (e.type === 'keyup') surface?.up(e); else surface?.key(e);
  };
  listen(window, 'keydown', onKey, true);
  listen(window, 'keyup', onKey, true);
  listen(window, 'pointerdown', (e) => {
    held = e.target instanceof Node && root.contains(e.target);
    if (shell.menuOpen && !(e.target instanceof Element && e.target.closest('.fv-menu'))) shell.closeMenu();
  }, true);
  listen(window, 'blur', () => shell.closeMenu());
  for (const type of ['keydown', 'keyup', 'keypress'] as const) root.addEventListener(type, (e) => { if (type === 'keydown' && e.key === 'Escape') e.preventDefault(); e.stopPropagation(); });
  for (const type of ['copy', 'cut', 'paste', 'wheel', 'contextmenu', 'dblclick', 'drop', 'dragover'] as const) root.addEventListener(type, (e) => e.stopPropagation());

  const build = (): void => {
    if (!live) return;
    const d = engine.doc;
    if (d && !options.doc && !options.svg && !project.history.canUndo) engine.replaceDocument({ ...d, artboards: d.artboards.map((a, i) => ({ ...a, name: vf('Artboard {n}', { n: i + 1 }) })), layers: d.layers.map((l, i) => ({ ...l, name: vf('Layer {n}', { n: i + 1 }) })) });
    surface = buildSurface(root, engine, kitHost, status, options, shell);
  };
  const want = options.language && options.language !== 'en' ? vectorLanguage(options.language) ?? 'en' : options.language ? 'en' : vectorTextLanguage();
  root.lang = want;
  if (want === 'ar') root.dir = 'rtl';
  root.focus({ preventScroll: true });
  if (want === vectorTextLanguage()) build();
  else void useVectorLanguage(want).then(build, build);
  if (leftOut.length) notify(leftOut.join(' '), 'info');

  return {
    engine,
    leftOut,
    destroy(): void {
      if (!live) return;
      live = false;
      window.clearTimeout(said);
      surface?.close();
      end();
      over.textContent = '';
      root.remove();
      for (const c of Array.from(root.querySelectorAll('canvas'))) { c.width = 0; c.height = 0; }
      for (const b of project.bitmaps.values()) if ('close' in b) b.close();
      project.bitmaps.clear();
      paintFrom(null);
      typing.editor = before.editor;
      toolHost.run = before.run;
      if (before.kit) installKit(before.kit);
      else {
        spent = kitHost;
        window.setTimeout(() => { if (spent === kitHost) spent = null; if (installedKit() === kitHost) installKit(null); }, 200);
      }
      if (before.engine) before.engine.attach(); else Engine.detach();
      open = null;
    },
  };
}

function freshId(): (p: string) => string {
  let n = 0;
  const stamp = Date.now().toString(36);
  return (p) => `${p}${stamp}${(n++).toString(36)}`;
}

/** An SVG that names neither a size nor a view box gets the size the app asked for. */
function sizedSvg(svg: string, w: number, h: number): string {
  const tag = /<svg\b[^>]*>/i.exec(svg)?.[0] ?? '';
  if (!tag || /\bviewBox\s*=/i.test(tag) || /\bwidth\s*=\s*["'][\d.]/i.test(tag)) return svg;
  return svg.replace(tag, `${tag.slice(0, 4)} viewBox="0 0 ${w} ${h}"${tag.slice(4)}`);
}

function buildSurface(root: HTMLElement, engine: Engine, kitHost: KitHost, status: HTMLElement, options: VectorEditorOptions, shell: EmbedShell): { key(e: KeyboardEvent): void; up(e: KeyboardEvent): void; finish(): Promise<VectorEditorResult>; close(): void } {
  const button = (name: string, label: string, keys: string, run: () => void): HTMLButtonElement => {
    const b = el<HTMLButtonElement>(`<button class="cv-icon-btn" type="button">${icon(name, 18)}</button>`);
    b.title = keys ? `${t(label)} (${keyLabel(keys)})` : t(label);
    b.setAttribute('aria-label', t(label));
    b.addEventListener('click', run);
    return b;
  };
  const top = el('<div class="fv-top"></div>'), bar = el('<div class="cv-options fv-options"></div>'), side = el('<div class="fv-side"></div>'), stageEl = el(`<div class="fv-stage cv-kit cv-kit-stage">${stageMarkup()}</div>`), rail = el('<div class="fv-rail"></div>');
  const undo = button('undo', 'Undo', 'Mod+Z', () => { engine.undo(); }), redo = button('redo', 'Redo', 'Shift+Mod+Z', () => { engine.redo(); });
  const zoom = el<HTMLButtonElement>('<button class="fv-zoom" type="button"></button>');
  zoom.title = `${t('Fit')} (${keyLabel('Mod+0')})`;
  zoom.addEventListener('click', () => engine.fit());
  const cancel = el<HTMLButtonElement>('<button class="cv-btn" type="button"></button>'), done = el<HTMLButtonElement>('<button class="cv-btn cv-btn-primary" type="button"></button>');
  setText(cancel, t('Cancel'));
  setText(done, t('Done'));
  const strip = el('<div class="fv-optwrap"></div>');
  strip.appendChild(bar);
  const ends = el('<div class="fv-ends"></div>');
  ends.append(undo, redo, zoom, cancel, done);
  top.append(strip, ends);
  const foot = el('<div class="fv-foot"></div>');
  foot.appendChild(status);
  root.prepend(top, rail, stageEl, side, foot);

  const picker = new ColorPicker();
  const pick = (c: Parameters<ColorPicker['pick']>[0]): ReturnType<ColorPicker['pick']> => picker.pick(c);
  const stage = new Stage(stageEl, engine);
  new Rail(rail, engine);
  new RailDock(rail, root);
  const bars = new OptionsBar(bar, engine, { translate: true });
  const editor = new TextEditor(stageEl, engine);
  typing.editor = editor;
  editor.redraw = () => stage.ctx.redraw();
  editor.view = () => stage.sv;
  stage.onType((r) => { if (!/^(type|areaType|typePath|typeVertical|areaTypeVertical|typePathVertical)$/.test(engine.tool)) engine.setTool('type'); editor.begin(r); });
  hostToolCommands(engine);

  const pages = new Map<string, { tab: HTMLButtonElement; page: HTMLElement }>();
  const tabs = el('<div class="fv-tabs" role="tablist"></div>'), title = el('<div class="fv-tab-title"></div>'), body = el('<div class="fv-pages"></div>');
  const show = (id: string): void => {
    for (const [key, p] of pages) { const on = key === id; setClass(p.tab, 'is-active', on); p.tab.setAttribute('aria-selected', String(on)); setHidden(p.page, !on); if (on) setText(title, p.tab.title); }
  };
  const page = (id: string, label: string, name: string, node: HTMLElement): void => {
    const tab = el<HTMLButtonElement>(`<button class="fv-tab" type="button" role="tab">${icon(name, 17)}</button>`), box = el('<div class="fv-page" role="tabpanel" hidden></div>');
    tab.title = t(label);
    tab.setAttribute('aria-label', t(label));
    box.setAttribute('aria-label', t(label));
    tab.addEventListener('click', () => show(id));
    box.appendChild(node);
    tabs.appendChild(tab);
    body.appendChild(box);
    pages.set(id, { tab, page: box });
  };
  const quick: Record<string, () => void> = {
    group: () => { engine.group(); }, ungroup: () => { engine.ungroup(); }, 'make-clip': () => { engine.makeClip(); }, 'release-clip': () => { engine.releaseClip(); },
    'pf-unite': () => { engine.pathfinder('unite'); }, 'pf-minus_front': () => { engine.pathfinder('minus_front'); }, 'pf-intersect': () => { engine.pathfinder('intersect'); }, 'pf-exclude': () => { engine.pathfinder('exclude'); },
    'compound-make': () => { engine.makeCompound(); }, 'compound-release': () => { engine.releaseCompound(); }, 'blend-make': () => { engine.makeBlend(); },
    'expand-object': () => { engine.expand('object'); }, 'release-live': () => { engine.releaseLive(); }, 'expand-appearance': () => { engine.expand('appearance'); },
    'expand-shape': () => { engine.applyToSelection('Expand Shape', (n) => (n.kind === 'path' ? { ...n, live: undefined } : n)); },
    'outline-stroke': () => { engine.pathOp('outline_stroke'); }, simplify: () => { engine.pathOp('simplify'); }, 'bring-to-front': () => { engine.arrange('bring_to_front'); },
    'break-symbol': () => { engine.breakSymbolLink(); }, 'live-paint-expand': () => { engine.expandLivePaint(); }, 'live-paint-release': () => { engine.releaseLivePaint(); }, 'tool-artboard': () => engine.setTool('artboard'),
  };
  page('properties', 'Properties', 'panelProps', new PropertiesPanel(engine, { run: (c) => quick[c]?.(), has: (c) => c in quick }).body);
  page('color', 'Color', 'paintColor', new ColorPanel(engine).body);
  const under = (main: HTMLElement, lib: HTMLElement): { node: HTMLElement; reveal(): void } => {
    const node = document.createDocumentFragment(), box = el('<div class="fv-library" hidden></div>');
    box.appendChild(lib);
    node.append(main, box);
    return { node: node as unknown as HTMLElement, reveal: () => { setHidden(box, false); box.scrollIntoView({ block: 'nearest' }); } };
  };
  const swatchLib: SwatchLibraryPanel = new SwatchLibraryPanel(engine, (a) => swatchMenu.openAt(a));
  const swatchMenu: SwatchLibraryMenu = new SwatchLibraryMenu(engine, (l) => { swatchLib.show(l); swatches.reveal(); });
  const swatchesPanel: SwatchesPanel = new SwatchesPanel(engine, pick, (a) => swatchMenu.openAt(a), () => swatchInfo(engine, swatchesPanel.pickedIds()));
  const swatches = under(swatchesPanel.body, swatchLib.body);
  page('swatches', 'Swatches', 'swatchAdd', swatches.node);
  page('stroke', 'Stroke', 'pStroke', new StrokePanel(engine).body);
  page('gradient', 'Gradient', 'paintGradient', new GradientPanel(engine, pick).body);
  const brushLib: BrushLibraryPanel = new BrushLibraryPanel(engine, (a) => openBrushes(a));
  const brushMenu = new BrushLibraryMenu(engine, (l) => { brushLib.show(l); brushes.reveal(); }, { accept: '', ext: '', read: () => Promise.reject(new Error()), write: () => Promise.reject(new Error()) });
  const openBrushes = (a: HTMLElement): void => {
    const items = brushMenu.items().filter((i) => i === '-' || !('id' in i) || !/^br-lib-(other|save)$/.test(i.id)), r = a.getBoundingClientRect();
    while (items[items.length - 1] === '-') items.pop();
    shell.menu(items, r.left, r.top - 8);
  };
  const brushes = under(new BrushesPanel(engine, openBrushes).body, brushLib.body);
  page('brushes', 'Brushes', 'vPaintbrush', brushes.node);
  for (const m of panelList()) page(m.id, m.label, m.icon, registeredPanel(engine, bars, m));
  const layers = el('<div class="fv-layers"></div>'), layersTitle = el('<div class="fv-tab-title"></div>');
  setText(layersTitle, t('Layers'));
  layers.append(layersTitle, new LayersPanel(engine).body);
  side.append(tabs, title, body, layers);
  show('properties');

  const paintKind = (kind: string): void => {
    const cur = engine.activeSlot === 'fill' ? engine.fillPaint : engine.strokePaint;
    if (kind === 'none') engine.setActivePaint(NONE);
    else if (kind === 'gradient') { engine.setActivePaint(cur.type === 'gradient' ? cur : { type: 'gradient', gradient: defaultGradient() }); show('gradient'); }
    else engine.setActivePaint(cur.type === 'color' ? cur : solid(cur.type === 'gradient' ? cur.gradient.stops[0].color : { kind: 'rgb', r: 0, g: 0, b: 0 }));
  };
  root.addEventListener('cv-paint-kind', (e) => paintKind((e as CustomEvent<string>).detail));
  root.addEventListener('cv-pick-color', (e) => {
    const slot = (e as CustomEvent<'fill' | 'stroke'>).detail;
    engine.setActiveSlot(slot);
    const cur = slot === 'fill' ? engine.fillPaint : engine.strokePaint;
    void picker.pick(cur.type === 'color' ? cur.color : cur.type === 'gradient' ? cur.gradient.stops[0].color : { kind: 'rgb', r: 0, g: 0, b: 0 }).then((c) => { if (c) engine.setActivePaint(solid(c)); });
  });
  root.addEventListener('cv-paint-menu', () => show('swatches'));
  root.addEventListener('cv-stroke-menu', () => show('stroke'));
  stageEl.addEventListener('contextmenu', (e) => { e.preventDefault(); if (!stage.busy) new LayerMenu(engine).openAt(e.clientX, e.clientY); });
  rail.addEventListener('contextmenu', (e) => e.preventDefault());

  const sync = (): void => {
    const p = engine.current;
    setDisabled(undo, !p?.history.canUndo);
    setDisabled(redo, !p?.history.canRedo);
    setText(zoom, `${Math.round((p?.viewport.zoom ?? 1) * 100)}%`);
  };
  for (const name of ['history', 'doc', 'viewport', 'active'] as const) engine.on(name, sync);
  sync();
  if (document.fonts) {
    const reflow = (): void => engine.reflowAll();
    document.fonts.addEventListener('loadingdone', reflow);
    whenDone(() => document.fonts.removeEventListener('loadingdone', reflow));
  }
  const themed = new MutationObserver(() => { paintFrom(root); stage.restyle(); });
  for (const node of [document.documentElement, document.body]) themed.observe(node, { attributes: true, attributeFilter: ['class', 'style', 'data-theme', 'data-mode'] });
  whenDone(() => themed.disconnect());

  const finish = async (): Promise<VectorEditorResult> => {
    editor.end();
    stage.cancelTool();
    if (engine.patternSession) engine.exitPatternEdit(true);
    if (engine.symbolSession) engine.exitSymbolEdit(true);
    const p = engine.current;
    if (!p) throw new Error('The document is closed.');
    const svg = await exportSvg(p, { artboard: p.activeArtboard, precision: 4, sized: true });
    const names = new Map<string, string>();
    for (const key of Object.keys(p.doc.images)) { const b = p.assets.get(key); if (b && !key.startsWith('data:')) names.set(key, await blobToDataUrl(b)); }
    return { svg, doc: (names.size ? renamed(p.doc, names) : p.doc) as Doc };
  };
  cancel.addEventListener('click', () => options.onCancel());
  done.addEventListener('click', () => {
    setDisabled(done, true);
    finish().then((r) => { if (root.isConnected) options.onDone(r); }, (err: unknown) => { console.error(err); kitHost.notify(err instanceof Error ? err.message : String(err), 'error'); }).finally(() => setDisabled(done, false));
  });

  const arrows: Record<string, readonly [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
  const zoomBy = (f: number): void => { const v = engine.current?.viewport; if (v) engine.zoomTo(v.zoom * f); };
  const mod: Record<string, () => void> = {
    KeyZ: () => { engine.undo(); }, 'Shift+KeyZ': () => { engine.redo(); }, KeyY: () => { engine.redo(); },
    KeyC: () => { engine.copy(); }, KeyX: () => { engine.cut(); }, KeyV: () => { engine.paste(); }, 'Shift+KeyV': () => { engine.paste('in_place'); },
    KeyA: () => engine.selectAll(), 'Shift+KeyA': () => engine.deselect(), KeyG: () => { engine.group(); }, 'Shift+KeyG': () => { engine.ungroup(); }, KeyD: () => { engine.transformAgain(); }, KeyJ: () => { engine.pathOp('join'); },
    BracketRight: () => { engine.arrange('bring_forward'); }, BracketLeft: () => { engine.arrange('send_backward'); }, 'Shift+BracketRight': () => { engine.arrange('bring_to_front'); }, 'Shift+BracketLeft': () => { engine.arrange('send_to_back'); },
    Digit7: () => { engine.makeClip(); }, Digit8: () => { engine.makeCompound(); }, Digit0: () => engine.fit(), Digit1: () => engine.zoomTo(1), Equal: () => zoomBy(1.25), 'Shift+Equal': () => zoomBy(1.25), Minus: () => zoomBy(0.8),
    NumpadAdd: () => zoomBy(1.25), NumpadSubtract: () => zoomBy(0.8), KeyS: () => undefined, 'Shift+KeyS': () => undefined, KeyP: () => undefined, KeyO: () => undefined,
  };
  const letter = (e: KeyboardEvent): string => (/^[a-z]$/i.test(e.key) ? `Key${e.key.toUpperCase()}` : e.code);
  const key = (e: KeyboardEvent): void => {
    if (e.isComposing || e.keyCode === 229) return;
    const stop = (): void => e.preventDefault(), cmd = isMac ? e.metaKey : e.ctrlKey, at = e.target instanceof Element ? e.target : null;
    if ((e.key === 'Enter' || e.key === ' ') && at?.closest('button, summary, input') && at.matches(':focus-visible')) return;
    if (at?.matches('input[type="range"]') && (e.key in arrows || ['Home', 'End', 'PageUp', 'PageDown'].includes(e.key))) return;
    if (e.key === 'Tab') return;
    if (editor.active && !cmd) { editor.take(e); return; }
    if (e.code === 'Space' && !cmd) { stop(); if (!e.repeat) stage.setSpace(true); return; }
    if (stage.toolKeydown(e)) { stop(); return; }
    if (cmd) {
      if (e.altKey) return;
      const run = mod[`${e.shiftKey ? 'Shift+' : ''}${letter(e)}`];
      if (run) { stop(); run(); }
      return;
    }
    if (arrows[e.key]) {
      stop();
      if (engine.hasSelection) { const [dx, dy] = arrows[e.key], s = e.shiftKey ? 10 : 1; engine.transform([1, 0, 0, 1, dx * s, dy * s], { name: 'Nudge' }); }
      return;
    }
    if (e.key === 'Escape') {
      stop();
      if (stage.busy) stage.cancelTool();
      else if (engine.patternSession) engine.exitPatternEdit(true);
      else if (engine.symbolSession) engine.exitSymbolEdit(true);
      else if (engine.current?.isolation) engine.isolate(null);
      else { stage.cancelTool(); if (engine.hasSelection) engine.deselect(); }
      return;
    }
    if (e.key === 'Delete' || e.key === 'Backspace') { stop(); if (engine.hasSelection) engine.deleteSelection(); return; }
    if (e.altKey && !e.shiftKey) return;
    if (e.shiftKey && e.code === 'KeyX') { stop(); engine.swapFillStroke(); return; }
    if (e.shiftKey && e.code === 'KeyD') { stop(); const m = engine.options.shapeMode; engine.update({ shapeMode: m === 'normal' ? 'behind' : m === 'behind' ? 'inside' : 'normal' }); return; }
    if (!e.shiftKey && !e.altKey && letter(e) === 'KeyX') { stop(); engine.setActiveSlot(engine.activeSlot === 'fill' ? 'stroke' : 'fill'); return; }
    if (!e.shiftKey && !e.altKey && letter(e) === 'KeyD') { stop(); engine.defaultFillStroke(); return; }
    if (e.key === ',' || e.key === '.' || e.key === '/') { stop(); paintKind(e.key === ',' ? 'color' : e.key === '.' ? 'gradient' : 'none'); return; }
    const tool = e.repeat ? undefined : toolForCombo(comboOfTool(e));
    if (!tool) return;
    stop();
    engine.setTool(tool.id);
    const fit = fitOf(engine, tool);
    if (!fit.ok) kitHost.notify(fit.hint, 'info');
  };
  return {
    key,
    up: (e) => { if (e.code === 'Space') stage.setSpace(false); },
    finish,
    close: () => { shell.closeMenu(); editor.end(); stage.cancelTool(); engine.setTool('selection'); },
  };
}
