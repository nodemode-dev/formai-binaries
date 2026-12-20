import { kit, type KitDialog } from './host';

/** A kit window on the app’s own dialog shell (`KitHost.dialog`): the app keeps its frame, moving, remembered values
 *  and focus rules, and the kit fills the body and the buttons. */
export class Dialog {
  protected readonly shell: KitDialog;
  readonly scrim: HTMLElement;
  readonly body: HTMLElement;
  readonly foot: HTMLElement;

  constructor(title: string, width = 440) {
    this.shell = kit().dialog(title, width);
    this.scrim = this.shell.scrim;
    this.body = this.shell.body;
    this.foot = this.shell.foot;
    this.scrim.classList.add('cv-kit');
  }

  get isOpen(): boolean { return this.shell.isOpen; }
  get onClose(): (() => void) | null { return this.shell.onClose; }
  set onClose(fn: (() => void) | null) { this.shell.onClose = fn; }
  open(focus?: HTMLElement | null): void { this.shell.open(focus); }
  close(): void { this.shell.close(); }
  setTitle(title: string): void { this.shell.setTitle(title); }
  button(label: string, kind: '' | 'primary' | 'ghost' | 'danger', run: () => void): HTMLButtonElement { return this.shell.button(label, kind, run); }
  field(label: string, control: HTMLElement): HTMLElement { return this.shell.field(label, control); }
}

/** Asks for a name in a small kit window; null when cancelled. */
export function promptName(title: string, value: string, okLabel = 'OK'): Promise<string | null> {
  const d = new Dialog(title, 360);
  const input = document.createElement('input');
  input.type = 'text';
  input.className = 'cv-input';
  input.value = value;
  d.field('Name', input);
  return new Promise((resolve) => {
    let done = false;
    const finish = (v: string | null): void => { if (done) return; done = true; resolve(v); };
    d.onClose = () => finish(null);
    d.button('Cancel', 'ghost', () => d.close());
    d.button(okLabel, 'primary', () => { const v = input.value.trim(); finish(v || null); d.close(); });
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); const v = input.value.trim(); finish(v || null); d.close(); } });
    d.open(input);
  });
}
