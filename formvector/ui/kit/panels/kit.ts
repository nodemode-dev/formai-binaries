import type { Engine } from '../../../engine';
import { UNIT_PT, type Units } from '../../../engine/types';
import { el, q, setChecked, setClass, setDisabled, setText, setValue } from '../dom';
import { enhanceSelect, icon, t as tr } from '../host';

export interface Ctl<T> { el: HTMLElement; set(v: T): void; enable(on: boolean): void }

export function numField(label: string, unit: string, change: (v: number) => void, o: { min?: number; max?: number; step?: number; title?: string; wide?: boolean } = {}): Ctl<number | null> {
  const n = el(`<label class="cv-props-field${o.wide ? ' is-wide' : ''}"><span class="cv-pf-label"></span><span class="cv-num"><input type="text" inputmode="decimal"><span class="cv-unit"></span></span></label>`);
  setText(q(n, '.cv-pf-label'), tr(label));
  setText(q(n, '.cv-unit'), unit);
  if (o.title) n.title = tr(o.title);
  const input = q<HTMLInputElement>(n, 'input');
  let last: number | null = null;
  let typing = false;
  const commit = (): void => {
    const raw = input.value.trim();
    let v: number;
    try { v = evalNumber(raw, q(n, '.cv-unit').textContent ?? ''); } catch { input.value = last === null ? '' : fmtNum(last); return; }
    if (!Number.isFinite(v)) return;
    if (o.min !== undefined) v = Math.max(o.min, v);
    if (o.max !== undefined) v = Math.min(o.max, v);
    if (v !== last) change(v);
  };
  input.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter') { commit(); input.select(); }
    else if (e.key === 'Escape') { input.value = last === null ? '' : fmtNum(last); input.blur(); }
    else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      let v = last ?? 0;
      if (typing) try { const w = evalNumber(input.value, q(n, '.cv-unit').textContent ?? ''); if (Number.isFinite(w)) v = w; } catch { v = last ?? 0; }
      v += (o.step ?? 1) * (e.shiftKey ? 10 : 1) * (e.key === 'ArrowUp' ? 1 : -1);
      if (o.min !== undefined) v = Math.max(o.min, v);
      if (o.max !== undefined) v = Math.min(o.max, v);
      last = v;
      change(v);
      input.value = last === null ? '' : fmtNum(last);
    } else return;
    typing = false;
  });
  input.addEventListener('input', () => { typing = true; });
  input.addEventListener('change', commit);
  return {
    el: n,
    set: (v) => { last = v; setValue(input, v === null ? '' : fmtNum(v)); if (v === null && document.activeElement !== input) input.placeholder = '–'; },
    enable: (on) => setDisabled(input, !on),
  };
}

export const fmtNum = (v: number): string => String(Math.round(v * 1000) / 1000);

function evalNumber(src: string, unit = ''): number {
  const t = src.normalize('NFKC').replace(/\s+/g, ''), sfx = (/[a-z%°]+$/i.exec(t)?.[0] ?? '').toLowerCase(), u = unit.trim().toLowerCase();
  let s = t.slice(0, t.length - sfx.length);
  if (!s.includes('.') && /^[^,]*,[^,]*$/.test(s)) s = s.replace(',', '.');
  const k = !sfx || sfx === u ? 1 : sfx in UNIT_PT && u in UNIT_PT ? UNIT_PT[sfx as Units] / UNIT_PT[u as Units] : NaN;
  if (!Number.isFinite(k)) throw new Error('bad');
  let i = 0;
  const num = (): number => {
    if (s[i] === '(') { i++; const v = expr(); if (s[i++] !== ')') throw new Error('bad'); return v; }
    if (s[i] === '-') { i++; return -num(); }
    if (s[i] === '+') { i++; return num(); }
    const m = /^\d*\.?\d+(e[-+]?\d+)?/i.exec(s.slice(i));
    if (!m) throw new Error('bad');
    i += m[0].length;
    return Number(m[0]);
  };
  const term = (): number => { let v = num(); while (s[i] === '*' || s[i] === '/') { const op = s[i++], r = num(); v = op === '*' ? v * r : v / r; } return v; };
  const expr = (): number => { let v = term(); while (s[i] === '+' || s[i] === '-') { const op = s[i++], r = term(); v = op === '+' ? v + r : v - r; } return v; };
  const v = expr();
  if (i !== s.length) throw new Error('bad');
  return v * k;
}

export function slider(engine: Engine, label: string, min: number, max: number, change: (v: number) => void, o: { step?: number; unit?: string } = {}): Ctl<number> {
  const n = el(`<div class="cv-kit-slider"><span class="cv-pf-label"></span><input class="cv-slider" type="range" min="${min}" max="${max}" step="${o.step ?? 1}"><span class="cv-num"><input type="text" inputmode="decimal"><span class="cv-unit"></span></span></div>`);
  setText(q(n, '.cv-pf-label'), tr(label));
  setText(q(n, '.cv-unit'), o.unit ?? '');
  const r = q<HTMLInputElement>(n, 'input[type="range"]'), t = q<HTMLInputElement>(n, 'input[type="text"]');
  r.addEventListener('pointerdown', () => engine.beginGesture());
  const end = (): void => engine.endGesture();
  r.addEventListener('pointerup', end);
  r.addEventListener('pointercancel', end);
  r.addEventListener('input', () => change(Number(r.value)));
  t.addEventListener('keydown', (e) => { e.stopPropagation(); if (e.isComposing || e.keyCode === 229) return; if (e.key === 'Enter') t.blur(); });
  t.addEventListener('change', () => { let v: number; try { v = evalNumber(t.value, o.unit ?? ''); } catch { v = NaN; } if (!Number.isFinite(v)) { t.value = r.value; return; } const c = Math.min(max, Math.max(min, v)); r.value = String(c); t.value = fmtNum(c); change(c); });
  return { el: n, set: (v) => { const s = fmtNum(v); setValue(r, s); setValue(t, s); }, enable: (on) => { setDisabled(r, !on); setDisabled(t, !on); } };
}

/** Keeps a row of text segments on one line in every language: labels never wrap; when they do not fit, the segments
 *  first tighten (`is-tight`: less padding, 10 px type), then each gives up width with an ellipsis (`is-squeezed`),
 *  its full label still in its tooltip. Checked when the row is laid out, resized, or relabelled. */
function fitSeg(n: HTMLElement): void {
  let frame = 0;
  const over = (): boolean => n.scrollWidth > n.clientWidth + 1 || [...n.children].some((b) => b.scrollWidth > b.clientWidth + 1);
  const fit = (): void => {
    frame = 0;
    if (!n.isConnected || !n.clientWidth) return;
    setClass(n, 'is-squeezed', false); setClass(n, 'is-tight', false);
    if (!over()) return;
    setClass(n, 'is-tight', true);
    if (over()) setClass(n, 'is-squeezed', true);
  };
  const queue = (): void => { if (!frame) frame = requestAnimationFrame(fit); };
  new ResizeObserver(queue).observe(n);
  new MutationObserver(queue).observe(n, { childList: true, characterData: true, subtree: true });
}

export function seg(choices: ReadonlyArray<{ id: string; label: string; icon?: string }>, change: (id: string) => void, cls = ''): Ctl<string> {
  const n = el(`<div class="cv-seg ${cls}" role="group"></div>`);
  const bs = choices.map((c) => {
    const b = el<HTMLButtonElement>(`<button type="button">${c.icon ? icon(c.icon, 16) : ''}</button>`);
    b.title = tr(c.label);
    b.setAttribute('aria-label', tr(c.label));
    if (!c.icon) setText(b, tr(c.label));
    b.addEventListener('click', () => change(c.id));
    n.appendChild(b);
    return { id: c.id, b };
  });
  if (choices.some((c) => !c.icon)) fitSeg(n);
  return { el: n, set: (v) => { for (const x of bs) { setClass(x.b, 'is-on', x.id === v); x.b.setAttribute('aria-pressed', String(x.id === v)); } }, enable: (on) => { for (const x of bs) setDisabled(x.b, !on); } };
}

export function selectCtl(label: string, choices: ReadonlyArray<readonly [string, string]>, change: (id: string) => void, find?: { search: string; terms?: (id: string) => string }): Ctl<string> & { setChoices(c: ReadonlyArray<readonly [string, string]>): void; allow(ok: (id: string) => boolean): void } {
  const n = el('<label class="cv-props-field is-wide"><span class="cv-pf-label"></span><select class="cv-select"></select></label>');
  setText(q(n, '.cv-pf-label'), tr(label));
  const s = q<HTMLSelectElement>(n, 'select');
  let key = '';
  const fill = (c: ReadonlyArray<readonly [string, string]>): void => {
    const k = c.map((x) => x.join('\u0001')).join('\u0002');
    if (k === key) return;
    key = k;
    s.textContent = '';
    for (const [id, l] of c) { const o = document.createElement('option'); o.value = id; o.textContent = tr(l); s.appendChild(o); }
  };
  fill(choices);
  s.addEventListener('change', () => change(s.value));
  enhanceSelect(s, find ? { search: find.search, terms: find.terms } : {});
  if (!label) q(n, '.cv-pf-label').remove();
  const allow = (ok: (id: string) => boolean): void => { for (const o of Array.from(s.options)) { const off = !!o.value && !ok(o.value); if (o.disabled !== off) o.disabled = off; } };
  return { el: n, set: (v) => setValue(s, v), enable: (on) => setDisabled(s, !on), setChoices: fill, allow };
}

export function check(label: string, change: (v: boolean) => void): Ctl<boolean> {
  const n = el('<label class="cv-check"><input type="checkbox"><span></span></label>');
  setText(q(n, 'span'), tr(label));
  const c = q<HTMLInputElement>(n, 'input');
  c.addEventListener('change', () => change(c.checked));
  return { el: n, set: (v) => setChecked(c, v), enable: (on) => setDisabled(c, !on) };
}

export function iconButton(name: string, label: string, run: (ev: MouseEvent) => void, size = 16): HTMLButtonElement {
  const b = el<HTMLButtonElement>(`<button class="cv-icon-btn cv-kit-btn" type="button">${icon(name, size)}</button>`);
  b.title = tr(label);
  b.setAttribute('aria-label', tr(label));
  b.addEventListener('click', run);
  return b;
}

export function section(title: string): HTMLElement { const h = el('<div class="cv-kit-section"></div>'); setText(h, tr(title)); return h; }

export function row(...kids: HTMLElement[]): HTMLElement { const r = el('<div class="cv-kit-row"></div>'); r.append(...kids); return r; }

export function page(cls: string): HTMLElement { return el(`<div class="cv-kit-page ${cls}"></div>`); }

export function empty(text: string): HTMLElement { const p = el('<p class="cv-props-none"></p>'); setText(p, tr(text)); return p; }
