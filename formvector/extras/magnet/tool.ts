import { updateNodes, type Engine, type ExtraTool, type OptionSpec, type Pt, type ToolContext } from '../core';
import { loadSettings, saveSettings } from '../settings';
import { clampRadius, MAGNET_HALF, MAGNET_MAX, MAGNET_MIN, magnetGrab, magnetNode, magnetTargets, type MagnetGrab } from './magnet';

const KEY = 'formvector.magnet';
export const magnetSettings = loadSettings(KEY, { radius: 80 });
magnetSettings.radius = clampRadius(magnetSettings.radius);

type Drag =
  | { kind: 'pull'; from: Pt; to: Pt; grab: MagnetGrab; on: boolean }
  | { kind: 'size'; from: Pt; x0: number; r0: number };

let drag: Drag | null = null;
let hoverAt: Pt | null = null;

export function setMagnetRadius(e: Engine, r: number, keep = true): void {
  const next = clampRadius(r);
  if (next === magnetSettings.radius) return;
  magnetSettings.radius = next;
  if (keep) saveSettings(KEY, magnetSettings);
  e.emit('options', null);
}

function options(e: Engine): OptionSpec[] {
  return [
    { kind: 'title', text: 'Magnet' },
    { kind: 'number', label: 'Radius', min: MAGNET_MIN, max: MAGNET_MAX, step: 1, unit: 'pt', get: () => magnetSettings.radius, set: (v) => setMagnetRadius(e, v) },
  ];
}

function apply(ctx: ToolContext, d: Extract<Drag, { kind: 'pull' }>): void {
  const e = ctx.engine, base = e.dragOrigin;
  if (!base) return;
  const dx = d.to.x - d.from.x, dy = d.to.y - d.from.y;
  const moved = new Map(d.grab.nodes.map((h) => [h.id, magnetNode(h, dx, dy, base)]));
  e.dragTo(updateNodes(base, moved.keys(), (n) => moved.get(n.id) ?? n));
}

export const magnetTool: ExtraTool = {
  id: 'magnet', label: 'Magnet Tool', group: 'warp', order: 61, shortcut: 'Shift+K',
  acts: ['path', 'compound', 'shape', 'stroke'],
  icon: () => 'xMagnet',
  hint: () => 'Drag to pull every point inside the circle, most at the centre and none at the edge; no points are added. [ and ] or an Alt-drag change the radius.',
  cursor: () => 'none',
  options,
  hover: (ctx, p) => { if (drag) return; hoverAt = p?.doc ?? null; ctx.redraw(); },
  down: (ctx, p) => {
    const e = ctx.engine, doc = e.doc;
    hoverAt = p.doc;
    if (!doc) return;
    if (p.alt) { drag = { kind: 'size', from: p.doc, x0: p.screen.x, r0: magnetSettings.radius }; ctx.redraw(); return; }
    const ids = e.hasSelection ? e.targetIds() : null;
    const grab = magnetGrab(magnetTargets(doc, ids), p.doc, magnetSettings.radius);
    drag = { kind: 'pull', from: p.doc, to: p.doc, grab, on: false };
    ctx.redraw();
  },
  move: (ctx, p) => {
    const e = ctx.engine;
    if (!drag) { hoverAt = p.doc; ctx.redraw(); return; }
    if (drag.kind === 'size') { setMagnetRadius(e, drag.r0 + (p.screen.x - drag.x0) / ctx.view().zoom, false); ctx.redraw(); return; }
    drag.to = p.doc;
    hoverAt = p.doc;
    const z = ctx.view().zoom;
    if (!drag.on && Math.hypot(drag.to.x - drag.from.x, drag.to.y - drag.from.y) * z < 1.5) { ctx.redraw(); return; }
    if (!drag.on && drag.grab.count) { e.beginDrag('Magnet'); drag.on = true; }
    if (drag.on) apply(ctx, drag);
    ctx.redraw();
  },
  up: (ctx) => {
    const d = drag;
    drag = null;
    if (!d) return;
    if (d.kind === 'size') saveSettings(KEY, magnetSettings);
    else if (d.on) ctx.engine.commitDrag();
    ctx.redraw();
  },
  cancel: (ctx) => { if (drag?.kind === 'pull' && drag.on) ctx.engine.cancelDrag(); drag = null; ctx.redraw(); },
  deactivate: () => { drag = null; hoverAt = null; },
  keydown: (ctx, ev) => {
    if (ev.key !== '[' && ev.key !== ']') return false;
    const r = magnetSettings.radius, step = Math.max(1, r * 0.05);
    setMagnetRadius(ctx.engine, Math.round(r + (ev.key === ']' ? step : -step)));
    ctx.redraw();
    return true;
  },
  overlay: (ctx, g) => {
    const at = drag?.kind === 'size' ? drag.from : drag?.kind === 'pull' ? drag.to : hoverAt;
    if (!at) return;
    const v = ctx.view(), s = v.toScreen(at), r = magnetSettings.radius * v.zoom;
    g.save();
    g.strokeStyle = ctx.paint().accent;
    g.lineWidth = 1.25;
    g.globalAlpha = 0.9;
    g.beginPath(); g.arc(s.x, s.y, r, 0, Math.PI * 2); g.stroke();
    g.lineWidth = 1;
    g.globalAlpha = 0.35;
    g.setLineDash([3, 4]);
    g.beginPath(); g.arc(s.x, s.y, r * MAGNET_HALF, 0, Math.PI * 2); g.stroke();
    g.setLineDash([]);
    g.globalAlpha = 0.9;
    g.beginPath(); g.moveTo(s.x - 4, s.y); g.lineTo(s.x + 4, s.y); g.moveTo(s.x, s.y - 4); g.lineTo(s.x, s.y + 4); g.stroke();
    g.restore();
  },
};
