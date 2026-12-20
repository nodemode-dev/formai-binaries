export { isMac } from '../platform';

export interface PatchListOptions<T> {
  key: (item: T) => string;
  create: (item: T) => HTMLElement;
  update: (node: HTMLElement, item: T) => void;
}

/** Reconciles `container`’s children with `items` by key: nodes are updated in place, made when new, removed when
 *  gone, and moved only where the order differs, so scroll, focus and input survive. */
export function patchList<T>(container: HTMLElement, items: T[], opts: PatchListOptions<T>): void {
  const byKey = new Map<string, HTMLElement>();
  for (const child of Array.from(container.children)) {
    const k = (child as HTMLElement).dataset.key;
    if (k !== undefined) byKey.set(k, child as HTMLElement);
  }
  let cursor: Element | null = container.firstElementChild;
  const seen = new Set<string>();
  for (const item of items) {
    const k = opts.key(item);
    seen.add(k);
    let node = byKey.get(k);
    if (node) opts.update(node, item);
    else { node = opts.create(item); node.dataset.key = k; }
    if (node !== cursor) container.insertBefore(node, cursor);
    else cursor = cursor.nextElementSibling;
  }
  for (const [k, node] of byKey) if (!seen.has(k)) node.remove();
}

export function setText(node: Element | null, text: string): void { if (node && node.textContent !== text) node.textContent = text; }

export function setClass(node: Element | null, cls: string, on: boolean): void {
  if (node && node.classList.contains(cls) !== on) node.classList.toggle(cls, on);
}

export function el<T extends HTMLElement = HTMLElement>(html: string): T {
  const t = document.createElement('template');
  t.innerHTML = html.trim();
  return document.adoptNode(t.content.firstElementChild as T);
}

export function q<T extends Element = HTMLElement>(root: ParentNode, sel: string): T {
  const n = root.querySelector(sel);
  if (!n) throw new Error(`missing element: ${sel}`);
  return n as T;
}

export function setHidden(node: HTMLElement, hidden: boolean): void { if (node.hidden !== hidden) node.hidden = hidden; }
export function setDisabled(node: HTMLButtonElement | HTMLInputElement | HTMLSelectElement, disabled: boolean): void { if (node.disabled !== disabled) node.disabled = disabled; }
export function setTitle(node: HTMLElement, title: string): void { if (node.title !== title) node.title = title; }
export function setStyleVar(node: HTMLElement, name: string, value: string): void { if (node.style.getPropertyValue(name) !== value) node.style.setProperty(name, value); }
export function setValue(node: HTMLInputElement | HTMLSelectElement, value: string): void { if (node.value !== value && document.activeElement !== node) node.value = value; }
export function setChecked(node: HTMLInputElement, on: boolean): void { if (node.checked !== on) node.checked = on; }
export function setAttr(node: Element, name: string, value: string): void { if (node.getAttribute(name) !== value) node.setAttribute(name, value); }

/** Whether the element lays out right to left (the page's `dir`, or one set on an ancestor). */
export function isRtl(node: Element): boolean { return getComputedStyle(node).direction === 'rtl'; }

/** The left edge for a popup `w` wide beside the rail: on the inline-end side of the rail (right in LTR, left in RTL),
 *  on the other side when that one has no room, and always inside the window. */
export function besideRail(anchor: DOMRect, rail: DOMRect, w: number, rtl: boolean, gap = 4): number {
  const after = Math.max(anchor.right, rail.right) + gap, before = Math.min(anchor.left, rail.left) - gap - w, max = window.innerWidth - w - gap;
  const fitsAfter = after <= max, fitsBefore = before >= gap;
  const x = rtl ? (fitsBefore || !fitsAfter ? before : after) : (fitsAfter || !fitsBefore ? after : before);
  return Math.max(gap, Math.min(max, x));
}

/** A name the person typed is marked translate=no, so the page translator of the app leaves it as typed. */
export function setOwnText(node: Element, text: string, own: boolean): void {
  const flip = node.hasAttribute('translate') !== own;
  if (flip && own) node.setAttribute('translate', 'no');
  else if (flip) node.removeAttribute('translate');
  if (flip || node.textContent !== text) node.textContent = text;
}

export function setHtml(node: Element, html: string, key: string): void {
  const n = node as HTMLElement;
  if (n.dataset.htmlKey === key) return;
  n.dataset.htmlKey = key;
  const t = document.createElement('template');
  t.innerHTML = html;
  n.replaceChildren(t.content);
}

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c] ?? c);
}
