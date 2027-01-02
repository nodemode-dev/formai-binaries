import type { RGB } from '../../engine';
import { el, setHidden, setStyleVar, setText } from './dom';
import { newCanvas, sampleRoot, whenDone } from './host';
import { CURSORS } from '../cursors';

const hex2 = (n: number): string => Math.round(n).toString(16).padStart(2, '0');
const toHex = (c: RGB): string => `#${hex2(c.r)}${hex2(c.g)}${hex2(c.b)}`;

function parseCss(v: string): (RGB & { a: number }) | null {
  const m = /rgba?\(\s*([\d.]+)[ ,]+([\d.]+)[ ,]+([\d.]+)(?:\s*[,/]\s*([\d.]+%?))?\s*\)/.exec(v);
  if (!m) return null;
  const a = m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
  return { r: +m[1], g: +m[2], b: +m[3], a };
}

let scratch: CanvasRenderingContext2D | null = null;
function imagePixel(img: HTMLImageElement, x: number, y: number): (RGB & { a: number }) | null {
  const r = img.getBoundingClientRect();
  if (!img.naturalWidth || !r.width || !r.height) return null;
  scratch ??= newCanvas(1, 1).getContext('2d', { willReadFrequently: true });
  if (!scratch) return null;
  scratch.canvas.width = 1; scratch.canvas.height = 1;
  try {
    scratch.clearRect(0, 0, 1, 1);
    scratch.drawImage(img, ((x - r.left) / r.width) * img.naturalWidth, ((y - r.top) / r.height) * img.naturalHeight, 1, 1, 0, 0, 1, 1);
    const d = scratch.getImageData(0, 0, 1, 1).data;
    return { r: d[0], g: d[1], b: d[2], a: d[3] / 255 };
  } catch { return null; }
}

function canvasPixel(c: HTMLCanvasElement, x: number, y: number): (RGB & { a: number }) | null {
  const r = c.getBoundingClientRect();
  if (!r.width || !r.height) return null;
  try {
    const g = c.getContext('2d', { willReadFrequently: true });
    if (!g) return null;
    const d = g.getImageData(Math.floor(((x - r.left) / r.width) * c.width), Math.floor(((y - r.top) / r.height) * c.height), 1, 1).data;
    return { r: d[0], g: d[1], b: d[2], a: d[3] / 255 };
  } catch { return null; }
}

function own(e: Element): (RGB & { a: number }) | null {
  const cs = getComputedStyle(e);
  if (e instanceof SVGElement && !(e instanceof SVGSVGElement)) {
    for (const v of [cs.fill, cs.stroke]) { const c = parseCss(v); if (c && c.a > 0) return c; }
    return null;
  }
  return parseCss(cs.backgroundColor);
}

const layers = new Set<HTMLCanvasElement>();
export function sampleLayer(c: HTMLCanvasElement): void { layers.add(c); whenDone(() => layers.delete(c)); }

const through = new WeakSet<Element>();
/** Marks an element whose pixels are not art (guides, selection outlines), so a sample takes what lies under it. */
export function sampleThrough(e: Element): void { through.add(e); }

export function sampleAt(x: number, y: number): RGB | null {
  let r = 0, g = 0, b = 0, a = 0;
  const seen = new Set<Element>(), add = (c: (RGB & { a: number }) | null): boolean => {
    if (!c || c.a <= 0.01) return false;
    const k = (1 - a) * c.a;
    r += c.r * k; g += c.g * k; b += c.b * k; a += k;
    return a >= 0.99;
  };
  const inside = (c: HTMLCanvasElement): boolean => { const q = c.getBoundingClientRect(); return x >= q.left && x < q.right && y >= q.top && y < q.bottom; };
  outer: for (const e of document.elementsFromPoint(x, y)) {
    for (const c of layers) if (!seen.has(c) && c !== e && c.isConnected && e.contains(c) && inside(c)) { seen.add(c); if (add(canvasPixel(c, x, y))) break outer; }
    if (seen.has(e)) continue;
    seen.add(e);
    if (through.has(e)) continue;
    if (add(e instanceof HTMLCanvasElement ? canvasPixel(e, x, y) : e instanceof HTMLImageElement ? imagePixel(e, x, y) : own(e))) break;
  }
  if (a <= 0.01) return null;
  return { r: Math.round(Math.min(255, r / a)), g: Math.round(Math.min(255, g / a)), b: Math.round(Math.min(255, b / a)) };
}

let stopPick: (() => void) | null = null;

/** Lets the person take one color shown anywhere in the window: the next click, or a press and drag, gives the color under
 *  the pointer where it ends. Escape, another button or a second call gives null. Nothing under the pointer gets the press. */
export function pickFromWindow(): Promise<RGB | null> {
  stopPick?.();
  return new Promise((resolve) => {
    const veil = el('<div class="cv-sample-veil"></div>'), chip = new SampleChip(), off: Array<() => void> = [];
    let done = false;
    const on = <K extends keyof WindowEventMap>(type: K, fn: (e: WindowEventMap[K]) => void): void => {
      const run = (e: WindowEventMap[K]): void => { e.preventDefault(); e.stopImmediatePropagation(); if (!done) fn(e); };
      window.addEventListener(type, run, true);
      off.push(() => window.removeEventListener(type, run, true));
    };
    const finish = (c: RGB | null): void => {
      if (done) return;
      done = true;
      stopPick = null;
      chip.enable(false);
      resolve(c);
      setTimeout(() => { for (const f of off) f(); veil.remove(); chip.remove(); }, 0);
    };
    veil.style.cursor = CURSORS.eyedropper;
    sampleRoot().appendChild(veil);
    on('pointerdown', (e) => { if (e.button !== 0) finish(null); });
    on('pointerup', (e) => finish(sampleAt(e.clientX, e.clientY)));
    on('pointercancel', () => finish(null));
    for (const k of ['mousedown', 'mouseup', 'click', 'dblclick', 'contextmenu'] as const) on(k, () => undefined);
    on('keydown', (e) => { if (e.key === 'Escape') finish(null); });
    stopPick = () => finish(null);
    chip.enable(true);
  });
}

export class SampleChip {
  private node: HTMLElement | null = null;
  private sw: HTMLElement | null = null;
  private label: HTMLElement | null = null;
  private frame = 0;
  private at: { x: number; y: number } | null = null;
  private readonly onMove = (ev: PointerEvent): void => {
    this.at = { x: ev.clientX, y: ev.clientY };
    if (!this.frame) this.frame = requestAnimationFrame(() => { this.frame = 0; this.paint(); });
  };
  private readonly onLeave = (): void => { this.at = null; if (this.node) setHidden(this.node, true); };

  enable(on: boolean): void {
    if (on) {
      document.addEventListener('pointermove', this.onMove, { passive: true, capture: true });
      document.documentElement.addEventListener('pointerleave', this.onLeave);
    } else {
      document.removeEventListener('pointermove', this.onMove, { capture: true });
      document.documentElement.removeEventListener('pointerleave', this.onLeave);
      if (this.frame) cancelAnimationFrame(this.frame);
      this.frame = 0; this.at = null;
      if (this.node) setHidden(this.node, true);
    }
  }

  remove(): void { this.enable(false); this.node?.remove(); this.node = null; }

  private paint(): void {
    if (!this.at) return;
    if (!this.node) {
      this.node = el('<div class="cv-sample-chip" hidden aria-hidden="true"><span class="cv-sample-sw"></span><span class="cv-sample-hex"></span></div>');
      this.sw = this.node.firstElementChild as HTMLElement;
      this.label = this.node.lastElementChild as HTMLElement;
      sampleRoot().appendChild(this.node);
      whenDone(() => { this.node?.remove(); this.node = null; });
    }
    const c = sampleAt(this.at.x, this.at.y);
    if (!c) { setHidden(this.node, true); return; }
    const h = toHex(c);
    setStyleVar(this.node, '--chip-x', `${this.at.x + 18}px`);
    setStyleVar(this.node, '--chip-y', `${this.at.y + 18}px`);
    if (this.sw) setStyleVar(this.sw, '--chip-color', h);
    setText(this.label, h);
    setHidden(this.node, false);
  }
}
