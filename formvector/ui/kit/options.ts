import type { Engine, ToolId } from '../../engine';
import { toolList, type OptionSpec } from '../../tools/registry';
import { el, q, setChecked, setClass, setHidden, setText, setValue } from './dom';
import { enhanceSelect, icon, observeSize, t } from './host';
import { fitOf } from './coherence';

export interface OptionGroup { node: HTMLElement; sync: Array<() => void> }
type Group = OptionGroup;

/** A control's words in the current language, for a host that does not translate the page's text itself. */
function inLanguage(spec: OptionSpec): OptionSpec {
  const named = <T extends { label: string }>(list: readonly T[]): T[] => list.map((c) => ({ ...c, label: t(c.label) }));
  if (spec.kind === 'title') return { ...spec, text: t(spec.text) };
  if (spec.kind === 'segment') return { ...spec, label: spec.label && t(spec.label), choices: named(spec.choices) };
  if (spec.kind === 'select') { const live = spec.live; return { ...spec, label: t(spec.label), choices: named(spec.choices), ...(live ? { live: () => named(live()) } : {}) }; }
  if (spec.kind === 'tiles') return { ...spec, label: t(spec.label), empty: spec.empty && t(spec.empty), items: () => named(spec.items()) };
  return { ...spec, label: t(spec.label) };
}

/** The tool options bar: one group per tool, built once and shown by the tool in use; the scroll edges, and the hint
 *  (with its Convert button) when the tool cannot act on the drawing. `fitHint: false` leaves the hint out;
 *  `translate: true` puts the labels in the library's language, where the host does not. */
export class OptionsBar {
  private readonly groups = new Map<ToolId, Group>();
  private frame = 0;
  private readonly fit = el('<span class="cv-opt-fit" role="status" hidden><span class="cv-opt-fit-text"></span><button class="cv-btn cv-btn-ghost cv-opt-fit-do" type="button" hidden></button></span>');
  private fitRun: (() => void) | null = null;

  constructor(private readonly root: HTMLElement, private readonly engine: Engine, private readonly opts: { fitHint?: boolean; translate?: boolean } = {}) {
    for (const tool of toolList()) {
      const g = this.build(tool.options?.(engine) ?? [{ kind: 'title', text: tool.label } as OptionSpec], () => tool.icon(engine));
      this.groups.set(tool.id, g);
      root.appendChild(g.node);
    }
    if (opts.fitHint !== false) root.appendChild(this.fit);
    q(this.fit, '.cv-opt-fit-do').addEventListener('click', () => this.fitRun?.());
    engine.on('selection', () => this.queue());

    const edge = (side: 'start' | 'end'): HTMLButtonElement => {
      const b = el<HTMLButtonElement>(`<button class="cv-options-edge is-${side}" type="button" tabindex="-1" aria-label="${t(side === 'start' ? 'Earlier settings' : 'More settings')}" hidden>${icon(side === 'start' ? 'chevronLeft' : 'chevronRight', 14)}</button>`);
      b.addEventListener('click', () => root.scrollBy({ left: (side === 'start' ? -1 : 1) * root.clientWidth * 0.7, behavior: 'smooth' }));
      root.parentElement?.appendChild(b);
      return b;
    };
    this.edges = [edge('start'), edge('end')];
    root.addEventListener('wheel', (e) => {
      if (root.scrollWidth <= root.clientWidth || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
      e.preventDefault();
      root.scrollLeft += e.deltaY;
    }, { passive: false });
    root.addEventListener('scroll', () => this.syncEdges(), { passive: true });
    observeSize(root, () => this.syncEdges());
    engine.on('tool', () => this.show());
    for (const k of ['options', 'active', 'colors', 'doc'] as const) engine.on(k, () => this.queue());
    this.show();
  }

  private queue(): void {
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => { this.frame = 0; this.refresh(); });
  }

  build(given: readonly OptionSpec[], titleIcon: (() => string) | null): Group {
    const specs = this.opts.translate ? given.map(inLanguage) : given;
    const node = el('<div class="cv-opt-group" hidden></div>');
    const sync: Array<() => void> = [];
    for (const spec of specs) {
      const before = node.children.length;
      if (spec.kind === 'title' && !titleIcon) {
        const n = el('<span class="cv-opt-title cv-opt-heading"></span>');
        setText(n, spec.text);
        node.appendChild(n);
      } else if (spec.kind === 'title') {
        if (!titleIcon) continue;
        const n = el('<span class="cv-opt-title cv-opt-tool" role="img"></span>');
        n.setAttribute('aria-label', spec.text);
        n.title = spec.text;
        let shown = '';
        const paint = (): void => { const name = titleIcon(); if (name !== shown) { shown = name; n.innerHTML = icon(name, 18); } };
        paint();
        sync.push(paint);
        node.appendChild(n);
      } else if (spec.kind === 'segment') {
        const n = el('<div class="cv-opt"><span class="cv-opt-label"></span><div class="cv-seg" role="group"></div></div>');
        setText(q(n, '.cv-opt-label'), spec.label ?? '');
        const seg = q(n, '.cv-seg');
        const buttons = spec.choices.map((c) => {
          const b = el<HTMLButtonElement>('<button type="button"></button>');
          setText(b, c.label);
          b.addEventListener('click', () => spec.set(c.id));
          seg.appendChild(b);
          return { id: c.id, b };
        });
        sync.push(() => { const v = spec.get(); for (const x of buttons) setClass(x.b, 'is-active', x.id === v); });
        node.appendChild(n);
      } else if (spec.kind === 'range') {
        const n = el(`<label class="cv-opt"><span></span><input type="range" min="${spec.min}" max="${spec.max}" step="${spec.step ?? 1}"><input class="cv-num" type="number" min="${spec.min}" max="${spec.max}" step="${spec.step ?? 1}"><span class="cv-opt-unit"></span></label>`);
        setText(q(n, 'span'), spec.label);
        setText(q(n, '.cv-opt-unit'), spec.unit ?? '');
        const range = q<HTMLInputElement>(n, 'input[type="range"]');
        const num = q<HTMLInputElement>(n, 'input[type="number"]');
        range.addEventListener('input', () => spec.set(Number(range.value)));
        num.addEventListener('change', () => { const v = num.value.trim() ? Number(num.value) : NaN; if (Number.isFinite(v)) spec.set(Math.min(spec.max, Math.max(spec.min, v))); else num.value = String(Math.round(spec.get() * 100) / 100); num.blur(); });
        num.addEventListener('keydown', (e) => { e.stopPropagation(); if (e.key === 'Enter') num.blur(); });
        sync.push(() => { const v = String(Math.round(spec.get() * 100) / 100); setValue(range, v); setValue(num, v); });
        node.appendChild(n);
      } else if (spec.kind === 'select') {
        const n = el('<label class="cv-opt"><span></span><select class="cv-opt-select"></select></label>');
        setText(q(n, 'span'), spec.label);
        const box = q<HTMLSelectElement>(n, 'select');
        for (const c of spec.choices) { const o = document.createElement('option'); o.value = c.id; o.textContent = c.label; box.appendChild(o); }
        box.addEventListener('change', () => spec.set(box.value));
        box.addEventListener('keydown', (e) => e.stopPropagation());
        enhanceSelect(box, spec.search ? { search: spec.search, terms: spec.terms } : {});
        sync.push(() => {
          const list = spec.live?.();
          if (list) {
            while (box.options.length > list.length) box.remove(box.options.length - 1);
            list.forEach((c, i) => { const o = box.options[i] ?? box.appendChild(document.createElement('option')); if (o.getAttribute('value') !== c.id) o.value = c.id; if (o.textContent !== c.label) o.textContent = c.label; });
          }
          const v = spec.get();
          if (box.value !== v) box.value = v;
        });
        node.appendChild(n);
      } else if (spec.kind === 'toggle') {
        const n = el('<label class="cv-opt"><input type="checkbox"><span></span></label>');
        setText(q(n, 'span'), spec.label);
        const box = q<HTMLInputElement>(n, 'input');
        box.addEventListener('change', () => spec.set(box.checked));
        sync.push(() => setChecked(box, spec.get()));
        node.appendChild(n);
      } else if (spec.kind === 'color') {
        const n = el('<label class="cv-opt cv-opt-color"><span></span><input type="color"></label>');
        setText(q(n, 'span'), spec.label);
        const inp = q<HTMLInputElement>(n, 'input'), hex = (c: { r: number; g: number; b: number }): string => '#' + [c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
        inp.setAttribute('aria-label', spec.label);
        inp.addEventListener('input', () => { const v = inp.value; spec.set({ r: parseInt(v.slice(1, 3), 16), g: parseInt(v.slice(3, 5), 16), b: parseInt(v.slice(5, 7), 16) }); });
        sync.push(() => { const want = hex(spec.get()); if (inp.value !== want) inp.value = want; });
        node.appendChild(n);
      } else if (spec.kind === 'number') {
        const n = el(`<label class="cv-opt"><span></span><input class="cv-num" type="number" step="${spec.step ?? 1}"${spec.min !== undefined ? ` min="${spec.min}"` : ''}${spec.max !== undefined ? ` max="${spec.max}"` : ''}><span class="cv-opt-unit"></span></label>`);
        setText(q(n, 'span'), spec.label);
        setText(q(n, '.cv-opt-unit'), spec.unit ?? '');
        const box = q<HTMLInputElement>(n, 'input');
        let committed = '';
        const commit = (): void => {
          if (box.value === committed) return;
          committed = box.value;
          const v = Number(box.value);
          if (box.value !== '' && Number.isFinite(v)) spec.set(v);
        };
        box.addEventListener('change', commit);
        box.addEventListener('keydown', (e) => { e.stopPropagation(); if (e.isComposing || e.keyCode === 229) return; if (e.key === 'Enter') { commit(); box.blur(); } else if (e.key === 'Escape') { box.value = committed; box.blur(); } });
        sync.push(() => {
          const v = spec.get(), text = v === null ? '' : String(Math.round(v * 100) / 100);
          if (document.activeElement === box) return;
          if (box.value !== text) box.value = text;
          committed = text;
        });
        node.appendChild(n);
      } else if (spec.kind === 'readout') {
        const n = el('<span class="cv-opt"><span></span><span class="cv-readout"></span></span>');
        setText(q(n, 'span'), spec.label);
        const out = q(n, '.cv-readout');
        sync.push(() => setText(out, spec.get()));
        node.appendChild(n);
      } else if (spec.kind === 'tiles') {
        const n = el('<div class="cv-opt cv-opt-tiles"><span class="cv-opt-label"></span><div class="cv-tiles" role="listbox"></div><p class="cv-note cv-tiles-empty" hidden></p></div>');
        setText(q(n, '.cv-opt-label'), spec.label);
        const box = q(n, '.cv-tiles'), empty = q(n, '.cv-tiles-empty');
        box.setAttribute('aria-label', spec.label);
        setText(empty, spec.empty ?? '');
        box.addEventListener('click', (e) => { const b = (e.target as HTMLElement).closest<HTMLButtonElement>('button[data-id]'); if (b?.dataset.id) spec.set(b.dataset.id); });
        const shown = new Map<string, { b: HTMLButtonElement; svg: string; label: string }>();
        sync.push(() => {
          const list = spec.items(), cur = spec.get(), keep = new Set(list.map((x) => x.id));
          for (const [id, x] of shown) if (!keep.has(id)) { x.b.remove(); shown.delete(id); }
          list.forEach((x, i) => {
            let s = shown.get(x.id);
            if (!s) { const b = el<HTMLButtonElement>('<button class="cv-tile" type="button" role="option"></button>'); b.dataset.id = x.id; s = { b, svg: '', label: '' }; shown.set(x.id, s); }
            if (s.svg !== x.svg) { s.b.innerHTML = x.svg; s.svg = x.svg; }
            if (s.label !== x.label) { s.b.title = x.label; s.b.setAttribute('aria-label', x.label); s.label = x.label; }
            if (box.children[i] !== s.b) box.insertBefore(s.b, box.children[i] ?? null);
            setClass(s.b, 'is-on', x.id === cur);
            s.b.setAttribute('aria-selected', String(x.id === cur));
          });
          setHidden(empty, !!list.length || !spec.empty);
        });
        node.appendChild(n);
      } else if (spec.compact && spec.icon) {
        const prev = node.lastElementChild;
        if (!prev?.classList.contains('cv-opt-icon')) node.appendChild(el('<span class="cv-opt-sep" aria-hidden="true"></span>'));
        const n = el<HTMLButtonElement>(`<button class="cv-opt-icon" type="button">${icon(spec.icon, 18)}</button>`);
        n.title = spec.label;
        n.setAttribute('aria-label', spec.label);
        n.addEventListener('click', () => spec.run());
        node.appendChild(n);
      } else {
        const n = el<HTMLButtonElement>(`<button class="cv-btn cv-btn-ghost" type="button">${spec.icon ? icon(spec.icon, 14) : ''}<span class="cv-btn-label"></span></button>`);
        setText(q(n, '.cv-btn-label'), spec.label);
        n.addEventListener('click', () => spec.run());
        node.appendChild(n);
      }

      const when = spec.when;
      if (when) {
        const added = Array.from(node.children).slice(before) as HTMLElement[];
        sync.push(() => { const on = when(); for (const a of added) setHidden(a, !on); });
      }
    }
    return { node, sync };
  }

  private show(): void {
    for (const [id, g] of this.groups) setHidden(g.node, id !== this.engine.tool);
    this.root.scrollLeft = 0;
    this.refresh();
    this.syncEdges();
  }

  private readonly edges: HTMLButtonElement[];

  private syncEdges(): void {
    const r = this.root, max = r.scrollWidth - r.clientWidth, box = r.getBoundingClientRect();
    const [start, end] = this.edges;
    setHidden(start, !(max > 1 && r.scrollLeft > 1));
    setHidden(end, !(max > 1 && r.scrollLeft < max - 1));
    for (const b of this.edges) {
      if (b.hidden) continue;
      const top = `${Math.round(box.top)}px`, h = `${Math.round(box.height)}px`, x = b === start ? `${Math.round(box.left)}px` : `${Math.round(box.right - b.offsetWidth)}px`;
      if (b.style.top !== top) b.style.top = top;
      if (b.style.height !== h) b.style.height = h;
      if (b.style.left !== x) b.style.left = x;
    }
  }

  private refresh(): void {
    const g = this.groups.get(this.engine.tool);
    if (g) for (const fn of g.sync) fn();
    if (this.opts.fitHint === false) return;
    const tool = toolList().find((x) => x.id === this.engine.tool), fit = tool ? fitOf(this.engine, tool) : null;
    setHidden(this.fit, !fit || fit.ok);
    setText(q(this.fit, '.cv-opt-fit-text'), fit && !fit.ok ? fit.hint : '');
    const btn = q<HTMLButtonElement>(this.fit, '.cv-opt-fit-do');
    setHidden(btn, !fit?.convert);
    setText(btn, fit?.convert?.label ?? '');
    this.fitRun = fit?.convert?.run ?? null;
  }

  /** The option bar’s hint for the tool in use, shown again (a press with a tool that cannot act here). */
  flashHint(): void {
    if (this.fit.hidden) return;
    setClass(this.fit, 'is-flash', false);
    void this.fit.offsetWidth;
    setClass(this.fit, 'is-flash', true);
  }
}
