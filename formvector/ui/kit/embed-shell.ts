import { el, q, setHidden, setText } from './dom';
import { icon, t, type KitDialog, type KitMenuItem } from './host';
import { keyLabel } from './keys';

/** The windows and the popup menu of an embedded editor, all inside one element. */
export class EmbedShell {
  private readonly stack: HTMLElement[] = [];
  private readonly menus: HTMLElement[] = [];

  constructor(private readonly root: HTMLElement) {
    root.addEventListener('pointerdown', (e) => { if (e.target === root) this.closeMenu(); });
  }

  get dialogOpen(): boolean { return this.stack.length > 0; }
  get menuOpen(): boolean { return this.menus.length > 0; }

  dialog(title: string, width = 440): KitDialog {
    const stack = this.stack, root = this.root;
    const scrim = el('<div class="cv-kit fv-scrim" hidden><div class="fv-dialog" role="dialog" aria-modal="true" tabindex="-1"><div class="fv-dialog-head"><span class="fv-dialog-title"></span></div><div class="fv-dialog-body"></div><div class="fv-dialog-foot"></div></div></div>');
    const frame = q(scrim, '.fv-dialog'), head = q(scrim, '.fv-dialog-head'), name = q(scrim, '.fv-dialog-title'), body = q(scrim, '.fv-dialog-body'), foot = q(scrim, '.fv-dialog-foot');
    const x = el<HTMLButtonElement>(`<button class="cv-icon-btn" type="button">${icon('close', 16)}</button>`);
    x.title = t('Close');
    x.setAttribute('aria-label', t('Close'));
    head.appendChild(x);
    frame.style.width = `min(${width}px, calc(100vw - 32px))`;
    let last: Element | null = null, dx = 0, dy = 0;
    const d: KitDialog = {
      scrim, body, foot, onClose: null,
      get isOpen() { return !scrim.hidden; },
      open(focus) {
        if (!scrim.hidden) return;
        last = document.activeElement;
        root.appendChild(scrim);
        dx = dy = 0;
        frame.style.translate = '';
        setHidden(scrim, false);
        stack.push(scrim);
        const to = focus ?? body.querySelector<HTMLElement>('input, select, textarea') ?? foot.querySelector<HTMLElement>('.cv-btn-primary') ?? frame;
        to.focus({ preventScroll: true });
        if (to instanceof HTMLInputElement && ['text', 'number', 'search'].includes(to.type)) to.select();
      },
      close() {
        if (scrim.hidden) return;
        setHidden(scrim, true);
        const at = stack.indexOf(scrim);
        if (at >= 0) stack.splice(at, 1);
        d.onClose?.();
        if (last instanceof HTMLElement && last.isConnected) last.focus({ preventScroll: true });
      },
      setTitle(s) { setText(name, t(s)); frame.setAttribute('aria-label', t(s)); },
      button(label, kind, run) {
        const b = el<HTMLButtonElement>(`<button class="cv-btn${kind ? ` cv-btn-${kind}` : ''}" type="button"></button>`);
        setText(b, t(label));
        b.addEventListener('click', run);
        foot.appendChild(b);
        return b;
      },
      field(label, control) {
        const row = el('<label class="cv-field"><span></span></label>');
        setText(q(row, 'span'), t(label));
        row.appendChild(control);
        body.appendChild(row);
        return row;
      },
    };
    d.setTitle(title);
    x.addEventListener('click', () => d.close());
    scrim.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); d.close(); return; }
      if (e.key !== 'Tab') return;
      const stops = Array.from(frame.querySelectorAll<HTMLElement>('button, input, select, textarea, [tabindex="0"]')).filter((n) => !n.matches(':disabled') && n.offsetParent !== null);
      const first = stops[0], end = stops[stops.length - 1];
      if (!first) return;
      if (e.shiftKey ? document.activeElement === first : document.activeElement === end) { e.preventDefault(); (e.shiftKey ? end : first).focus(); }
    });
    head.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || (e.target as Element).closest('button')) return;
      const ox = e.clientX - dx, oy = e.clientY - dy;
      head.setPointerCapture(e.pointerId);
      const move = (ev: PointerEvent): void => { dx = ev.clientX - ox; dy = ev.clientY - oy; frame.style.translate = `${dx}px ${dy}px`; };
      const up = (): void => { head.removeEventListener('pointermove', move); head.removeEventListener('pointerup', up); head.removeEventListener('pointercancel', up); };
      head.addEventListener('pointermove', move);
      head.addEventListener('pointerup', up);
      head.addEventListener('pointercancel', up);
    });
    return d;
  }

  menu(items: KitMenuItem[], x: number, y: number): void {
    this.closeMenu();
    this.openMenu(items, 0, (w) => (x + w <= window.innerWidth - 4 ? x : Math.max(4, x - w)), y);
  }

  closeMenu(from = 0): boolean {
    const had = this.menus.length > from;
    for (const m of this.menus.splice(from)) m.remove();
    return had;
  }

  /** The arrows, Enter and Escape on the open menu; true when it took the key. */
  menuKey(e: KeyboardEvent): boolean {
    const depth = this.menus.length - 1, m = this.menus[depth];
    if (!m) return false;
    const rows = Array.from(m.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')), at = rows.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'ArrowDown') rows[(at + 1) % rows.length]?.focus();
    else if (e.key === 'ArrowUp') rows[(at - 1 + rows.length) % rows.length]?.focus();
    else if (e.key === 'ArrowRight' && rows[at]?.getAttribute('aria-haspopup')) { rows[at].click(); this.menus[depth + 1]?.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus(); }
    else if (e.key === 'ArrowLeft' && depth > 0) this.closeMenu(depth);
    else if (e.key === 'Escape') this.closeMenu(depth);
    else if (e.key === 'Enter' || e.key === ' ') rows[at]?.click();
    return true;
  }

  private openMenu(items: KitMenuItem[], depth: number, left: (w: number) => number, top: number): void {
    const m = el('<div class="cv-kit fv-menu" role="menu"></div>');
    for (const i of items) {
      if (i === '-') { m.appendChild(el('<div class="fv-menu-sep" role="separator"></div>')); continue; }
      const sub = 'items' in i, b = el<HTMLButtonElement>('<button class="fv-menu-item" type="button" role="menuitem"><span class="fv-menu-check"></span><span class="fv-menu-label"></span><span class="fv-menu-keys"></span></button>');
      setText(q(b, '.fv-menu-label'), i.label);
      const open = (): void => {
        if (!sub) return;
        const r = b.getBoundingClientRect();
        this.closeMenu(depth + 1);
        this.openMenu(i.items, depth + 1, (w) => (r.right + w <= window.innerWidth - 4 ? r.right - 2 : Math.max(4, r.left - w + 2)), r.top - 4);
      };
      if (sub) {
        b.setAttribute('aria-haspopup', 'menu');
        q(b, '.fv-menu-keys').innerHTML = icon('chevronRight', 12);
        b.addEventListener('click', open);
      } else {
        b.disabled = i.enabled === false;
        if (i.checked) q(b, '.fv-menu-check').innerHTML = icon('check', 14);
        setText(q(b, '.fv-menu-keys'), i.keys ? keyLabel(i.keys) : '');
        b.addEventListener('click', () => { this.closeMenu(); i.run(); });
      }
      b.addEventListener('pointerenter', () => { if (sub) open(); else this.closeMenu(depth + 1); });
      m.appendChild(b);
    }
    m.addEventListener('contextmenu', (e) => e.preventDefault());
    this.root.appendChild(m);
    this.menus.push(m);
    m.style.left = `${Math.round(left(m.offsetWidth))}px`;
    m.style.top = `${Math.round(Math.max(4, Math.min(top, window.innerHeight - m.offsetHeight - 4)))}px`;
  }
}
