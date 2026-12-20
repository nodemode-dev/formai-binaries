import { el, isRtl, q, setClass, setHidden, setStyleVar, setText, setTitle } from './dom';
import { kit, onLanguage, overlayRoot, readStore, t, writeStore } from './host';

const COLS_KEY = 'toolColumns';
const FLOAT_KEY = 'toolsFloat';
const MARGIN = 8;
const ONE = 52, TWO = 84;

interface FloatState { on: boolean; x: number; y: number }

export interface RailDockOptions {
  /** Classes for the floating panel’s host, for an app whose styles are scoped (`fm-vs`). */
  floatClass?: string;
  /** Whether the rail is on screen now; a host that shows it only at times calls `setShown`. Default true. */
  shown?: boolean;
  /** The window y where the docked rail’s spot starts (below a top bar); default the top of its home. */
  dockTop?: () => number | null;
}

/**
 * The tool rail’s columns and place: one column by default or two (the chevron at its top, kept under the app’s
 * `toolColumns` key, FormPath’s), and detachable into a floating panel and docked back to its own spot (the grip,
 * the rail’s menu, `setFloating`). The rail element itself moves between its home and a floating host, so its slots
 * and their state stay as they are. The wrap gets `cv-rail-two` or `cv-rail-float` and `--kit-rail-w`.
 */
export class RailDock {
  private readonly home: HTMLElement;
  private readonly next: Node | null;
  private readonly host = el('<div class="cv-kit cv-kit-float-host" hidden></div>');
  private readonly hint = el('<div class="cv-float-hint" hidden></div>');
  private readonly toggle: HTMLButtonElement;
  private readonly grip: HTMLElement;
  private readonly head: HTMLElement;
  private readonly title: HTMLElement;
  private readonly dockBtn: HTMLButtonElement;
  private cols: 1 | 2 = readStore(COLS_KEY) === '2' ? 2 : 1;
  private float: FloatState = { on: false, x: 120, y: 120 };
  private shown: boolean;
  onChange: (() => void) | null = null;

  constructor(private readonly rail: HTMLElement, private readonly wrap: HTMLElement, private readonly opts: RailDockOptions = {}) {
    this.home = rail.parentElement as HTMLElement;
    this.next = rail.nextSibling;
    this.shown = opts.shown ?? true;
    if (opts.floatClass) this.host.classList.add(...opts.floatClass.split(/\s+/).filter(Boolean));
    try { const v = JSON.parse(readStore(FLOAT_KEY) ?? 'null') as Partial<FloatState> | null; if (v && typeof v.x === 'number' && typeof v.y === 'number') this.float = { on: !!v.on, x: v.x, y: v.y }; } catch { /* docked */ }
    overlayRoot().append(this.host, this.hint);
    for (const name of ['cv-pick-color', 'cv-paint-kind']) {
      this.host.addEventListener(name, (e) => { e.stopPropagation(); this.home.dispatchEvent(new CustomEvent(name, { bubbles: true, detail: (e as CustomEvent).detail })); });
    }
    this.head = q(rail, '.cv-rail-head');
    this.toggle = q<HTMLButtonElement>(rail, '.cv-rail-toggle');
    this.grip = q(rail, '.cv-rail-grip');
    this.title = q(rail, '.cv-rail-title');
    this.dockBtn = q<HTMLButtonElement>(rail, '.cv-rail-dock');
    this.toggle.addEventListener('click', () => this.setColumns(this.cols === 2 ? 1 : 2));
    this.dockBtn.addEventListener('click', () => this.setFloating(false));
    this.head.addEventListener('dblclick', (e) => { if (this.float.on && e.target !== this.toggle && !this.toggle.contains(e.target as Node)) this.setFloating(false); });
    rail.addEventListener('contextmenu', (e) => {
      const tgt = e.target as HTMLElement;
      if (tgt.closest('.cv-tool:not(.cv-rail-more), .cv-fs, .cv-fs-kinds, .cv-mode-btn')) return;
      e.preventDefault();
      kit().menu([
        this.float.on ? { id: 'tools-dock', label: t('Dock Tools'), run: () => this.setFloating(false) } : { id: 'tools-float', label: t('Float Tools'), run: () => this.setFloating(true) },
        '-',
        { id: 'tool-columns', label: t('Two-Column Toolbar'), checked: this.cols === 2, run: () => this.setColumns(this.cols === 2 ? 1 : 2) },
      ], e.clientX, e.clientY);
    });
    this.bindDrag();
    window.addEventListener('resize', () => { if (this.float.on && this.shown) this.place(); });
    onLanguage(() => this.relabel());
    this.relabel();
    this.apply();
  }

  get columns(): 1 | 2 { return this.cols; }

  get floating(): boolean { return this.float.on; }

  /** The Studio opened or closed: a floating panel shows only while it is open. */
  setShown(on: boolean): void {
    this.shown = on;
    setHidden(this.host, !(on && this.float.on));
    if (on && this.float.on) this.place();
  }

  setColumns(n: 1 | 2): void {
    if (n === this.cols) return;
    this.cols = n;
    writeStore(COLS_KEY, String(n));
    this.apply();
  }

  setFloating(on: boolean, at?: { x: number; y: number }): void {
    if (at) { this.float.x = at.x; this.float.y = at.y; }
    if (on === this.float.on && !at) return;
    this.float.on = on;
    this.save();
    this.apply();
  }

  private save(): void { writeStore(FLOAT_KEY, JSON.stringify(this.float)); }

  private relabel(): void {
    setTitle(this.toggle, t('One or two columns of tools'));
    this.toggle.setAttribute('aria-label', t('One or two columns of tools'));
    setTitle(this.grip, this.float.on ? t('Tools') : t('Float Tools'));
    setText(this.title, t('Tools'));
    setTitle(this.dockBtn, t('Dock Tools'));
    this.dockBtn.setAttribute('aria-label', t('Dock Tools'));
  }

  /** Everything in place: the rail’s column attribute (`data-cols`, read by kit.css), where the rail lives, and the
   *  Stage’s room (`--kit-rail-w` on the wrap: 52 px, 84 px, or 0 while floating). */
  private apply(): void {
    const r = this.rail, two = this.cols === 2, on = this.float.on;
    if (r.dataset.cols !== String(this.cols)) r.dataset.cols = String(this.cols);
    setClass(r, 'is-floating', on);
    setClass(r, 'cv-float-panel', on);
    setClass(this.wrap, 'cv-rail-two', two && !on);
    setClass(this.wrap, 'cv-rail-float', on);
    setStyleVar(this.wrap, '--kit-rail-w', on ? '0px' : `${two ? TWO : ONE}px`);
    setHidden(this.dockBtn, !on);
    if (on && r.parentElement !== this.host) this.host.appendChild(r);
    if (!on && r.parentElement !== this.home) this.home.insertBefore(r, this.next && this.next.parentNode === this.home ? this.next : null);
    setHidden(this.host, !(on && this.shown));
    if (on) this.place();
    this.relabel();
    this.onChange?.();
  }

  /** Keeps the floating panel inside the window. */
  private place(): void {
    const w = this.rail.offsetWidth || 60;
    const x = Math.round(Math.max(MARGIN, Math.min(window.innerWidth - w - MARGIN, this.float.x)));
    const y = Math.round(Math.max(MARGIN, Math.min(window.innerHeight - 220 - MARGIN, this.float.y)));
    setStyleVar(this.rail, '--kit-fx', `${x}px`);
    setStyleVar(this.rail, '--kit-fy', `${y}px`);
  }

  /** Where the rail sits when docked, for the drop target while a floating panel is dragged. */
  private dockZone(): DOMRect {
    const box = this.home.getBoundingClientRect(), below = this.opts.dockTop?.() ?? null;
    const top = below ?? box.top, w = this.cols === 2 ? TWO : ONE;
    return new DOMRect(isRtl(this.home) ? box.right - w : box.left, top, w, Math.max(80, box.bottom - top));
  }

  private showHint(on: boolean): void {
    if (on) {
      const z = this.dockZone();
      setStyleVar(this.hint, '--kit-hx', `${Math.round(z.left)}px`); setStyleVar(this.hint, '--kit-hy', `${Math.round(z.top)}px`);
      setStyleVar(this.hint, '--kit-hw', `${Math.round(z.width)}px`); setStyleVar(this.hint, '--kit-hh', `${Math.round(z.height)}px`);
    }
    setHidden(this.hint, !on);
  }

  /** The grip (and, floating, the whole title row) drags: off the docked rail’s edge it floats; a floating panel moves,
   *  and dropped on the Stage’s left edge it docks. */
  private bindDrag(): void {
    let id: number | null = null, start = { x: 0, y: 0 }, off = { x: 0, y: 0 }, moved = false, over = false;
    const down = (e: PointerEvent): void => {
      if (e.button !== 0) return;
      const tgt = e.target as HTMLElement;
      if (tgt.closest('button')) return;
      if (!this.float.on && !this.grip.contains(tgt)) return;
      e.preventDefault();
      id = e.pointerId; moved = false; over = false;
      start = { x: e.clientX, y: e.clientY };
      const r = this.rail.getBoundingClientRect();
      off = { x: e.clientX - r.left, y: e.clientY - r.top };
      window.addEventListener('pointermove', move);
      window.addEventListener('pointerup', up);
      window.addEventListener('pointercancel', up);
    };
    const move = (e: PointerEvent): void => {
      if (id !== e.pointerId) return;
      if (!moved && Math.hypot(e.clientX - start.x, e.clientY - start.y) < 6) return;
      if (!this.float.on) {
        const z = this.dockZone(), inside = isRtl(this.home) ? e.clientX > z.left - 8 : e.clientX < z.right + 8;
        if (inside && Math.abs(e.clientY - start.y) < 24) return;
        this.setFloating(true, { x: e.clientX - off.x, y: e.clientY - off.y });
      }
      moved = true;
      this.float.x = e.clientX - off.x; this.float.y = e.clientY - off.y;
      this.place();
      const z = this.dockZone();
      const [lo, hi] = isRtl(this.home) ? [24, 12] : [12, 24];
      over = e.clientX >= z.left - lo && e.clientX <= z.right + hi && e.clientY >= z.top && e.clientY <= z.bottom;
      this.showHint(over);
    };
    const up = (e: PointerEvent): void => {
      if (id !== e.pointerId) return;
      id = null;
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', up);
      this.showHint(false);
      if (moved && over) { this.setFloating(false); return; }
      if (moved) this.save();
    };
    this.head.addEventListener('pointerdown', down);
  }
}
