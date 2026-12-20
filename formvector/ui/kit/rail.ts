import { cssColor, resolvePaint } from '../../engine/paint';
import type { Engine, Paint } from '../../engine';
import type { Tool } from '../../tools/registry';
import { besideRail, el, escapeHtml, isRtl, q, setAttr, setClass, setHidden, setHtml, setStyleVar, setText, setTitle } from './dom';
import { Dialog } from './dialog';
import { icon, onLanguage, overlayRoot, readStore, t, tf, writeStore } from './host';
import { fitOf } from './coherence';
import { keyLabel } from './keys';
import { patternThumb } from './pattern-thumb';
import { vlist } from '../../i18n/text';
import { rememberTool, slotTool, toolGroups, type ToolGroup } from './tool-groups';

const say = (english: string): string => escapeHtml(t(english));

/** The rail’s markup: the head (grip, the one-or-two-columns chevron, the title, the dock pin), the tool slots in a
 *  scroller with the menus’ more-below hint, Fill and Stroke, and the mode buttons. `extraModes` is markup for more
 *  buttons in the mode row (FormPath’s Change Screen Mode). */
export function railMarkup(extraModes = ''): string {
  return `<div class="cv-rail-head"><span class="cv-rail-grip" aria-hidden="true">${icon('grip', 14)}</span><button class="cv-rail-toggle" type="button" data-kit="tool-columns">${icon('chevronRight', 14)}</button><span class="cv-rail-title"></span><button class="cv-float-dock cv-rail-dock" type="button" hidden>${icon('pin', 14)}</button></div>`
    + '<div class="cv-rail-scroll"><div class="cv-rail-tools cv-menu-list"></div><div class="cv-menu-more" aria-hidden="true"><svg viewBox="0 0 12 8"><path d="M1.5 1.5 6 6l4.5-4.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg></div></div>'
    + `<div class="cv-colors"></div><div class="cv-rail-modes"><button class="cv-tool cv-mode-btn" type="button" data-kit="draw-mode" aria-label="${say('Drawing mode')}"></button>${extraModes}</div>`;
}

export function paintCss(p: Paint, engine?: Engine): string {
  const pp = engine?.doc ? resolvePaint(engine.doc, p) : p;
  if (pp.type === 'none') return 'linear-gradient(to top right, #fff calc(50% - 1px), #e03030 calc(50% - 1px), #e03030 calc(50% + 1px), #fff calc(50% + 1px))';
  if (pp.type === 'color') return cssColor(pp.color);
  if (pp.type === 'gradient' && pp.gradient.kind === 'freeform') {
    const pts = pp.gradient.points ?? [];
    if (!pts.length) return 'conic-gradient(from 30deg, #ffc400, #ff4081, #4078ff, #00c8aa, #ffc400)';
    const xs = pts.map((q) => q.x), ys = pts.map((q) => q.y), x0 = Math.min(...xs), y0 = Math.min(...ys), w = Math.max(1, Math.max(...xs) - x0), h = Math.max(1, Math.max(...ys) - y0);
    return [...pts.map((q) => `radial-gradient(circle at ${Math.round(((q.x - x0) / w) * 80 + 10)}% ${Math.round(((q.y - y0) / h) * 80 + 10)}%, ${cssColor(q.color)}, transparent 70%)`), cssColor(pts[0].color)].join(', ');
  }
  if (pp.type === 'gradient') {
    const stops = [...pp.gradient.stops].sort((a, b) => a.offset - b.offset).map((s) => `${cssColor(s.color, s.opacity)} ${Math.round(s.offset * 100)}%`).join(', ');
    return pp.gradient.kind === 'radial' ? `radial-gradient(circle, ${stops})` : `linear-gradient(${90 - pp.gradient.angle}deg, ${stops})`;
  }
  if (pp.type === 'pattern' && engine?.doc) { const thumb = patternThumb(engine.doc, pp.pattern); if (thumb) return thumb; }
  return 'repeating-conic-gradient(#999 0% 25%, #ddd 0% 50%) 50% / 8px 8px';
}

export class Rail {
  private readonly slots: Array<{ group: ToolGroup; node: HTMLButtonElement }> = [];
  private readonly flyout: HTMLElement;
  private readonly fill: HTMLButtonElement;
  private readonly stroke: HTMLButtonElement;
  private readonly modeBtn: HTMLButtonElement;
  private suppressClick = false;
  private box: HTMLElement;
  private hidden = new Set<string>((() => { try { const v = JSON.parse(readStore('railHidden') ?? '[]'); return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []; } catch { return []; } })());
  private editor: EditToolbar | null = null;

  private readonly scroll: HTMLElement;

  /** The tool rail in `rail`, an empty element (the kit writes `railMarkup()` into it) or one already holding it. */
  constructor(private readonly rail: HTMLElement, private readonly engine: Engine, opts: { extraModes?: string } = {}) {
    const root = rail;
    if (!root.querySelector('.cv-rail-tools')) root.insertAdjacentHTML('beforeend', railMarkup(opts.extraModes));
    root.classList.add('cv-rail', 'cv-kit-rail');
    if (!root.getAttribute('aria-label')) root.setAttribute('aria-label', t('Tools'));
    const box = q(root, '.cv-rail-tools');
    this.box = box;
    this.scroll = q(root, '.cv-rail-scroll');
    box.addEventListener('scroll', () => this.showMore(), { passive: true });
    this.flyout = el('<div class="cv-kit cv-flyout cv-kit-fly" role="menu" hidden></div>');
    overlayRoot().appendChild(this.flyout);
    const family = (order: number): number => (order < 20 ? 0 : order < 40 ? 1 : order < 50 ? 2 : order < 70 ? 3 : order < 85 ? 4 : 5);
    let lastFamily = -1;
    for (const group of toolGroups()) {
      const fam = family(group.tools[0].order);
      if (lastFamily !== -1 && fam !== lastFamily) box.appendChild(el('<span class="cv-rail-sep" aria-hidden="true"></span>'));
      lastFamily = fam;
      const many = group.tools.length > 1;
      const b = el<HTMLButtonElement>(`<button class="cv-tool${many ? ' has-group' : ''}" type="button" aria-haspopup="${many ? 'menu' : 'false'}"></button>`);
      b.addEventListener('click', () => { if (!this.suppressClick) engine.setTool(slotTool(group, engine.tool).id); this.suppressClick = false; });
      if (many) {
        let hold = 0;
        b.addEventListener('pointerdown', (e) => { if (e.button === 0) hold = window.setTimeout(() => { this.suppressClick = true; this.openFlyout(group, b); }, 350); });
        for (const ev of ['pointerup', 'pointerleave', 'pointercancel']) b.addEventListener(ev, () => window.clearTimeout(hold));
        b.addEventListener('contextmenu', (e) => { e.preventDefault(); this.openFlyout(group, b); });
      }
      box.appendChild(b);
      this.slots.push({ group, node: b });
    }
    const more = el<HTMLButtonElement>(`<button class="cv-tool cv-rail-more" type="button" title="${say('More tools and Edit Toolbar')}" aria-label="${say('More tools')}">${icon('more3', 18)}</button>`);
    more.addEventListener('click', () => this.openMore(more));
    box.appendChild(more);
    this.applyHidden();
    new ResizeObserver(() => this.reflow()).observe(box);
    document.addEventListener('pointerdown', (e) => { if (!this.flyout.hidden && !this.flyout.contains(e.target as Node)) this.closeFlyout(); }, true);
    document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing && e.keyCode !== 229 && !this.flyout.hidden) { e.preventDefault(); this.closeFlyout(); } }, true);

    const colors = q(root, '.cv-colors');
    colors.classList.add('cv-fs');
    colors.insertAdjacentHTML('beforeend',
      `<button class="cv-fs-slot cv-fs-fill" type="button" title="${say('Fill (double-click to choose a color)')}" aria-label="${say('Fill')}"><span class="cv-fs-paint"></span></button>` +
      `<button class="cv-fs-slot cv-fs-stroke" type="button" title="${say('Stroke (double-click to choose a color)')}" aria-label="${say('Stroke')}"><span class="cv-fs-paint"></span><span class="cv-fs-hole"></span></button>` +
      `<button class="cv-fs-swap" type="button" title="${escapeHtml(tf('Swap Fill and Stroke ({key})', { key: keyLabel('Shift+X') }))}" aria-label="${say('Swap Fill and Stroke')}">${icon('fillStrokeSwap', 12)}</button>` +
      `<button class="cv-fs-default" type="button" title="${escapeHtml(tf('Default Fill and Stroke ({key})', { key: 'D' }))}" aria-label="${say('Default Fill and Stroke')}">${icon('fillStrokeDefault', 12)}</button>`);
    const kinds = el(`<div class="cv-fs-kinds" role="group" aria-label="${say('Paint')}">
      <button type="button" data-kind="color" title="${escapeHtml(tf('Color ({key})', { key: ',' }))}" aria-label="${say('Color')}">${icon('paintColor', 14)}</button>
      <button type="button" data-kind="gradient" title="${escapeHtml(tf('Gradient ({key})', { key: '.' }))}" aria-label="${say('Gradient')}">${icon('paintGradient', 14)}</button>
      <button type="button" data-kind="none" title="${escapeHtml(tf('None ({key})', { key: '/' }))}" aria-label="${say('None')}">${icon('paintNone', 14)}</button></div>`);
    colors.after(kinds);
    this.fill = q<HTMLButtonElement>(colors, '.cv-fs-fill');
    this.stroke = q<HTMLButtonElement>(colors, '.cv-fs-stroke');
    this.fill.addEventListener('click', () => engine.setActiveSlot('fill'));
    this.stroke.addEventListener('click', () => engine.setActiveSlot('stroke'));
    for (const [b, slot] of [[this.fill, 'fill'], [this.stroke, 'stroke']] as const) b.addEventListener('dblclick', () => b.dispatchEvent(new CustomEvent('cv-pick-color', { bubbles: true, detail: slot })));
    q(colors, '.cv-fs-swap').addEventListener('click', () => engine.swapFillStroke());
    q(colors, '.cv-fs-default').addEventListener('click', () => engine.defaultFillStroke());
    kinds.addEventListener('click', (e) => {
      const k = (e.target as HTMLElement).closest<HTMLButtonElement>('button')?.dataset.kind;
      if (k) kinds.dispatchEvent(new CustomEvent('cv-paint-kind', { bubbles: true, detail: k }));
    });
    this.modeBtn = q<HTMLButtonElement>(root, '[data-kit="draw-mode"]');
    this.modeBtn.addEventListener('click', () => engine.update({ shapeMode: engine.options.shapeMode === 'normal' ? 'behind' : engine.options.shapeMode === 'behind' ? 'inside' : 'normal' }));
    engine.on('tool', () => this.sync());
    engine.on('options', () => { this.sync(); this.syncColors(); });
    engine.on('colors', () => this.syncColors());
    engine.on('selection', () => { this.syncColors(); this.queueFit(); });
    for (const k of ['doc', 'active', 'projects'] as const) engine.on(k, () => this.queueFit());
    onLanguage(() => { for (const { node } of this.slots) delete node.dataset.htmlKey; this.sync(); });
    this.sync();
    this.syncColors();
  }

  private applyHidden(): void {
    for (const { group, node } of this.slots) setHidden(node, this.hidden.has(group.key));
    let prevTool = false, pending: HTMLElement | null = null;
    for (const child of Array.from(this.box.children) as HTMLElement[]) {
      if (child.classList.contains('cv-rail-sep')) { setHidden(child, true); if (prevTool) pending = child; prevTool = false; continue; }
      if (child.classList.contains('cv-rail-more') || child.hidden) continue;
      if (pending) { setHidden(pending, false); pending = null; }
      prevTool = true;
    }
    this.reflow();
  }

  /** The tools box changed size or its shown slots (a resize, Edit Toolbar, a column change, floating or docking): the
   *  more-below hint follows. The column count is the person’s choice (rail-dock.ts), never this. */
  private reflow(): void {
    if (this.box.clientHeight > 0) this.showMore(true);
  }

  /** The menus’ "more below" fade and pill (styles/panels.css): shown while slots remain below, gone at the end. */
  private showMore(instant = false): void {
    const l = this.box, wrap = this.scroll;
    const more = l.scrollHeight - l.clientHeight - l.scrollTop > 1;
    if (more === wrap.classList.contains('has-more')) return;
    if (instant) setClass(wrap, 'no-fade', true);
    setClass(wrap, 'has-more', more);
    if (instant) { void getComputedStyle(wrap.lastElementChild ?? wrap).opacity; setClass(wrap, 'no-fade', false); }
  }

  /** Scrolls the active tool’s slot into the rail’s view (a tool picked by its key), within the rail only. */
  private reveal(node: HTMLElement): void {
    const l = this.box;
    if (l.scrollHeight <= l.clientHeight || node.hidden) return;
    const top = node.offsetTop, bottom = top + node.offsetHeight, pad = 24;
    if (top < l.scrollTop) l.scrollTop = Math.max(0, top - 4);
    else if (bottom > l.scrollTop + l.clientHeight - pad) l.scrollTop = bottom - l.clientHeight + pad;
  }

  setHiddenGroups(keys: Iterable<string>): void {
    this.hidden = new Set(keys);
    writeStore('railHidden', JSON.stringify([...this.hidden]));
    this.applyHidden();
  }

  private row(iconName: string, label: string, key: string, active: boolean, pick: () => void, tool?: Tool): void {
    const r = el<HTMLButtonElement>(`<button class="cv-flyout-item" role="menuitem" type="button">${icon(iconName, 18)}<span class="cv-flyout-label"></span><span class="cv-flyout-key"></span></button>`);
    setText(q(r, '.cv-flyout-label'), t(label));
    setText(q(r, '.cv-flyout-key'), keyLabel(key));
    setClass(r, 'is-active', active);
    const fit = tool ? fitOf(this.engine, tool) : null;
    setClass(r, 'is-dim', !!fit && !fit.ok);
    if (fit && !fit.ok) r.title = fit.hint;
    r.addEventListener('click', () => { this.closeFlyout(); pick(); });
    this.flyout.appendChild(r);
  }

  private place(anchor: HTMLElement): void {
    const r = anchor.getBoundingClientRect(), rail = this.box.getBoundingClientRect();
    this.flyout.style.visibility = 'hidden';
    this.flyout.hidden = false;
    const h = this.flyout.offsetHeight, w = this.flyout.offsetWidth;
    this.flyout.style.left = `${Math.round(besideRail(r, rail, w, isRtl(this.box)))}px`;
    this.flyout.style.top = `${Math.round(Math.max(4, Math.min(r.top, window.innerHeight - h - 4)))}px`;
    this.flyout.style.visibility = '';
  }

  private openMore(anchor: HTMLElement): void {
    this.flyout.textContent = '';
    for (const { group } of this.slots.filter((s) => this.hidden.has(s.group.key))) for (const x of group.tools) this.row(x.icon(this.engine), x.label, x.shortcut ?? '', false, () => this.engine.setTool(x.id), x);
    if (this.flyout.childElementCount) this.flyout.appendChild(el('<div class="cv-menu-sep"></div>'));
    this.row('sliders', 'Edit Toolbar...', '', false, () => { this.editor ??= new EditToolbar(); this.editor.show(this.slots.map((s) => s.group), this.hidden, (keys) => this.setHiddenGroups(keys)); });
    this.place(anchor);
  }

  private openFlyout(group: ToolGroup, slot: HTMLElement): void {
    this.flyout.textContent = '';
    for (const x of group.tools) this.row(x.icon(this.engine), x.label, x.shortcut ?? '', this.engine.tool === x.id, () => this.engine.setTool(x.id), x);
    this.place(slot);
  }

  private closeFlyout(): void { this.flyout.hidden = true; }

  private fitFrame = 0;
  private queueFit(): void { if (!this.fitFrame) this.fitFrame = requestAnimationFrame(() => { this.fitFrame = 0; this.sync(); }); }

  private sync(): void {
    rememberTool(this.engine);
    for (const { group, node } of this.slots) {
      const x: Tool = slotTool(group, this.engine.tool), key = x.icon(this.engine), fit = fitOf(this.engine, x);
      setHtml(node, icon(key, 20), `${x.id}:${key}`);
      if (node.getAttribute('aria-label') !== t(x.label)) node.setAttribute('aria-label', t(x.label));
      const named = x.shortcut ? tf('{tool} ({key})', { tool: t(x.label), key: keyLabel(x.shortcut) }) : t(x.label);
      const base = group.tools.length > 1 ? tf('{tool} · hold or right-click for more tools', { tool: named }) : named;
      setTitle(node, fit.ok ? base : `${base}\n${fit.hint}`);
      const on = group.tools.some((y) => y.id === this.engine.tool);
      if (on && !node.classList.contains('is-active')) this.reveal(node);
      setClass(node, 'is-active', on);
      setClass(node, 'is-dim', !fit.ok);
      const dis = String(!fit.ok);
      if (node.getAttribute('aria-disabled') !== dis) node.setAttribute('aria-disabled', dis);
    }
    const mode = this.engine.options.shapeMode;
    if (this.modeBtn) {
      setHtml(this.modeBtn, icon(mode === 'behind' ? 'pTransparency' : mode === 'inside' ? 'clipMask' : 'pAppearance', 18), mode);
      setTitle(this.modeBtn, tf('Drawing mode: {mode} ({key} cycles)', { key: keyLabel('Shift+D'), mode: t(mode === 'normal' ? 'Draw Normal' : mode === 'behind' ? 'Draw Behind' : 'Draw Inside') }));
      setAttr(this.modeBtn, 'aria-label', t('Drawing mode'));
      setClass(this.modeBtn, 'is-on', mode !== 'normal');
    }
  }

  private syncColors(): void {
    const e = this.engine;
    setStyleVar(q(this.fill, '.cv-fs-paint'), '--paint', paintCss(e.fillPaint, e));
    setStyleVar(q(this.stroke, '.cv-fs-paint'), '--paint', paintCss(e.strokePaint, e));
    setClass(this.fill, 'is-front', e.activeSlot === 'fill');
    setClass(this.stroke, 'is-front', e.activeSlot === 'stroke');
    const kinds = this.fill.parentElement?.nextElementSibling;
    const cur = e.activeSlot === 'fill' ? e.fillPaint : e.strokePaint;
    if (kinds) for (const b of Array.from(kinds.querySelectorAll<HTMLButtonElement>('button'))) setClass(b, 'is-on', b.dataset.kind === (cur.type === 'pattern' ? 'color' : cur.type));
  }
}

class EditToolbar extends Dialog {
  private readonly list = el('<div class="cv-edit-toolbar"></div>');
  private onChange: ((keys: Set<string>) => void) | null = null;
  constructor() {
    super('Edit Toolbar', 420);
    const note = el('<p class="cv-note"></p>');
    setText(note, t('Tools you hide stay one click away in the toolbar\'s ••• list.'));
    this.body.append(note, this.list);
    this.button('Done', 'primary', () => this.close());
  }
  show(groups: ToolGroup[], hidden: Set<string>, onChange: (keys: Set<string>) => void): void {
    this.onChange = onChange;
    this.list.textContent = '';
    const now = new Set(hidden);
    for (const g of groups) {
      const r = el('<label class="cv-edit-tool"><input type="checkbox"><span class="cv-edit-tool-name"></span><span class="cv-flyout-key"></span></label>');
      const box = r.querySelector('input') as HTMLInputElement;
      box.checked = !now.has(g.key);
      setText(r.querySelector('.cv-edit-tool-name') as HTMLElement, vlist(g.tools.map((x) => { const s = t(x.label); return s === x.label ? s.replace(/ Tool$/, '') : s; }), 'unit'));
      setText(r.querySelector('.cv-flyout-key') as HTMLElement, keyLabel(g.tools[0].shortcut ?? ''));
      box.addEventListener('change', () => { if (box.checked) now.delete(g.key); else now.add(g.key); this.onChange?.(new Set(now)); });
      this.list.appendChild(r);
    }
    this.open();
  }
}
