import type { Engine } from '../../../engine';
import { toolHost } from '../../../tools/registry';
import { kit, t, tf, type KitMenuCommand, type KitMenuItem } from '../host';

type Row = { id: string; label: string | (() => string); keys?: string; enabled?: () => boolean; run?: () => void };

/**
 * FormPath’s right-click menu of the Layers panel, in the kit so every app has it. Each row runs the host’s command of
 * the same id when the host has one (`KitHost.commands`: FormPath’s Cut with the system clipboard, its Move and New
 * Symbol dialogs, Collect for Export), else the kit’s own on the library engine; a row neither has is left out.
 * `keys` are canonical combos (`Mod+Z`, `Shift+Mod+G`) for the host’s menu to show in its own way.
 */
export function layerMenuItems(engine: Engine): KitMenuItem[] {
  const e = engine, has = (): boolean => !!e.current, sel = (): boolean => !!e.current?.selection.size;
  const kindSel = (k: string): boolean => e.selected().some((n) => n.kind === k);
  const many = (): boolean => (e.current?.selection.size ?? 0) > 1;
  const dialog = (id: string) => () => toolHost.run(id);
  const step = (dir: 1 | -1): void => {
    const p = e.current;
    if (!p) return;
    const flat = p.doc.layers.flatMap((l) => (l.hidden || l.locked ? [] : l.children.filter((c) => !c.hidden && !c.locked)));
    const cur = e.targetIds()[0], i = flat.findIndex((n) => n.id === cur), next = flat[Math.max(0, Math.min(flat.length - 1, i + dir))];
    if (next) e.select([next.id]);
  };
  const rows: Record<string, Row> = {
    undo: { id: 'undo', label: () => (e.current?.history.undoName ? tf('Undo {action}', { action: t(e.current.history.undoName) }) : t('Undo')), keys: 'Mod+Z', enabled: () => !!e.current?.history.canUndo, run: () => e.undo() },
    redo: { id: 'redo', label: () => (e.current?.history.redoName ? tf('Redo {action}', { action: t(e.current.history.redoName) }) : t('Redo')), keys: 'Shift+Mod+Z', enabled: () => !!e.current?.history.canRedo, run: () => e.redo() },
    cut: { id: 'cut', label: 'Cut', keys: 'Mod+X', enabled: sel, run: () => e.cut() },
    copy: { id: 'copy', label: 'Copy', keys: 'Mod+C', enabled: sel, run: () => e.copy() },
    paste: { id: 'paste', label: 'Paste', keys: 'Mod+V', enabled: () => has() && !!e.clipboard, run: () => e.paste() },
    'paste-in-place': { id: 'paste-in-place', label: 'Paste in Place', keys: 'Shift+Mod+V', enabled: () => has() && !!e.clipboard, run: () => e.paste('in_place') },
    delete: { id: 'delete', label: 'Delete', keys: 'Delete', enabled: sel, run: () => e.deleteSelection() },
    group: { id: 'group', label: 'Group', keys: 'Mod+G', enabled: sel, run: () => e.group() },
    ungroup: { id: 'ungroup', label: 'Ungroup', keys: 'Shift+Mod+G', enabled: () => kindSel('group'), run: () => e.ungroup() },
    'ungroup-all': { id: 'ungroup-all', label: 'Ungroup All', enabled: () => kindSel('group'), run: () => e.ungroupAll() },
    isolate: { id: 'isolate', label: 'Isolate Selected Group', enabled: () => kindSel('group'), run: () => { const g = e.selected().find((n) => n.kind === 'group'); if (g) e.isolate(g.id); } },
    'transform-again': { id: 'transform-again', label: 'Transform Again', keys: 'Mod+D', enabled: () => sel() && !!e.lastTransform, run: () => e.transformAgain() },
    'move-dialog': { id: 'move-dialog', label: 'Move...', keys: 'Shift+Mod+M', enabled: sel },
    'rotate-dialog': { id: 'rotate-dialog', label: 'Rotate...', enabled: sel, run: dialog('rotate-dialog') },
    'reflect-dialog': { id: 'reflect-dialog', label: 'Reflect...', enabled: sel, run: dialog('reflect-dialog') },
    'scale-dialog': { id: 'scale-dialog', label: 'Scale...', enabled: sel, run: dialog('scale-dialog') },
    'shear-dialog': { id: 'shear-dialog', label: 'Shear...', enabled: sel, run: dialog('shear-dialog') },
    'transform-each': { id: 'transform-each', label: 'Transform Each...', keys: 'Alt+Shift+Mod+D', enabled: sel },
    'reset-bounding-box': { id: 'reset-bounding-box', label: 'Reset Bounding Box', enabled: () => e.selected().some((n) => n.bbox !== undefined), run: () => e.resetBoundingBox() },
    'bring-to-front': { id: 'bring-to-front', label: 'Bring to Front', keys: 'Shift+Mod+]', enabled: sel, run: () => e.arrange('bring_to_front') },
    'bring-forward': { id: 'bring-forward', label: 'Bring Forward', keys: 'Mod+]', enabled: sel, run: () => e.arrange('bring_forward') },
    'send-backward': { id: 'send-backward', label: 'Send Backward', keys: 'Mod+[', enabled: sel, run: () => e.arrange('send_backward') },
    'send-to-back': { id: 'send-to-back', label: 'Send to Back', keys: 'Shift+Mod+[', enabled: sel, run: () => e.arrange('send_to_back') },
    'send-to-layer': { id: 'send-to-layer', label: 'Send to Current Layer', enabled: sel, run: () => e.moveToLayer(e.activeLayer) },
    'select-above': { id: 'select-above', label: 'Next Object Above', keys: 'Alt+Mod+]', enabled: sel, run: () => step(1) },
    'select-below': { id: 'select-below', label: 'Next Object Below', keys: 'Alt+Mod+[', enabled: sel, run: () => step(-1) },
    'make-clip': { id: 'make-clip', label: 'Make Clipping Mask', keys: 'Mod+7', enabled: many, run: () => e.makeClip() },
    'release-clip': { id: 'release-clip', label: 'Release Clipping Mask', keys: 'Alt+Mod+7', enabled: () => e.selected().some((n) => n.kind === 'group' && n.clip), run: () => e.releaseClip() },
    'compound-make': { id: 'compound-make', label: 'Make Compound Path', keys: 'Mod+8', enabled: sel, run: () => e.makeCompound() },
    'create-outlines': { id: 'create-outlines', label: 'Create Outlines', keys: 'Shift+Mod+O', enabled: () => kindSel('text') },
    'outline-stroke': { id: 'outline-stroke', label: 'Outline Stroke', enabled: sel, run: () => e.pathOp('outline_stroke', {}) },
    'expand-appearance': { id: 'expand-appearance', label: 'Expand Appearance', enabled: sel, run: () => e.expand('appearance') },
    'collect-layer': { id: 'collect-layer', label: 'Collect in New Layer', enabled: sel, run: () => e.collectInNewLayer() },
    'new-symbol': { id: 'new-symbol', label: 'New Symbol...', keys: 'F8', enabled: () => sel() && !e.symbolSession },
    'collect-single': { id: 'collect-single', label: 'Collect for Export as Single Asset', enabled: sel },
    'collect-multiple': { id: 'collect-multiple', label: 'Collect for Export as Multiple Assets', enabled: sel },
  };
  const own = kit().commands ?? {};
  const cmd = (id: string): KitMenuCommand | null => {
    const r = rows[id], run = own[id] ?? r?.run;
    if (!r || !run) return null;
    return { id, label: typeof r.label === 'function' ? r.label() : t(r.label), keys: r.keys, enabled: r.enabled ? r.enabled() : true, run };
  };
  const list = (ids: Array<string | '-'>): KitMenuItem[] => {
    const out: KitMenuItem[] = [];
    for (const id of ids) {
      if (id === '-') { if (out.length && out[out.length - 1] !== '-') out.push('-'); continue; }
      const c = cmd(id);
      if (c) out.push(c);
    }
    while (out[out.length - 1] === '-') out.pop();
    return out;
  };
  const sub = (label: string, ids: Array<string | '-'>): KitMenuItem[] => { const items = list(ids); return items.length ? [{ label: t(label), items }] : []; };
  return [
    ...list(['undo', 'redo', '-', 'cut', 'copy', 'paste', 'paste-in-place', '-', 'group', 'ungroup', 'ungroup-all', 'isolate', '-']),
    ...sub('Transform', ['transform-again', '-', 'move-dialog', 'rotate-dialog', 'reflect-dialog', 'scale-dialog', 'shear-dialog', 'transform-each', '-', 'reset-bounding-box']),
    ...sub('Arrange', ['bring-to-front', 'bring-forward', 'send-backward', 'send-to-back', 'send-to-layer']),
    ...sub('Select', ['select-above', 'select-below']),
    '-',
    ...list(['make-clip', 'release-clip', 'compound-make', 'create-outlines', 'outline-stroke', 'expand-appearance', '-', 'collect-layer', 'new-symbol']),
    ...sub('Collect for Export', ['collect-single', 'collect-multiple']),
    '-',
    ...list(['delete']),
  ];
}

/** The menu as the Layers panel opens it: built fresh at each right-click and shown by the host. */
export class LayerMenu {
  constructor(private readonly engine: Engine) {}
  openAt(x: number, y: number): void { kit().menu(layerMenuItems(this.engine), x, y); }
}
