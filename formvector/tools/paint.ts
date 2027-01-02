import { geomBounds } from '../engine/bounds';
import { clipIndexOf, findNode, newId } from '../engine/doc';
import { cachedPath } from '../engine/render';
import { context2d } from '../engine/canvas';
import { vf } from '../i18n/text';
import { addMeshLine, meshPointAt, removeMeshLines } from '../engine/mesh';
import { computeFaces, faceAt, faceContains, liveFaces, type LiveFace } from '../engine/livepaint';
import { insideFill, nearestOnPath, pathLength } from '../engine/geometry';
import { area } from '../engine/kernel';
import { envelopeOutline } from '../engine/live';
import { cssColor, defaultGradient, firstFill, firstStroke, freeformColorAt, gradientAt, resolvePaint, rgb, solid, stop as gradientStop, toRgb, withFirstFill, withFirstStroke } from '../engine/paint';
import { gradientGeom } from '../engine/render';
import { constrainAngle } from '../engine/snap';
import type { Doc, Engine, FreeformPoint, Gradient, GradientGeom, GradientStop, GroupNode, MeshNode, MeshPoint, Paint, PathData, Pt, VNode } from '../engine';
import { registerTool, type ToolContext, type ToolPointer } from './registry';
import { CURSORS } from '../ui/cursors';
import { EP, envelopeDown, envelopeMove, envelopeOverlay, envelopePointHit, envelopeUp, replaceNode } from './select';
import { distLine, fmt, hud, inView, layerColor, sizeLines, tolDoc, unitLabel } from './util';

registerTool({
  id: 'eyedropper', label: 'Eyedropper Tool', group: 'eyedropper', order: 70, shortcut: 'I',
  icon: () => 'vEyedropper',
  hint: () => 'Click an object to copy its paint and appearance to the selection. Shift-click takes just the color into the active Fill or Stroke. Click an empty spot, or press on the canvas and drag anywhere in the window, to take the color shown under the pointer.',
  cursor: () => CURSORS.eyedropper,
  down: (_ctx, p) => { ED.on = true; ED.start = p.screen; ED.moved = false; },
  move: (_ctx, p) => { if (ED.on && Math.hypot(p.screen.x - ED.start.x, p.screen.y - ED.start.y) > 3) ED.moved = true; },
  cancel: () => { ED.on = false; },
  up: (ctx, p) => {
    if (!ED.on) return;
    ED.on = false;
    const e = ctx.engine, pr = e.current;
    if (!pr) return;
    const h = ED.moved ? null : e.hit(p.doc), src = h ? findNode(pr.doc, h.id) : null;
    if (!src || src.kind === 'image' || src.kind === 'mesh' || (src.kind !== 'text' && !src.ap.items.length)) { const c = ctx.sample?.(p.screen); if (c) e.setActivePaint(solid(rgb(c.r, c.g, c.b))); return; }
    if (src.kind === 'text') {
      const st = src.spans[0]?.style;
      if (!st) return;
      if (p.shift) { e.setActivePaint(e.activeSlot === 'fill' ? st.fill : st.stroke); return; }
      if (e.hasSelection) e.setCharStyle({ font: st.font, style: st.style, size: st.size, fill: st.fill, stroke: st.stroke, strokeWidth: st.strokeWidth });
      e.fillPaint = st.fill; e.strokePaint = st.stroke; e.emit('colors', null);
      return;
    }
    const f = firstFill(src.ap), s = firstStroke(src.ap);
    if (p.shift) { const pp = e.activeSlot === 'fill' ? f?.paint : s?.paint; if (pp) e.setActivePaint(pp); return; }
    if (e.hasSelection && !pr.selection.has(src.id)) e.applyToSelection('Eyedropper', (n) => (n.kind === 'text' ? n : { ...n, ap: src.ap, opacity: src.opacity, blend: src.blend }));
    e.fillPaint = f?.paint ?? { type: 'none' }; e.strokePaint = s?.paint ?? { type: 'none' }; if (s) e.strokeWidth = s.width;
    e.emit('colors', null);
  },
});

const ED = { on: false, start: { x: 0, y: 0 } as Pt, moved: false };
const GR = { on: false, id: '', start: { x: 0, y: 0 }, cur: { x: 0, y: 0 }, moved: false };
export const FF = { sel: -1, drag: null as null | { id: string; kind: 'point' | 'spread'; i: number; moved: boolean } };

function freeformTarget(e: Engine, doc?: Doc): { n: VNode; g: Gradient } | null {
  const d = doc ?? e.doc;
  if (!d || e.activeSlot === 'stroke') return null;
  for (const id of e.targetIds()) {
    const n = findNode(d, id), f = n ? firstFill(n.ap) : null;
    if (n && f?.paint.type === 'gradient' && f.paint.gradient.kind === 'freeform') return { n, g: f.paint.gradient };
  }
  return null;
}
const withPoints = (doc: Doc, n: VNode, g: Gradient, points: FreeformPoint[]): Doc => replaceNode(doc, n.id, { ...n, ap: withFirstFill(n.ap, { type: 'gradient', gradient: { ...g, points } }) });

function freeformDown(ctx: ToolContext, p: ToolPointer, t: { n: VNode; g: Gradient }): void {
  const e = ctx.engine, v = ctx.view(), pts = t.g.points ?? [], near = (q: Pt, r: number): boolean => { const s = v.toScreen(q); return Math.hypot(s.x - p.screen.x, s.y - p.screen.y) <= r; };
  const cur = pts[FF.sel];
  if (cur && near({ x: cur.x + cur.spread, y: cur.y }, 6)) { FF.drag = { id: t.n.id, kind: 'spread', i: FF.sel, moved: false }; e.beginDrag('Gradient Point Spread'); return; }
  const i = pts.findIndex((q) => near(q, 8));
  if (i >= 0) { FF.sel = i; FF.drag = { id: t.n.id, kind: 'point', i, moved: false }; e.beginDrag('Move Gradient Point'); e.emit('options', null); ctx.redraw(); return; }
  const h = e.hit(p.doc);
  if (!h || e.selectableFor(h.id) !== t.n.id) { const top = h ? e.selectableFor(h.id) : null; if (top) e.select([top]); else e.deselect(); FF.sel = -1; return; }
  const add: FreeformPoint = { x: p.doc.x, y: p.doc.y, color: freeformColorAt(t.g, p.doc.x, p.doc.y), spread: pts[0]?.spread ?? 60 };
  let at = pts.length;
  if (t.g.mode === 'lines' && pts.length > 1) {
    let best = Infinity;
    for (let k = 0; k < pts.length - 1; k++) { const a = pts[k], b = pts[k + 1], dx = b.x - a.x, dy = b.y - a.y, L = dx * dx + dy * dy, u = L ? Math.max(0, Math.min(1, ((p.doc.x - a.x) * dx + (p.doc.y - a.y) * dy) / L)) : 0, d = Math.hypot(p.doc.x - a.x - dx * u, p.doc.y - a.y - dy * u) * v.zoom; if (d < 8 && d < best) { best = d; at = k + 1; } }
  }
  const next = [...pts.slice(0, at), add, ...pts.slice(at)];
  e.edit('Add Gradient Point', (d) => withPoints(d, t.n, t.g, next));
  FF.sel = at;
  FF.drag = { id: t.n.id, kind: 'point', i: at, moved: false };
  e.beginDrag('Move Gradient Point');
  e.emit('options', null);
}

function freeformOverlay(ctx: ToolContext, g2: CanvasRenderingContext2D, t: { n: VNode; g: Gradient }): void {
  const v = ctx.view(), pts = t.g.points ?? [], accent = ctx.paint().accent;
  g2.save();
  if (t.g.mode === 'lines' && pts.length > 1) {
    g2.beginPath(); pts.forEach((q, i) => { const s = v.toScreen(q); if (i) g2.lineTo(s.x, s.y); else g2.moveTo(s.x, s.y); });
    g2.strokeStyle = '#000'; g2.lineWidth = 3; g2.stroke(); g2.strokeStyle = '#fff'; g2.lineWidth = 1; g2.stroke();
  }
  const sel = pts[FF.sel];
  if (sel) {
    const s = v.toScreen(sel), r = sel.spread * v.zoom;
    g2.setLineDash([4, 4]); g2.strokeStyle = '#fff'; g2.lineWidth = 1; g2.beginPath(); g2.arc(s.x, s.y, r, 0, Math.PI * 2); g2.stroke();
    g2.lineDashOffset = 4; g2.strokeStyle = '#000'; g2.stroke(); g2.setLineDash([]);
    g2.fillStyle = '#fff'; g2.strokeStyle = '#000'; g2.fillRect(s.x + r - 3.5, s.y - 3.5, 7, 7); g2.strokeRect(s.x + r - 3.5, s.y - 3.5, 7, 7);
  }
  pts.forEach((q, i) => {
    const s = v.toScreen(q);
    g2.beginPath(); g2.arc(s.x, s.y, i === FF.sel ? 8 : 6, 0, Math.PI * 2);
    g2.fillStyle = cssColor(q.color); g2.fill();
    g2.lineWidth = 2; g2.strokeStyle = i === FF.sel ? accent : '#fff'; g2.stroke();
    g2.lineWidth = 1; g2.strokeStyle = '#000'; g2.beginPath(); g2.arc(s.x, s.y, (i === FF.sel ? 8 : 6) + 1.5, 0, Math.PI * 2); g2.stroke();
  });
  g2.restore();
}

type GPart = 'start' | 'end' | 'stop' | 'mid';
interface GTarget { n: VNode; gr: Gradient; stroke: boolean; geom: GradientGeom }
const GH = { part: null as GPart | null, id: '', idx: -1, moved: false, off: false, t: null as GTarget | null, stop: null as GradientStop | null };
const SLIDER = 16;

function gradientObjects(e: Engine, d: Doc): VNode[] {
  const walk = (n: VNode, inside: boolean): VNode[] => {
    if (n.kind === 'text' || n.kind === 'layer' || (inside && (n.hidden || n.locked))) return [];
    if (n.kind !== 'group') return [n];
    const cut = n.clip && n.children.length > 1 ? clipIndexOf(n) : -1;
    return n.livePaint ? [] : n.children.flatMap((c, i) => (i === cut ? [] : walk(c, true)));
  };
  return e.targetIds().flatMap((id) => { const n = findNode(d, id); return n ? walk(n, false) : []; });
}
const slotGradient = (e: Engine, d: Doc, n: VNode): Gradient | null => {
  const raw = e.activeSlot === 'stroke' ? firstStroke(n.ap)?.paint : firstFill(n.ap)?.paint, pt = raw ? resolvePaint(d, raw) : null;
  return pt?.type === 'gradient' && pt.gradient.kind !== 'freeform' ? pt.gradient : null;
};

function gradientTargets(e: Engine): GTarget[] {
  const d = e.doc, stroke = e.activeSlot === 'stroke';
  if (!d) return [];
  return gradientObjects(e, d).flatMap((n) => {
    const gr = slotGradient(e, d, n);
    if (!gr || (stroke && (gr.strokeMode === 'along' || gr.strokeMode === 'across'))) return [];
    return [{ n, gr, stroke, geom: gradientGeom(gr, geomBounds(d, n)) }];
  });
}

function barScreen(ctx: ToolContext, t: GTarget): { s: Pt; q: Pt; nx: number; ny: number; at: (u: number, off?: number) => Pt } {
  const v = ctx.view(), s = v.toScreen({ x: t.geom.x1, y: t.geom.y1 }), q = v.toScreen({ x: t.geom.x2, y: t.geom.y2 });
  const len = Math.hypot(q.x - s.x, q.y - s.y) || 1, nx = -(q.y - s.y) / len, ny = (q.x - s.x) / len;
  return { s, q, nx, ny, at: (u, off = 0) => ({ x: s.x + (q.x - s.x) * u + nx * off, y: s.y + (q.y - s.y) * u + ny * off }) };
}

function gradientHandleAt(ctx: ToolContext, p: ToolPointer): { t: GTarget; part: GPart | 'slider'; idx: number; u: number } | null {
  const near = (a: Pt, r: number): boolean => Math.hypot(a.x - p.screen.x, a.y - p.screen.y) <= r;
  for (const t of gradientTargets(ctx.engine)) {
    const b = barScreen(ctx, t), st = t.gr.stops;
    for (let i = 0; i < st.length; i++) if (near(b.at(st[i].offset, SLIDER), 7)) return { t, part: 'stop', idx: i, u: st[i].offset };
    for (let i = 0; i + 1 < st.length; i++) { const u = st[i].offset + (st[i + 1].offset - st[i].offset) * st[i].mid; if (near(b.at(u, SLIDER), 6)) return { t, part: 'mid', idx: i, u }; }
    if (near(b.s, 7)) return { t, part: 'start', idx: -1, u: 0 };
    if (near(b.q, 7)) return { t, part: 'end', idx: -1, u: 1 };
    const dx = b.q.x - b.s.x, dy = b.q.y - b.s.y, l2 = dx * dx + dy * dy || 1, u = ((p.screen.x - b.s.x) * dx + (p.screen.y - b.s.y) * dy) / l2;
    if (u > 0 && u < 1 && near(b.at(u, SLIDER), 5)) return { t, part: 'slider', idx: -1, u };
  }
  return null;
}

/** The gradient of a linked swatch stays linked while only its place changes; other stops make it the object's own. */
function withGradient(doc: Doc, t: GTarget, gr: Gradient): Doc {
  const was = (t.stroke ? firstStroke(t.n.ap) : firstFill(t.n.ap))?.paint;
  const paint: Paint = { type: 'gradient', gradient: gr, ...(gr.stops === t.gr.stops && was?.type === 'gradient' && was.swatch ? { swatch: was.swatch } : {}) };
  return replaceNode(doc, t.n.id, { ...t.n, ap: t.stroke ? withFirstStroke(t.n.ap, { paint }) : withFirstFill(t.n.ap, paint) });
}

registerTool({
  id: 'gradient', label: 'Gradient Tool', group: 'gradient', order: 71, shortcut: 'G',
  icon: () => 'vGradient',
  hint: (e) => (freeformTarget(e) ? 'Freeform: click inside the object to add a color point, drag a point to move it, drag the square on its ring to change its spread, Delete removes the selected point.' : e.activeSlot === 'stroke' ? 'Drag across the selected objects to put a gradient on their strokes and set its direction and length; click to apply the default gradient. Make Fill active to work on their fills.' : 'Drag across the selected objects to set the direction and length of their gradient fill; click to apply the default gradient. Drag the ends of the gradient bar to move them, the colour stops and midpoints under it to adjust them; click under the bar to add a stop, drag a stop away to remove it.'),
  cursor: () => CURSORS.cross,
  down: (ctx, p) => {
    const e = ctx.engine, pr = e.current;
    if (!pr) return;
    if (!e.hasSelection) { const h = e.hit(p.doc); if (h) e.select([e.selectableFor(h.id)]); }
    if (!e.hasSelection) return;
    const ff = freeformTarget(e);
    if (ff) { freeformDown(ctx, p, ff); return; }
    const h = gradientHandleAt(ctx, p);
    if (h) {
      GH.t = h.t; GH.idx = h.idx; GH.moved = false; GH.off = false; GH.stop = null;
      if (h.part === 'slider') {
        const c = gradientAt(h.t.gr, h.u), ns = gradientStop(h.u, c.color, c.opacity), stops = [...h.t.gr.stops, ns].sort((a, b) => a.offset - b.offset);
        e.beginDrag('Add Gradient Stop');
        e.dragTo(withGradient(e.dragOrigin ?? pr.doc, h.t, { ...h.t.gr, stops }));
        GH.t = { ...h.t, gr: { ...h.t.gr, stops } }; GH.part = 'stop'; GH.stop = ns; GH.idx = stops.indexOf(ns); GH.moved = true;
      } else { GH.part = h.part; GH.stop = h.part === 'stop' ? h.t.gr.stops[h.idx] : null; e.beginDrag(h.part === 'stop' ? 'Move Gradient Stop' : h.part === 'mid' ? 'Move Gradient Midpoint' : 'Move Gradient Point'); }
      return;
    }
    GR.on = true; GR.start = p.doc; GR.cur = p.doc; GR.moved = false;
    e.beginDrag('Gradient');
  },
  keydown: (ctx, ev) => {
    const e = ctx.engine, t = freeformTarget(e), pts = t?.g.points ?? [];
    if (!t || (ev.key !== 'Delete' && ev.key !== 'Backspace') || FF.sel < 0 || pts.length < 2) return false;
    e.edit('Delete Gradient Point', (d) => withPoints(d, t.n, t.g, pts.filter((_, i) => i !== FF.sel)));
    FF.sel = Math.min(FF.sel, pts.length - 2);
    e.emit('options', null);
    return true;
  },
  move: (ctx, p) => {
    const e = ctx.engine, base = e.dragOrigin;
    if (GH.part && GH.t && base) {
      const t = GH.t, g = t.geom, gr = t.gr;
      GH.moved = true;
      if (GH.part === 'start' || GH.part === 'end') {
        const other = GH.part === 'start' ? { x: g.x2, y: g.y2 } : { x: g.x1, y: g.y1 };
        const q = p.shift ? constrainAngle(other, p.doc) : ctx.snap(p.doc, new Set([t.n.id])).p;
        const geom: GradientGeom = GH.part === 'start' ? { ...g, x1: q.x, y1: q.y } : { ...g, x2: q.x, y2: q.y };
        e.dragTo(withGradient(base, t, { ...gr, geom }));
        return;
      }
      const b = barScreen(ctx, t), dx = b.q.x - b.s.x, dy = b.q.y - b.s.y, l2 = dx * dx + dy * dy || 1;
      const u = Math.max(0, Math.min(1, ((p.screen.x - b.s.x) * dx + (p.screen.y - b.s.y) * dy) / l2));
      if (GH.part === 'stop' && GH.stop) {
        const away = Math.abs((p.screen.x - b.s.x) * b.nx + (p.screen.y - b.s.y) * b.ny - SLIDER) > 40;
        GH.off = away && gr.stops.length > 2;
        const moved = { ...GH.stop, offset: u }, rest = gr.stops.filter((x) => x !== GH.stop);
        const stops = GH.off ? rest : [...rest, moved].sort((a, c) => a.offset - c.offset);
        e.dragTo(withGradient(base, t, { ...gr, geom: gr.geom ?? g, stops }));
        return;
      }
      if (GH.part === 'mid') {
        const a = gr.stops[GH.idx], c = gr.stops[GH.idx + 1], span = c.offset - a.offset;
        if (span <= 1e-6) return;
        const mid = Math.max(0.05, Math.min(0.95, (u - a.offset) / span));
        e.dragTo(withGradient(base, t, { ...gr, geom: gr.geom ?? g, stops: gr.stops.map((x, i) => (i === GH.idx ? { ...x, mid } : x)) }));
      }
      return;
    }
    if (FF.drag && base) {
      const t = freeformTarget(e, base), d = FF.drag;
      if (!t) return;
      d.moved = true;
      const pts = (t.g.points ?? []).map((q, i) => (i !== d.i ? q : d.kind === 'point' ? { ...q, x: p.doc.x, y: p.doc.y } : { ...q, spread: Math.max(2, Math.hypot(p.doc.x - q.x, p.doc.y - q.y)) }));
      e.dragTo(withPoints(base, t.n, t.g, pts));
      return;
    }
    if (!GR.on || !base) return;
    GR.cur = p.shift ? (() => { const dx = p.doc.x - GR.start.x, dy = p.doc.y - GR.start.y, l = Math.hypot(dx, dy), a = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4); return { x: GR.start.x + Math.cos(a) * l, y: GR.start.y + Math.sin(a) * l }; })() : p.doc;
    if (Math.hypot(GR.cur.x - GR.start.x, GR.cur.y - GR.start.y) * ctx.view().zoom < 3) return;
    GR.moved = true;
    const geom = { x1: GR.start.x, y1: GR.start.y, x2: GR.cur.x, y2: GR.cur.y };
    let doc = base;
    const stroke = e.activeSlot === 'stroke', live = stroke ? e.strokePaint : e.fillPaint;
    for (const n of gradientObjects(e, base)) {
      const own = slotGradient(e, base, n), gr = own ?? (live.type === 'gradient' && live.gradient.kind !== 'freeform' ? live.gradient : defaultGradient());
      // a dragged line gives a direction, which only a gradient within the stroke has
      const placed: Gradient = { ...gr, geom, ...(stroke && gr.strokeMode ? { strokeMode: 'within' as const } : {}) };
      const thin = stroke && !((firstStroke(n.ap)?.width ?? 0) > 0) ? { ...n, ap: withFirstStroke(n.ap, { width: e.strokeWidth || 1 }) } : n;
      doc = withGradient(doc, { n: thin, gr, stroke, geom }, placed);
    }
    e.dragTo(doc);
  },
  up: (ctx) => {
    const e = ctx.engine;
    if (FF.drag) { const d = FF.drag; FF.drag = null; if (d.moved) e.commitDrag(); else e.cancelDrag(); return; }
    if (GH.part) { const moved = GH.moved; GH.part = null; GH.t = null; GH.stop = null; GH.off = false; if (moved) e.commitDrag(); else e.cancelDrag(); ctx.redraw(); return; }
    if (!GR.on) return;
    GR.on = false;
    if (GR.moved) { e.commitDrag(); return; }
    e.cancelDrag();
    const pr = e.current;
    if (!pr) return;
    const n = findNode(pr.doc, e.targetIds()[0] ?? '');
    if (e.activeSlot === 'stroke') {
      const live = e.strokePaint, all = gradientObjects(e, pr.doc);
      if (!all.length || all.every((x) => slotGradient(e, pr.doc, x))) return;
      e.setStroke({ paint: { type: 'gradient', gradient: live.type === 'gradient' && live.gradient.kind !== 'freeform' ? live.gradient : defaultGradient() }, ...(all.some((x) => !((firstStroke(x.ap)?.width ?? 0) > 0)) ? { width: e.strokeWidth || 1 } : {}) });
      return;
    }
    const f = n ? firstFill(n.ap) : null;
    if (e.fillPaint.type === 'gradient' && e.fillPaint.gradient.kind === 'freeform') { e.setFreeform(e.fillPaint.gradient.mode ?? 'points'); FF.sel = -1; return; }
    if (!f || f.paint.type !== 'gradient') e.setFill({ type: 'gradient', gradient: e.fillPaint.type === 'gradient' ? e.fillPaint.gradient : defaultGradient() });
  },
  cancel: (ctx) => { if (FF.drag || GR.on || GH.part) { FF.drag = null; GR.on = false; GH.part = null; GH.t = null; ctx.engine.cancelDrag(); } },
  overlay: (ctx, g) => {
    const e = ctx.engine, pr = e.current;
    if (!pr || !e.view.gradientAnnotator) return;
    const ff = freeformTarget(e);
    if (ff) { freeformOverlay(ctx, g, ff); return; }
    for (const t of gradientTargets(e)) {
      const b = barScreen(ctx, t), s = b.s, q = b.q, gr = t.gr;
      g.save();
      if (gr.kind === 'radial') { g.setLineDash([4, 3]); g.strokeStyle = 'rgba(0,0,0,0.6)'; g.lineWidth = 1; g.beginPath(); for (let i = 0; i <= 96; i++) { const a = (i / 96) * Math.PI * 2, r = Math.hypot(t.geom.x2 - t.geom.x1, t.geom.y2 - t.geom.y1), c = ctx.view().toScreen({ x: t.geom.x1 + Math.cos(a) * r, y: t.geom.y1 + Math.sin(a) * r * (gr.aspect > 0 ? gr.aspect : 1) }); if (i) g.lineTo(c.x, c.y); else g.moveTo(c.x, c.y); } g.stroke(); g.setLineDash([]); }
      g.strokeStyle = '#000'; g.lineWidth = 3; g.beginPath(); g.moveTo(s.x, s.y); g.lineTo(q.x, q.y); g.stroke();
      g.strokeStyle = '#fff'; g.lineWidth = 1; g.stroke();
      const a0 = b.at(0, SLIDER), a1 = b.at(1, SLIDER);
      g.strokeStyle = 'rgba(0,0,0,0.55)'; g.lineWidth = 3; g.beginPath(); g.moveTo(a0.x, a0.y); g.lineTo(a1.x, a1.y); g.stroke();
      g.strokeStyle = 'rgba(255,255,255,0.9)'; g.lineWidth = 1; g.stroke();
      for (let i = 0; i + 1 < gr.stops.length; i++) {
        const u = gr.stops[i].offset + (gr.stops[i + 1].offset - gr.stops[i].offset) * gr.stops[i].mid, m = b.at(u, SLIDER);
        g.fillStyle = '#fff'; g.strokeStyle = '#000'; g.lineWidth = 1; g.beginPath(); g.moveTo(m.x, m.y - 4); g.lineTo(m.x + 4, m.y); g.lineTo(m.x, m.y + 4); g.lineTo(m.x - 4, m.y); g.closePath(); g.fill(); g.stroke();
      }
      for (const st of gr.stops) { const c = b.at(st.offset, SLIDER); g.fillStyle = cssColor(st.color, st.opacity); g.strokeStyle = '#fff'; g.lineWidth = 3; g.beginPath(); g.arc(c.x, c.y, 6, 0, Math.PI * 2); g.stroke(); g.fill(); g.strokeStyle = '#000'; g.lineWidth = 1; g.stroke(); }
      g.fillStyle = '#fff'; g.strokeStyle = '#000'; g.lineWidth = 1;
      g.beginPath(); g.arc(s.x, s.y, 4.5, 0, Math.PI * 2); g.fill(); g.stroke();
      g.fillRect(q.x - 4, q.y - 4, 8, 8); g.strokeRect(q.x - 4 + 0.5, q.y - 4 + 0.5, 8, 8);
      g.restore();
    }
  },
});

const M = { on: false, id: '', idx: -1, handle: -1, start: { x: 0, y: 0 }, moved: false, sel: null as { id: string; idx: number } | null };
const meshSel = (e: Engine): { m: MeshNode; idx: number } | null => {
  const s = M.sel, d = e.doc;
  if (!s || !d) return null;
  const m = findNode(d, s.id);
  return m?.kind === 'mesh' && s.idx < m.points.length && e.selectedIds().includes(m.id) ? { m, idx: s.idx } : null;
};
const meshHandleAt = (e: Engine, p: Pt, tol: number): number => { const s = meshSel(e); if (!s) return -1; const q = s.m.points[s.idx]; return q.h.findIndex((h) => Math.hypot(h.x, h.y) > 1e-6 && Math.hypot(q.x + h.x - p.x, q.y + h.y - p.y) <= tol); };
function setMeshPoint(e: Engine, patch: Partial<MeshPoint>, name: string): void {
  const s = meshSel(e);
  if (!s) return;
  e.edit(name, (d) => { const m = findNode(d, s.m.id); return m?.kind === 'mesh' ? replaceNode(d, m.id, { ...m, points: m.points.map((q, i) => (i === s.idx ? { ...q, ...patch } : q)) }) : d; }, { merge: true, mergeKey: `${s.m.id}:${s.idx}` });
}
registerTool({
  id: 'mesh', label: 'Mesh Tool', group: 'gradient', order: 72, shortcut: 'U',
  icon: () => 'vMesh',
  hint: () => 'Click a shape to make a gradient mesh. Click inside a mesh or a selected envelope to add lines in the fill colour (Shift keeps the colour there); drag points and their handles; Alt-click a point to remove its lines.',
  cursor: () => CURSORS.cross,
  activate: () => { M.sel = null; },
  down: (ctx, p) => {
    const e = ctx.engine, pr = e.current;
    if (!pr) return;
    const tol = 6 / ctx.view().zoom, hk = meshHandleAt(e, p.doc, tol);
    if (hk >= 0 && M.sel) { M.on = true; M.id = M.sel.id; M.idx = M.sel.idx; M.handle = hk; M.start = p.doc; M.moved = false; e.beginDrag('Move Mesh Handle'); return; }
    const eh = envelopePointHit(ctx, p);
    if (eh && p.alt && eh.handle < 0) { EP.idx = -1; e.removeEnvelopeMeshLines(eh.n.id, eh.idx); return; }
    if (eh && envelopeDown(ctx, p)) return;
    const inside = e.selectedEnvelopes().find((x) => !x.editContents && pr.selection.has(x.id) && insideFill(envelopeOutline(pr.doc, x), p.doc, 'nonzero'));
    if (inside) { const idx = e.addEnvelopeMeshLine(inside.id, p.doc, 1e6); if (idx >= 0) { EP.id = inside.id; EP.idx = idx; } ctx.redraw(); return; }
    const h = e.hit(p.doc, 5);
    const n = h ? findNode(pr.doc, h.id) : null;
    if (!n) { M.sel = null; e.emit('options', null); ctx.redraw(); return; }
    if (n.kind === 'envelope' && !n.editContents) {
      M.sel = null;
      if (!pr.selection.has(n.id)) { e.select([n.id]); EP.id = n.id; EP.idx = -1; return; }
      const idx = e.addEnvelopeMeshLine(n.id, p.doc, 1e6);
      if (idx >= 0) { EP.id = n.id; EP.idx = idx; }
      ctx.redraw();
      return;
    }
    if (n.kind === 'mesh') {
      const idx = meshPointAt(n, p.doc, tol);
      e.select([n.id]);
      if (idx >= 0 && p.alt) { M.sel = null; e.edit('Delete Mesh Point', (d) => { const m = findNode(d, n.id); return m?.kind === 'mesh' ? replaceNode(d, n.id, removeMeshLines(m, idx)) : d; }); return; }
      if (idx >= 0) { M.sel = { id: n.id, idx }; M.on = true; M.id = n.id; M.idx = idx; M.handle = -1; M.start = p.doc; M.moved = false; e.beginDrag('Move Mesh Point'); e.emit('options', null); return; }
      const color = !p.shift && e.fillPaint.type === 'color' ? e.fillPaint.color : null;
      let added = -1;
      e.edit('Add Mesh Line', (d) => {
        const m = findNode(d, n.id) as MeshNode;
        let next = addMeshLine(m, p.doc);
        added = meshPointAt(next, p.doc, 1e9);
        if (color && added >= 0) next = { ...next, points: next.points.map((q, i) => (i === added ? { ...q, color } : q)) };
        return replaceNode(d, n.id, next);
      });
      if (added >= 0) { M.sel = { id: n.id, idx: added }; e.emit('options', null); }
      return;
    }
    if (n.kind === 'path' || n.kind === 'compound') { M.sel = null; e.select([n.id]); e.createMesh(Math.max(1, e.options.meshRows), Math.max(1, e.options.meshCols), 'flat'); }
  },
  move: (ctx, p) => {
    if (envelopeMove(ctx, p)) return;
    const e = ctx.engine, base = e.dragOrigin;
    if (!M.on || !base) return;
    const m = findNode(base, M.id) as MeshNode | null;
    if (!m) return;
    M.moved = true;
    const dx = p.doc.x - M.start.x, dy = p.doc.y - M.start.y;
    const pts = m.points.map((q, i) => {
      if (i !== M.idx) return q;
      if (M.handle < 0) return { ...q, x: q.x + dx, y: q.y + dy };
      const hs = [...q.h] as MeshPoint['h'];
      hs[M.handle] = { x: p.doc.x - q.x, y: p.doc.y - q.y };
      return { ...q, h: hs };
    });
    e.dragTo(replaceNode(base, M.id, { ...m, points: pts }));
  },
  up: (ctx) => { if (envelopeUp(ctx)) return; const e = ctx.engine; if (!M.on) return; M.on = false; if (M.moved) e.commitDrag(); else e.cancelDrag(); ctx.redraw(); },
  cancel: (ctx) => { if (ctx.engine.dragging) ctx.engine.cancelDrag(); M.on = false; EP.on = false; ctx.redraw(); },
  options: (e) => [
    { kind: 'title', text: 'Mesh' },
    { kind: 'range', label: 'Rows', min: 1, max: 20, get: () => e.options.meshRows, set: (v) => e.update({ meshRows: Math.round(v) }) },
    { kind: 'range', label: 'Columns', min: 1, max: 20, get: () => e.options.meshCols, set: (v) => e.update({ meshCols: Math.round(v) }) },
    { kind: 'color', label: 'Point', when: () => !!meshSel(e), get: () => { const s = meshSel(e); return s ? toRgb(s.m.points[s.idx].color) : { r: 0, g: 0, b: 0 }; }, set: (c) => setMeshPoint(e, { color: { kind: 'rgb', r: c.r, g: c.g, b: c.b } }, 'Mesh Point Color') },
    { kind: 'range', label: 'Opacity', min: 0, max: 100, unit: '%', when: () => !!meshSel(e), get: () => { const s = meshSel(e); return s ? Math.round(s.m.points[s.idx].opacity * 100) : 100; }, set: (v) => setMeshPoint(e, { opacity: Math.max(0, Math.min(1, v / 100)) }, 'Mesh Point Opacity') },
  ],
  overlay: (ctx, g) => {
    const e = ctx.engine, pr = e.current;
    if (!pr) return;
    const v = ctx.view(), color = layerColor(e), sel = meshSel(e);
    envelopeOverlay(ctx, g);
    for (const id of e.selectedIds()) {
      const m = findNode(pr.doc, id);
      if (m?.kind !== 'mesh') continue;
      g.save(); g.strokeStyle = color; g.lineWidth = 1;
      const at = (r: number, c: number): MeshPoint => m.points[r * (m.cols + 1) + c];
      const curve = (a: MeshPoint, ah: Pt, b: MeshPoint, bh: Pt): void => { const s0 = v.toScreen(a), s1 = v.toScreen({ x: a.x + ah.x, y: a.y + ah.y }), s2 = v.toScreen({ x: b.x + bh.x, y: b.y + bh.y }), s3 = v.toScreen(b); g.moveTo(s0.x, s0.y); g.bezierCurveTo(s1.x, s1.y, s2.x, s2.y, s3.x, s3.y); };
      g.beginPath();
      for (let r = 0; r <= m.rows; r++) for (let c = 0; c <= m.cols; c++) {
        if (c < m.cols) curve(at(r, c), at(r, c).h[0], at(r, c + 1), at(r, c + 1).h[1]);
        if (r < m.rows) curve(at(r, c), at(r, c).h[2], at(r + 1, c), at(r + 1, c).h[3]);
      }
      g.stroke();
      m.points.forEach((q, i) => { const s = v.toScreen(q), on = sel?.m.id === m.id && sel.idx === i; g.fillStyle = on ? color : '#fff'; g.fillRect(s.x - 3, s.y - 3, 6, 6); g.strokeRect(s.x - 3 + 0.5, s.y - 3 + 0.5, 5, 5); });
      if (sel?.m.id === m.id) {
        const q = m.points[sel.idx], s = v.toScreen(q);
        for (const hh of q.h) {
          if (Math.hypot(hh.x, hh.y) < 1e-6) continue;
          const t = v.toScreen({ x: q.x + hh.x, y: q.y + hh.y });
          g.beginPath(); g.moveTo(s.x, s.y); g.lineTo(t.x, t.y); g.stroke();
          g.beginPath(); g.arc(t.x, t.y, 3, 0, Math.PI * 2); g.fillStyle = color; g.fill();
        }
      }
      g.restore();
    }
  },
});

let lpHover: PathData | null = null;
registerTool({
  id: 'livePaint', label: 'Fill Regions Bucket', group: 'shapeBuilder', order: 74, shortcut: 'K',
  icon: () => 'vLivePaint',
  hint: () => 'Click an area closed by the selected paths to fill it; they become a Fill Regions group and stay editable. Shift-click an edge to paint its stroke.',
  cursor: () => CURSORS.bucket,
  hover: (ctx, p) => {
    const e = ctx.engine, pr = e.current;
    lpHover = null;
    const g = p ? livePaintAt(ctx, p.doc) : null;
    if (g && p) { const i = faceAt(g, p.doc); if (i >= 0) lpHover = liveFaces(g)[i].d; }
    else if (p && pr && e.hasSelection) for (const r of regions(e)) if (ctxHit(r.d, p.doc)) { lpHover = r.d; break; }
    ctx.redraw();
  },
  down: (ctx, p) => {
    const e = ctx.engine, black = solid({ kind: 'rgb', r: 0, g: 0, b: 0 });
    const paint = p.shift ? (e.strokePaint.type === 'none' ? black : e.strokePaint) : e.fillPaint.type === 'none' ? black : e.fillPaint;
    const paintAt = (id: string): boolean => (p.shift ? e.livePaintEdge(id, p.doc, { paint, width: e.strokeWidth || 1 }, tolDoc(ctx, 5)) : e.livePaintFill(id, p.doc, paint));
    const g = livePaintAt(ctx, p.doc);
    if (g) { paintAt(g.id); cache = null; return; }
    if (!e.hasSelection) { const h = e.hit(p.doc); if (h) e.select([e.selectableFor(h.id)]); return; }
    e.beginStep();
    const id = e.makeLivePaint();
    if (id) paintAt(id);
    e.endStep();
    cache = null;
  },
  overlay: (ctx, g) => { if (lpHover) { const d = lpHover; inView(ctx, g, () => { g.fillStyle = 'rgba(255, 64, 64, 0.25)'; g.fill(cachedPath(d)); g.strokeStyle = '#ff4040'; g.lineWidth = 2 / ctx.view().zoom; g.stroke(cachedPath(d)); }); } },
});

const LS = { hover: null as PathData | null, pieces: new Map<string, PathData>() };
const lsKey = (q: Pt): string => `${Math.round(q.x * 100)}:${Math.round(q.y * 100)}`;
registerTool({
  id: 'livePaintSelect', label: 'Fill Regions Selection Tool', group: 'shapeBuilder', order: 74.5, shortcut: 'Shift+L',
  icon: () => 'vLivePaintSelect',
  hint: () => 'Click faces and edges of a Fill Regions group to select them, Shift-click to add or remove; the Fill and Stroke colours, the Stroke panel and Delete then change only those.',
  cursor: () => CURSORS.direct,
  activate: (ctx) => { ctx.engine.livePaintSelection = null; LS.pieces.clear(); },
  deactivate: (ctx) => { ctx.engine.livePaintSelection = null; LS.pieces.clear(); LS.hover = null; ctx.redraw(); },
  hover: (ctx, p) => {
    LS.hover = null;
    const g = p ? livePaintAt(ctx, p.doc) : null;
    if (g && p) {
      const edge = ctx.engine.livePaintEdgePiece(g.id, p.doc, tolDoc(ctx, 5));
      if (edge) LS.hover = [edge];
      else { const i = faceAt(g, p.doc); if (i >= 0) LS.hover = liveFaces(g)[i].d; }
    }
    ctx.redraw();
  },
  down: (ctx, p) => {
    const e = ctx.engine, g = livePaintAt(ctx, p.doc);
    if (!g) { if (!p.shift) { e.livePaintSelection = null; LS.pieces.clear(); } ctx.redraw(); return; }
    e.select([g.id]);
    const cur = e.livePaintSelection;
    const s = cur && cur.group === g.id && p.shift ? { group: g.id, faces: [...cur.faces], edges: [...cur.edges] } : { group: g.id, faces: [] as Pt[], edges: [] as Pt[] };
    if (!(cur && cur.group === g.id && p.shift)) LS.pieces.clear();
    const tol = tolDoc(ctx, 5), edge = e.livePaintEdgePiece(g.id, p.doc, tol);
    if (edge) {
      const on = nearestOnPath([edge], p.doc)?.pt ?? p.doc, i = s.edges.findIndex((q) => (nearestOnPath([edge], q)?.d ?? Infinity) < 0.5);
      if (i >= 0) { LS.pieces.delete(lsKey(s.edges[i])); s.edges.splice(i, 1); } else { s.edges.push(on); LS.pieces.set(lsKey(on), [edge]); }
    } else {
      const f = liveFaces(g).find((x) => faceContains(x, p.doc));
      if (!f) { ctx.redraw(); return; }
      const i = s.faces.findIndex((q) => faceContains(f, q));
      if (i >= 0) s.faces.splice(i, 1); else s.faces.push(p.doc);
    }
    e.livePaintSelection = s;
    e.emit('options', null);
    ctx.redraw();
  },
  overlay: (ctx, g) => {
    const e = ctx.engine, doc = e.doc, s = e.livePaintSelection, n = s && doc ? findNode(doc, s.group) : null;
    inView(ctx, g, () => {
      const z = ctx.view().zoom, accent = ctx.paint().accent;
      if (LS.hover) { g.strokeStyle = accent; g.lineWidth = 2 / z; g.stroke(cachedPath(LS.hover)); }
      if (!s || n?.kind !== 'group' || !n.livePaint) return;
      g.fillStyle = 'rgba(80, 140, 255, 0.28)'; g.strokeStyle = accent; g.lineWidth = 1.5 / z;
      for (const q of s.faces) { const f = liveFaces(n).find((x) => faceContains(x, q)); if (f) { g.fill(cachedPath(f.d), 'evenodd'); g.setLineDash([4 / z, 3 / z]); g.stroke(cachedPath(f.d)); g.setLineDash([]); } }
      g.lineWidth = 4 / z;
      for (const q of s.edges) { const d = LS.pieces.get(lsKey(q)); if (d) g.stroke(cachedPath(d)); }
    });
  },
});

let cache: { key: string; doc: unknown; regions: Array<{ d: PathData }> } | null = null;
function regions(e: Engine, crafter = false): Array<{ d: PathData }> {
  const pr = e.current;
  if (!pr) return [];
  const key = `${crafter ? JSON.stringify(e.crafterOpts()) : false}|${e.targetIds().join(',')}`;
  if (!cache || cache.key !== key || cache.doc !== pr.doc) {
    try { cache = { key, doc: pr.doc, regions: (crafter ? e.shapeCrafterLineFaces() : null) ?? computeFaces(e.targetIds().map((id) => findNode(pr.doc, id)).filter((n): n is VNode => !!n), 0) }; } catch { cache = { key, doc: pr.doc, regions: [] }; }
  }
  return cache.regions;
}

let shownCache: { key: string; doc: unknown; d: PathData[]; edges: PathData[] | null } | null = null;
function crafterCache(e: Engine): NonNullable<typeof shownCache> | null {
  const pr = e.current;
  if (!pr) return null;
  const key = `${JSON.stringify(e.crafterOpts())}|${e.targetIds().join(',')}`;
  if (!shownCache || shownCache.key !== key || shownCache.doc !== pr.doc) {
    try { shownCache = { key, doc: pr.doc, d: e.shapeCrafterMerged(), edges: null }; } catch { shownCache = { key, doc: pr.doc, d: [], edges: null }; }
  }
  return shownCache;
}
function merged(e: Engine): PathData[] { return crafterCache(e)?.d ?? []; }
function edges(e: Engine): PathData[] {
  const c = crafterCache(e);
  if (!c) return [];
  if (!c.edges) { try { c.edges = e.shapeCrafterPieces().map((sp) => [sp]); } catch { c.edges = []; } }
  return c.edges;
}
function edgeAt(e: Engine, p: Pt, tol: number): PathData | null {
  let hit: PathData | null = null, best = tol;
  for (const d of edges(e)) { const q = nearestOnPath(d, p); if (q && q.d <= best) { best = q.d; hit = d; } }
  return hit;
}
function boxRect(): { x: number; y: number; w: number; h: number } {
  const a = SB.pts[0], b = SB.pts[SB.pts.length - 1];
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(b.x - a.x), h: Math.abs(b.y - a.y) };
}
function segHitsRect(a: Pt, b: Pt, r: { x: number; y: number; w: number; h: number }): boolean {
  let t0 = 0, t1 = 1;
  const dx = b.x - a.x, dy = b.y - a.y;
  for (const [p, q] of [[-dx, a.x - r.x], [dx, r.x + r.w - a.x], [-dy, a.y - r.y], [dy, r.y + r.h - a.y]]) {
    if (p === 0) { if (q < 0) return false; continue; }
    const t = q / p;
    if (p < 0) t0 = Math.max(t0, t); else t1 = Math.min(t1, t);
    if (t0 > t1) return false;
  }
  return true;
}
function facePoint(f: LiveFace): Pt | null {
  const P = f.polys[0];
  if (!P?.length) return null;
  const cx = P.reduce((s, q) => s + q.x, 0) / P.length, cy = P.reduce((s, q) => s + q.y, 0) / P.length;
  if (faceContains(f, { x: cx, y: cy })) return { x: cx, y: cy };
  const xs: number[] = [];
  for (let i = 0; i < P.length; i++) { const a = P[i], b = P[(i + 1) % P.length]; if ((a.y > cy) !== (b.y > cy)) xs.push(a.x + ((cy - a.y) * (b.x - a.x)) / (b.y - a.y)); }
  xs.sort((a, b) => a - b);
  for (let i = 0; i + 1 < xs.length; i++) { const q = { x: (xs[i] + xs[i + 1]) / 2, y: cy }; if (faceContains(f, q)) return q; }
  return null;
}
function boxPoints(e: Engine): Pt[] {
  const r = boxRect(), key = `${r.x},${r.y},${r.w},${r.h}`;
  if (SB.boxKey === key) return SB.boxPts;
  const corners = [{ x: r.x, y: r.y }, { x: r.x + r.w, y: r.y }, { x: r.x, y: r.y + r.h }, { x: r.x + r.w, y: r.y + r.h }];
  const touches = (f: LiveFace): boolean => f.polys.some((P) => P.some((q, i) => (q.x >= r.x && q.x <= r.x + r.w && q.y >= r.y && q.y <= r.y + r.h) || segHitsRect(q, P[(i + 1) % P.length], r))) || corners.some((c) => faceContains(f, c));
  SB.boxKey = key;
  SB.boxPts = (regions(e, true) as LiveFace[]).filter((f) => f.polys && touches(f)).map(facePoint).filter((q): q is Pt => !!q);
  return SB.boxPts;
}
function trail(e?: Engine): Pt[] {
  if (SB.box && e && SB.pts.length > 1) return boxPoints(e);
  if (SB.mode !== 'straight' || SB.pts.length < 2) return SB.pts;
  const a = SB.pts[0], b = SB.pts[SB.pts.length - 1], n = Math.max(2, Math.ceil(Math.hypot(b.x - a.x, b.y - a.y) / SB.step));
  return Array.from({ length: n + 1 }, (_, i) => ({ x: a.x + ((b.x - a.x) * i) / n, y: a.y + ((b.y - a.y) * i) / n }));
}

function livePaintAt(ctx: ToolContext, at: Pt): GroupNode | null {
  const e = ctx.engine, doc = e.doc, pr = e.current;
  if (!doc || !pr) return null;
  const h = e.hit(at);
  for (const id of [...(h?.chain ?? [])].reverse()) { const n = findNode(doc, id); if (n?.kind === 'group' && n.livePaint) return n; }
  for (const id of pr.selection) { const n = findNode(doc, id); if (n?.kind === 'group' && n.livePaint && faceAt(n, at) >= 0) return n; }
  return null;
}

let hc: CanvasRenderingContext2D | null = null;
function ctxHit(d: PathData, p: Pt): boolean {
  hc ??= context2d(2, 2) as CanvasRenderingContext2D | null;
  return !!hc && hc.isPointInPath(cachedPath(d), p.x, p.y, 'evenodd');
}

const SB = { on: false, pts: [] as Pt[], hover: null as PathData | null, alt: false, cut: null as { key: string; removed: PathData[] } | null, edge: null as PathData | null, mode: 'freeform', step: 1, box: false, boxKey: '', boxPts: [] as Pt[] };
const GAPS = [{ id: 'small', label: 'Small' }, { id: 'medium', label: 'Medium' }, { id: 'large', label: 'Large' }, { id: 'custom', label: 'Custom' }];
const rgbHex = (c: { r: number; g: number; b: number }): string => `rgb(${c.r}, ${c.g}, ${c.b})`;
registerTool({
  id: 'shapeBuilder', label: 'Shape Crafter Tool', group: 'shapeBuilder', order: 73, shortcut: 'Shift+M',
  icon: () => 'vShapeBuilder',
  hint: () => 'With overlapping shapes selected, drag across regions to merge them into one shape; Alt-drag or Alt-click removes regions. Shift-drag a box to merge every region it touches; Alt+Shift-drag a box to remove them.',
  cursor: () => CURSORS.cross,
  options: (e) => [
    { kind: 'title', text: 'Shape Crafter' },
    { kind: 'toggle', label: 'Gap Detection', get: () => e.options.crafterGap, set: (v) => e.update({ crafterGap: v }) },
    { kind: 'select', label: 'Gap Length', choices: GAPS, get: () => e.options.crafterGapSize, set: (v) => e.update({ crafterGapSize: v }), when: () => e.options.crafterGap },
    { kind: 'number', label: 'Custom', min: 0, max: 72, step: 0.5, unit: 'pt', get: () => e.options.crafterGapCustom, set: (v) => e.update({ crafterGapCustom: v }), when: () => e.options.crafterGap && e.options.crafterGapSize === 'custom' },
    { kind: 'toggle', label: 'Consider Open Filled Path as Closed', get: () => e.options.crafterOpenClosed, set: (v) => e.update({ crafterOpenClosed: v }) },
    { kind: 'toggle', label: 'In Merge Mode, Clicking Stroke Splits the Path', get: () => e.options.crafterSplit, set: (v) => e.update({ crafterSplit: v }) },
    { kind: 'select', label: 'Pick Color From', choices: [{ id: 'swatches', label: 'Color Swatches' }, { id: 'artwork', label: 'Artwork' }], get: () => e.options.crafterColor, set: (v) => e.update({ crafterColor: v }) },
    { kind: 'select', label: 'Selection', choices: [{ id: 'freeform', label: 'Freeform' }, { id: 'straight', label: 'Straight Line' }], get: () => e.options.crafterSelect, set: (v) => e.update({ crafterSelect: v }) },
    { kind: 'toggle', label: 'Highlight Fill', get: () => e.options.crafterHiFill, set: (v) => e.update({ crafterHiFill: v }) },
    { kind: 'toggle', label: 'Highlight Stroke When Editable', get: () => e.options.crafterHiStroke, set: (v) => e.update({ crafterHiStroke: v }) },
    { kind: 'color', label: 'Highlight Color', get: () => e.options.crafterHiColor, set: (c) => e.update({ crafterHiColor: c }), when: () => e.options.crafterHiStroke },
    { kind: 'toggle', label: 'Show Merged Shapes', get: () => e.options.crafterShow, set: (v) => e.update({ crafterShow: v }) },
  ],
  hover: (ctx, p) => {
    const e = ctx.engine;
    SB.hover = null; SB.edge = null;
    if (p && e.hasSelection) {
      SB.hover = merged(e).find((d) => ctxHit(d, p.doc)) ?? null;
      if (!SB.hover) for (const r of regions(e, true)) if (ctxHit(r.d, p.doc)) { SB.hover = r.d; break; }
      if (e.options.crafterHiStroke && (p.alt || e.options.crafterSplit)) SB.edge = edgeAt(e, p.doc, 4 / ctx.view().zoom);
    }
    SB.alt = !!p?.alt;
    ctx.redraw();
  },
  down: (ctx, p) => { SB.on = true; SB.pts = [p.doc]; SB.alt = p.alt; SB.cut = null; SB.mode = ctx.engine.options.crafterSelect; SB.step = 2 / ctx.view().zoom; SB.box = p.shift; SB.boxKey = ''; SB.boxPts = []; },
  move: (ctx, p) => { if (!SB.on) return; SB.pts.push(p.doc); ctx.redraw(); },
  up: (ctx, p) => {
    if (!SB.on) return;
    SB.on = false;
    const e = ctx.engine, alt = p.alt || SB.alt, tol = 4 / ctx.view().zoom, first = SB.pts[0];
    const click = SB.pts.every((q) => Math.hypot(q.x - first.x, q.y - first.y) <= tol);
    if (e.hasSelection && !(click && (alt || e.options.crafterSplit) && e.shapeCrafterEdge(first, tol, alt))) e.shapeBuild(click ? [first] : trail(e), alt);
    cache = null; SB.pts = []; SB.cut = null; SB.hover = null; SB.edge = null; SB.box = false; SB.boxKey = ''; SB.boxPts = [];
    ctx.redraw();
  },
  overlay: (ctx, g) => {
    const e = ctx.engine;
    const shown = e.options.crafterShow && e.hasSelection ? merged(e) : [];
    if (shown.length) inView(ctx, g, () => {
      g.save();
      g.fillStyle = g.strokeStyle = layerColor(e);
      g.lineWidth = 1.5 / ctx.view().zoom;
      for (const d of shown) { g.globalAlpha = 0.24; g.fill(cachedPath(d)); g.globalAlpha = 0.9; g.stroke(cachedPath(d)); }
      g.restore();
    });
    if (SB.edge && !SB.on) {
      const edge = SB.edge;
      inView(ctx, g, () => { g.save(); g.strokeStyle = rgbHex(e.options.crafterHiColor); g.lineWidth = 3 / ctx.view().zoom; g.stroke(cachedPath(edge)); g.restore(); });
      return;
    }
    const path = SB.on ? trail(e) : [];
    const held = SB.on ? merged(e).filter((d) => path.some((q) => ctxHit(d, q))).map((d) => ({ d })) : [];
    const hits = SB.on ? [...held, ...regions(e, true).filter((r) => path.some((q) => ctxHit(r.d, q)))] : SB.hover ? [{ d: SB.hover }] : [];
    if (!hits.length) return;
    inView(ctx, g, () => {
      for (const r of hits) {
        g.fillStyle = SB.alt ? 'rgba(255, 64, 64, 0.25)' : 'rgba(128, 128, 128, 0.35)';
        if (e.options.crafterHiFill) g.fill(cachedPath(r.d));
        g.strokeStyle = SB.alt ? '#ff4040' : layerColor(e);
        g.lineWidth = 1.5 / ctx.view().zoom;
        g.stroke(cachedPath(r.d));
      }
      if (!SB.on) return;
      const all = regions(e, true), key = `${SB.alt}|${hits.map((r) => all.indexOf(r)).join(',')}`;
      if (SB.cut?.key !== key) SB.cut = { key, removed: e.shapeCrafterCut(path, SB.alt).removed.map((sp) => [sp]) };
      const z = ctx.view().zoom;
      g.strokeStyle = SB.alt ? '#ff4040' : layerColor(e);
      g.lineWidth = 3 / z;
      g.setLineDash(SB.alt ? [] : [4 / z, 3 / z]);
      for (const d of SB.cut.removed) g.stroke(cachedPath(d));
      g.setLineDash([]);
    });
    if (SB.on && SB.box && SB.pts.length > 1) { const v = ctx.view(), r = boxRect(), a = v.toScreen({ x: r.x, y: r.y }), b = v.toScreen({ x: r.x + r.w, y: r.y + r.h }); g.save(); g.strokeStyle = SB.alt ? '#ff4040' : layerColor(e); g.setLineDash([4, 3]); g.strokeRect(Math.min(a.x, b.x) + 0.5, Math.min(a.y, b.y) + 0.5, Math.abs(b.x - a.x), Math.abs(b.y - a.y)); g.restore(); }
    else if (SB.on) { const v = ctx.view(); g.save(); g.strokeStyle = SB.alt ? '#ff4040' : layerColor(e); g.beginPath(); (SB.mode === 'straight' ? [SB.pts[0], SB.pts[SB.pts.length - 1]] : SB.pts).forEach((q, i) => { const s = v.toScreen(q); if (i) g.lineTo(s.x, s.y); else g.moveTo(s.x, s.y); }); g.stroke(); g.restore(); }
  },
});

const BL = { first: null as string | null };
registerTool({
  id: 'blend', label: 'Blend Tool', group: 'blend', order: 75, shortcut: 'W',
  icon: () => 'vBlend',
  hint: () => 'Click one object, then another, to blend between them. Set steps in Object > Blend > Blend Options.',
  cursor: () => CURSORS.cross,
  activate: () => { BL.first = null; },
  down: (ctx, p) => {
    const e = ctx.engine, h = e.hit(p.doc);
    if (!h) { BL.first = null; ctx.redraw(); return; }
    const id = e.selectableFor(h.id);
    if (!BL.first || BL.first === id) { BL.first = id; e.select([id]); ctx.redraw(); return; }
    const first = BL.first;
    BL.first = null;
    e.makeBlend(undefined, 'smooth', 10, [first, id]);
  },
  overlay: (ctx, g) => {
    const e = ctx.engine, pr = e.current;
    if (!BL.first || !pr) return;
    const n = findNode(pr.doc, BL.first);
    if (!n) return;
    const b = e.boundsOf(n), s = ctx.view().toScreen({ x: b.x + b.w / 2, y: b.y + b.h / 2 });
    g.save(); g.fillStyle = ctx.paint().accent; g.beginPath(); g.arc(s.x, s.y, 4, 0, Math.PI * 2); g.fill(); g.restore();
  },
});

const SP = { on: false, last: { x: 0, y: 0 }, placed: [] as VNode[], hover: null as Pt | null };
registerTool({
  id: 'symbolSprayer', label: 'Symbol Sprayer Tool', group: 'symbolism', order: 76, shortcut: 'Shift+S',
  icon: () => 'vSymbolSprayer',
  hint: () => 'Drag to spray instances of the symbol chosen in the Symbols panel.',
  cursor: () => CURSORS.cross,
  options: (e) => [
    { kind: 'title', text: 'Symbol Sprayer' },
    { kind: 'select', label: 'Symbol', choices: [], live: () => (e.doc?.symbols ?? []).map((s) => ({ id: s.id, label: s.name })), get: () => e.currentSymbol ?? '', set: (v) => { e.currentSymbol = v; e.emit('options', null); } },
    { kind: 'range', label: 'Density', min: 1, max: 10, get: () => e.options.symbolDensity, set: (v) => e.update({ symbolDensity: Math.round(v) }) },
    { kind: 'range', label: 'Diameter', min: 4, max: 800, unit: 'pt', get: () => e.options.liquifySize, set: (v) => e.update({ liquifySize: v }) },
  ],
  continues: (ctx) => !ctx.engine.doc?.symbols.length,
  hover: (ctx, p) => { SP.hover = p?.doc ?? null; ctx.redraw(); },
  down: (ctx, p) => {
    const e = ctx.engine, doc = e.doc;
    if (!doc) return;
    const sym = doc.symbols.find((s) => s.id === e.currentSymbol) ?? doc.symbols[0];
    if (!sym) { e.notice('Make a symbol first: select artwork and choose Object > Symbol > New Symbol.'); return; }
    e.currentSymbol = sym.id;
    SP.on = true; SP.last = p.doc; SP.placed = [];
    spray(ctx, p.doc, sym.id);
  },
  move: (ctx, p) => {
    SP.hover = p.doc;
    if (!SP.on || !ctx.engine.currentSymbol) return;
    const step = (ctx.engine.options.liquifySize / 2) / Math.max(1, ctx.engine.options.symbolDensity);
    if (Math.hypot(p.doc.x - SP.last.x, p.doc.y - SP.last.y) < step) return;
    SP.last = p.doc;
    spray(ctx, p.doc, ctx.engine.currentSymbol);
  },
  up: (ctx) => {
    if (!SP.on) return;
    SP.on = false;
    if (SP.placed.length) {
      const nodes = SP.placed;
      ctx.engine.addNodes('Symbol Sprayer', [{ id: newId('g'), kind: 'group', clip: false, children: nodes, opacity: 1, blend: 'normal', ap: { items: [], effects: [] }, name: 'Symbol Set' }]);
    }
    SP.placed = [];
    ctx.redraw();
  },
  overlay: (ctx, g) => {
    const e = ctx.engine, pr = e.current, v = ctx.view();
    if (SP.hover) { const s = v.toScreen(SP.hover); g.save(); g.strokeStyle = ctx.paint().accent; g.beginPath(); g.arc(s.x, s.y, (e.options.liquifySize / 2) * v.zoom, 0, Math.PI * 2); g.stroke(); g.restore(); }
    if (!pr || !SP.placed.length) return;
    inView(ctx, g, () => {
      g.strokeStyle = layerColor(e);
      for (const n of SP.placed) { if (n.kind !== 'symbol') continue; const sym = pr.doc.symbols.find((s) => s.id === n.symbol); if (!sym) continue; const b = e.boundsOf(sym.art); g.save(); g.transform(...n.xf); g.strokeRect(b.x, b.y, b.w, b.h); g.restore(); }
    });
  },
});

function spray(ctx: ToolContext, at: Pt, sym: string): void {
  const r = ctx.engine.options.liquifySize / 2, a = Math.random() * Math.PI * 2, d = Math.sqrt(Math.random()) * r * 0.6;
  const x = at.x + Math.cos(a) * d, y = at.y + Math.sin(a) * d, s = 0.8 + Math.random() * 0.4;
  SP.placed.push({ id: newId('i'), kind: 'symbol', symbol: sym, xf: [s, 0, 0, s, x, y], opacity: 1, blend: 'normal', ap: { items: [], effects: [] } });
  ctx.redraw();
}

const ME = { on: false, a: { x: 0, y: 0 }, b: { x: 0, y: 0 }, shape: null as null | { at: Pt; lines: string[] } };
function closedShapes(n: VNode): PathData[] {
  if (n.kind === 'path') { const d = n.d.filter((sp) => sp.closed && sp.pts.length > 2); return d.length ? [d] : []; }
  if (n.kind === 'compound') { const d = n.children.flatMap((c) => c.d).filter((sp) => sp.closed && sp.pts.length > 2); return d.length ? [d] : []; }
  if (n.kind === 'group' && !n.dim) return n.children.flatMap(closedShapes);
  return [];
}
function areaLines(e: Engine, nodes: VNode[]): string[] {
  const shapes = nodes.flatMap(closedShapes);
  if (!shapes.length) return [];
  const u = e.doc?.units ?? 'pt', k = { pt: 1, px: 1, mm: 72 / 25.4, cm: 72 / 2.54, in: 72, pc: 12 }[u];
  const a = shapes.reduce((s, d) => s + area(d), 0), per = shapes.reduce((s, d) => s + d.reduce((t, sp) => t + pathLength(sp), 0), 0);
  return [vf('Area: {area} {unit}²', { area: fmt(a / (k * k)), unit: u }), vf('Perimeter: {v}', { v: unitLabel(e, per) })];
}
registerTool({
  id: 'measure', label: 'Measure Tool', group: 'eyedropper', order: 77,
  icon: () => 'vMeasure',
  hint: () => 'Drag to measure the distance and angle between two points; click a closed shape (or measure with shapes selected) for its area and perimeter.',
  cursor: () => CURSORS.cross,
  down: (ctx, p) => { ME.on = true; ME.shape = null; ME.a = ctx.snap(p.doc).p; ME.b = ME.a; },
  move: (ctx, p) => { if (!ME.on) return; ME.b = p.shift ? (() => { const dx = p.doc.x - ME.a.x, dy = p.doc.y - ME.a.y, l = Math.hypot(dx, dy), q = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4); return { x: ME.a.x + Math.cos(q) * l, y: ME.a.y + Math.sin(q) * l }; })() : ctx.snap(p.doc, undefined, { from: ME.a }).p; ctx.redraw(); },
  up: (ctx, p) => {
    const e = ctx.engine;
    ME.on = false;
    if (Math.hypot(ME.b.x - ME.a.x, ME.b.y - ME.a.y) * ctx.view().zoom < 2) {
      const h = e.hit(p.doc), n = h ? e.nodeById(e.selectableFor(h.id)) : null, lines = n ? areaLines(e, [n]) : areaLines(e, e.selected());
      ME.a = ME.b = p.doc;
      ME.shape = lines.length ? { at: p.doc, lines } : null;
      e.setOverlay({ label: lines.length ? lines.join('  ') : null, at: p.doc, lines: [] });
      ctx.redraw();
      return;
    }
    e.setOverlay({ label: distLine(unitLabel(e, Math.hypot(ME.b.x - ME.a.x, ME.b.y - ME.a.y))), at: ME.b, lines: [] });
  },
  overlay: (ctx, g) => {
    if (ME.shape) { hud(ctx, g, ctx.view().toScreen(ME.shape.at), ME.shape.lines); return; }
    if (ME.a.x === ME.b.x && ME.a.y === ME.b.y) return;
    const v = ctx.view(), s = v.toScreen(ME.a), t = v.toScreen(ME.b), e = ctx.engine;
    g.save(); g.strokeStyle = ctx.paint().accent; g.beginPath(); g.moveTo(s.x, s.y); g.lineTo(t.x, t.y); g.stroke(); g.restore();
    const dx = ME.b.x - ME.a.x, dy = ME.b.y - ME.a.y;
    hud(ctx, g, t, [distLine(unitLabel(e, Math.hypot(dx, dy))), sizeLines(unitLabel(e, Math.abs(dx)), unitLabel(e, Math.abs(dy))).join('  '), `${fmt((-Math.atan2(dy, dx) * 180) / Math.PI)}°`, ...areaLines(e, e.selected())]);
  },
});

export const measured = (): { a: Pt; b: Pt } => ({ a: ME.a, b: ME.b });
