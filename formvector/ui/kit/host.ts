import { setFontSource, type FontSource } from '../../tools/host';
import type { Mat } from '../../engine';
import { setCanvasFactory } from '../../engine/canvas';
import { onVectorText, vf, vhas, vn, vt } from '../../i18n/text';
import type { Tool, ToolPointer } from '../../tools/registry';

/** A row of a menu the kit asks the host to show: a command, a separator or a submenu. Built fresh at each opening. */
export type KitMenuItem = '-' | KitMenuCommand | KitSubMenu;
export interface KitMenuCommand { id: string; label: string; keys?: string; enabled?: boolean; checked?: boolean; run: () => void }
export interface KitSubMenu { label: string; items: KitMenuItem[] }

/** The app’s own modal dialog shell, as both apps’ `Dialog` class has it: the kit fills `body` and `foot`. */
export interface KitDialog {
  readonly scrim: HTMLElement;
  readonly body: HTMLElement;
  readonly foot: HTMLElement;
  readonly isOpen: boolean;
  onClose: (() => void) | null;
  open(focus?: HTMLElement | null): void;
  close(): void;
  setTitle(title: string): void;
  button(label: string, kind: '' | 'primary' | 'ghost' | 'danger', run: () => void): HTMLButtonElement;
  field(label: string, control: HTMLElement): HTMLElement;
}

/** What a Stage borrows from the view it draws over. Left out, the Stage is the app’s own canvas (FormPath): it keeps
 *  its own viewport, draws the pasteboard and artboards, and zooms and pans on the wheel and pinch. Given, the Stage is
 *  an overlay on the host’s view (FormMorpheus): `matrix` is the document-to-Stage affine matrix of the open drawing,
 *  any turn, stretch or slant, and view gestures are handed back. */
export interface KitStageHost {
  local(e: { clientX: number; clientY: number }): [number, number];
  matrix(): Mat | null;
  zoomAt(factor: number, sx: number, sy: number): void;
  panBy(dx: number, dy: number): void;
  rotateBy(rad: number): void;
  undo(): void;
  redo(): void;
  underlay?(g: CanvasRenderingContext2D, dpr: number): void;
  blocked?(tool: Tool, p: ToolPointer): boolean;
}

/** Everything the kit asks of the app. One per app, given once to `installKit` before any kit part is built. */
export interface KitHost {
  /** Prefix of every key the kit keeps in localStorage, such as `formpath.` or `formmorpheus.vecStudio.`. */
  prefix: string;
  /** Inline currentColor SVG markup for an icon name (the library’s VECTOR_ICONS names and the app’s own), or an
   *  empty string for a name the app does not have (the kit then draws its own, as for `grip` and `pin`). */
  icon(name: string, size: number): string;
  /** The app’s string table: English in, the current language out. A string the app’s table does not have (the same
   *  English back) is looked up in the library’s own (`vt`). Left out, the library’s alone. */
  t?(english: string): string;
  /** A template with `{name}` placeholders, translated whole, then filled. Left out, `t(english)` filled when the
   *  app’s table has the template, else the library’s `vf`. */
  tf?(english: string, vars: Record<string, string | number>): string;
  /** Called after the language changes. Left out, the library’s `onVectorText`. */
  onLanguage?(fn: () => void): void;
  /** Where flyouts, the floating rail, the dock hint and the kit’s windows go. */
  overlayRoot(): HTMLElement;
  /** A new dialog of the app’s own kind, with `title` in English. */
  dialog(title: string, width?: number): KitDialog;
  /** True while one of the app’s dialogs is open (the kit’s keys stand aside). */
  anyDialogOpen?(): boolean;
  /** Shows a popup menu at a window point. */
  menu(items: KitMenuItem[], x: number, y: number): void;
  /** The app’s searchable dropdown over a native select; may return its disposer. */
  enhanceSelect?(select: HTMLSelectElement, opts: { search?: string; terms?: (value: string) => string }): (() => void) | void;
  /** A short message for the person. */
  notify(text: string, kind?: 'info' | 'error'): void;
  /** Hands a file to the person (download or the system save sheet). */
  save(blob: Blob, name: string): void | Promise<void>;
  /** CSS custom properties the kit’s stylesheet reads, mapped to the app’s own tokens: `{ '--kit-accent': 'var(--accent-color)' }`.
   *  Written once on the document element; the z-index ones (`--kit-z-*`) come only from the app’s scale. */
  tokens?: Record<string, string>;
  /** The app’s font list and faces, for the type tools, the Graph dialogs and the text editor. */
  fonts?: FontSource;
  /** The canvas seam: a new 2D canvas of the given size, for the kit’s own canvases and, through
   *  `setCanvasFactory`, the engine’s. Left out, the kit makes DOM canvases and the engine keeps its own default. */
  canvas?(w: number, h: number): HTMLCanvasElement;
  /** App commands the kit’s menus and tool dialogs can run by id, ahead of the kit’s own (Object > Transform > Move...,
   *  Cut with the system clipboard, and the like). A menu row with no command here and none in the kit is left out. */
  commands?: Record<string, () => void>;
  /** Optional app hooks: a key the app takes first (true when it did), and a call after every edit the kit makes. */
  hooks?: { key?(e: KeyboardEvent): boolean; edited?(what: string): void };
}

let current: KitHost | null = null;

/** Gives the kit its host. Call once, before building any kit part; a second call replaces the first, null takes it away. */
export function installKit(host: KitHost | null): void {
  current = host;
  if (!host) return;
  if (host.fonts) setFontSource(host.fonts);
  if (host.canvas) setCanvasFactory(host.canvas);
  if (host.tokens && typeof document !== 'undefined') {
    const s = document.documentElement.style;
    for (const [k, v] of Object.entries(host.tokens)) if (k.startsWith('--kit-') && s.getPropertyValue(k) !== v) s.setProperty(k, v);
  }
}

export const installedKit = (): KitHost | null => current;

export function kit(): KitHost {
  if (!current) throw new Error('formvector kit: installKit(host) was not called');
  return current;
}

export function t(english: string): string {
  const own = kit().t?.(english) ?? english;
  return own !== english ? own : vt(english);
}

export function tf(english: string, vars: Record<string, string | number> = {}): string {
  const h = kit();
  // a template the library has a row for is filled from that row: an app's lookup may match a sentence it has no row
  // for against shorter patterns of its own and translate it piece by piece ("none von them")
  if (vhas(english)) return vf(english, vars);
  if (h.tf) {
    const own = h.tf(english, vars), plain = english.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
    return own !== plain ? own : vf(english, vars);
  }
  const own = h.t?.(english) ?? english;
  if (own === english) return vf(english, vars);
  return own.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}

/** The kit’s own chrome icons, used when the host has no icon of that name. */
const KIT_ICONS: Record<string, string> = {
  grip: '<svg viewBox="0 0 24 24" fill="currentColor"><circle cx="9" cy="6" r="1.6"/><circle cx="15" cy="6" r="1.6"/><circle cx="9" cy="12" r="1.6"/><circle cx="15" cy="12" r="1.6"/><circle cx="9" cy="18" r="1.6"/><circle cx="15" cy="18" r="1.6"/></svg>',
  pin: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M16 9V4h1c.55 0 1-.45 1-1s-.45-1-1-1H7c-.55 0-1 .45-1 1s.45 1 1 1h1v5c0 1.66-1.34 3-3 3v2h5.97v7l1 1 1-1v-7H19v-2c-1.66 0-3-1.34-3-3z"/></svg>',
};

/** The host’s icon markup for `name`; when the host gives none (an empty string), the kit’s own. */
export function icon(name: string, size = 16): string {
  const own = kit().icon(name, size);
  if (own) return own;
  const svg = KIT_ICONS[name];
  return svg ? `<span class="icon" style="width:${size}px;height:${size}px" aria-hidden="true">${svg}</span>` : '';
}

export const storeKey = (name: string): string => `${kit().prefix}${name}`;

export function readStore(name: string): string | null {
  try { return localStorage.getItem(storeKey(name)); } catch { return null; }
}

export function writeStore(name: string, value: string): boolean {
  try { localStorage.setItem(storeKey(name), value); return true; } catch { return false; }
}

/** A count in the form the language needs (`Intl.PluralRules`), from the library’s table: `tn(n, '{n} Layer', '{n} Layers')`. */
export const tn = (n: number, one: string, other: string, vars: Record<string, string | number> = {}): string => vn(n, one, other, vars);

let scope: Set<() => void> | null = null;

/** Collects everything the kit hangs on the window, the document and its own shared lists from now on; the function it
 *  returns takes all of it off again. Without a scope (an app that builds the kit once) nothing is collected. */
export function kitScope(): () => void {
  const mine = new Set<() => void>(), before = scope;
  scope = mine;
  return () => {
    if (scope === mine) scope = before;
    for (const off of mine) off();
    mine.clear();
  };
}

export function whenDone(off: () => void): void { scope?.add(off); }

export function listen<K extends keyof WindowEventMap>(target: Window | Document, type: K, fn: (e: WindowEventMap[K]) => void, capture = false): void {
  const run = fn as EventListener;
  target.addEventListener(type, run, capture);
  whenDone(() => target.removeEventListener(type, run, capture));
}

export function observeSize(target: Element, fn: () => void): void {
  const o = new ResizeObserver(fn);
  o.observe(target);
  whenDone(() => o.disconnect());
}

export function onLanguage(fn: () => void): void {
  const h = kit();
  if (h.onLanguage) h.onLanguage(fn); else whenDone(onVectorText(() => fn()));
}

export function enhanceSelect(select: HTMLSelectElement, opts: { search?: string; terms?: (value: string) => string } = {}): () => void {
  const off = kit().enhanceSelect?.(select, opts);
  return typeof off === 'function' ? off : () => undefined;
}

export function newCanvas(w = 1, h = 1): HTMLCanvasElement {
  const h0 = current?.canvas;
  if (h0) return h0(w, h);
  const c = document.createElement('canvas');
  c.width = w; c.height = h;
  return c;
}

export const overlayRoot = (): HTMLElement => kit().overlayRoot();
/** Where the eyedropper’s color chip goes: the page, or the kit’s overlays while a scope collects. */
export const sampleRoot = (): HTMLElement => (scope ? overlayRoot() : document.body);

const SAID = ['title', 'aria-label', 'placeholder'] as const;

/** Puts the English `title`, `aria-label` and `placeholder` of `root` and everything in it into the current language,
 *  and the text of elements marked `data-kit-say`. The English is kept on the element (`data-en-title` and so on), so
 *  calling it again after a language change says it again; an attribute its owner has since changed is taken as the
 *  new English. */
export function localize(root: Element): void {
  const nodes = [root, ...Array.from(root.querySelectorAll('[title], [aria-label], [placeholder], [data-kit-say]'))];
  for (const n of nodes) {
    for (const a of SAID) {
      const now = n.getAttribute(a);
      if (now === null || now === '') continue;
      const keep = `data-en-${a}`, shownKey = `data-shown-${a}`;
      if (n.getAttribute(keep) === null || n.getAttribute(shownKey) !== now) n.setAttribute(keep, now);
      const said = t(n.getAttribute(keep) ?? now);
      if (said !== now) n.setAttribute(a, said);
      n.setAttribute(shownKey, said);
    }
    if (n instanceof HTMLElement && n.dataset.kitSay !== undefined) {
      const now = n.textContent ?? '';
      if (!n.dataset.kitSay || (n.dataset.kitShown !== undefined && n.dataset.kitShown !== now)) n.dataset.kitSay = now;
      const said = t(n.dataset.kitSay);
      if (said !== now) n.textContent = said;
      n.dataset.kitShown = said;
    }
  }
}

/** `localize(root)` now and after every language change. */
export function localized<T extends Element>(root: T): T {
  localize(root);
  onLanguage(() => localize(root));
  return root;
}

/** Runs the host’s command `id` when it has one; false when it does not. */
export function hostCommand(id: string): boolean {
  const run = kit().commands?.[id];
  if (!run) return false;
  run();
  return true;
}
