import type { Engine } from '../../../engine';
import { panelList, type PanelModule } from '../../../tools/registry';
import { el, setHidden, setText } from '../dom';
import { onLanguage, t } from '../host';
import type { OptionsBar } from '../options';

/**
 * A panel the library registers (Linked Palette, Brush Strokes), built from its option specs by the kit's options bar
 * builder: its hint first, as other panels show theirs, then its controls, kept in step with the engine on the next
 * frame after a change.
 */
export function registeredPanel(engine: Engine, bar: OptionsBar, p: PanelModule): HTMLElement {
  const body = el('<div class="cv-kit-page cv-xpanel"></div>');
  const hint = (p as PanelModule & { hint?: string }).hint;
  if (hint) {
    const note = el('<p class="cv-note cv-xpanel-hint"></p>');
    setText(note, t(hint));
    onLanguage(() => setText(note, t(hint)));
    body.appendChild(note);
  }
  const g = bar.build(p.options(engine), null);
  setHidden(g.node, false);
  g.node.classList.add('cv-xpanel-body');
  body.appendChild(g.node);
  let frame = 0;
  const sync = (): void => { if (!frame) frame = requestAnimationFrame(() => { frame = 0; for (const fn of g.sync) fn(); }); };
  for (const k of ['doc', 'selection', 'colors', 'options', 'active'] as const) engine.on(k, sync);
  for (const fn of g.sync) fn();
  return body;
}

/** Every registered panel, for a host that lists them in its dock: id, label, icon and the built body. */
export function registeredPanels(engine: Engine, bar: OptionsBar): Array<{ id: string; label: string; icon: string; body: HTMLElement }> {
  return panelList().map((p) => ({ id: p.id, label: p.label, icon: p.icon, body: registeredPanel(engine, bar, p) }));
}
