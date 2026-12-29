import { insertInto, pathOf } from '../../engine/doc';
import { docArtBounds } from '../../engine/render';
import { polyToPath, unionRect } from '../../engine/geometry';
import { withFirstFill } from '../../engine/paint';
import { CURSORS } from '../../ui/cursors';
import { allNodes, fill, findNode, newId, updateNodes, type Doc, type Engine, type ExtraTool, type OptionSpec, type PathNode, type Pt, type Rect, type ToolContext, type VNode } from '../core';
import { loadSettings, saveSettings } from '../settings';
import { gapLine, makeGap } from '../strokes/ops';
import { FILL_GAPS, fillAllIn, fillAt } from './fill';
import { asArea, ownerOf } from './shapes';
import { isVStroke } from '../vbrush/node';
import type { Ring } from '../vbrush/outline';

const KEY = 'formvector.fill';
export const fillSettings = loadSettings(KEY, { gap: 3 });

type Drag = { kind: 'lasso'; pts: Pt[] } | { kind: 'gap'; from: Pt; to: Pt };
let drag: Drag | null = null;

function gapOption(e: Engine): OptionSpec {
  return { kind: 'select', label: 'Fill gaps', choices: FILL_GAPS.map(([v, l]) => ({ id: String(v), label: l })), get: () => String(fillSettings.gap), set: (v) => { fillSettings.gap = Number(v) || 0; saveSettings(KEY, fillSettings); e.emit('options', null); } };
}

/** Where to look for closed areas: on the page under the point and, for one that runs over the page's edge, around all
 *  that is drawn. */
function regions(doc: Doc, p: Pt): Rect[] {
  const ab = doc.artboards.find((a) => p.x >= a.x && p.y >= a.y && p.x <= a.x + a.w && p.y <= a.y + a.h), b = docArtBounds(doc);
  const art = { x: b.x - 40, y: b.y - 40, w: b.w + 80, h: b.h + 80 };
  if (!ab) return [art];
  const page = { x: ab.x - 8, y: ab.y - 8, w: ab.w + 16, h: ab.h + 16 };
  return b.x >= ab.x && b.y >= ab.y && b.x + b.w <= ab.x + ab.w && b.y + b.h <= ab.y + ab.h ? [page] : [page, unionRect(page, art)];
}

const ringsPath = (rings: Ring[]): PathNode['d'] => rings.flatMap((r) => polyToPath(r.map(([x, y]) => ({ x, y })), true));

function addFills(e: Engine, name: string, areas: Ring[][]): boolean {
  const p = e.current;
  if (!p || !areas.length || e.fillPaint.type === 'none') return false;
  const layer = findNode(p.doc, p.activeLayer)?.kind === 'layer' ? p.activeLayer : p.doc.layers[p.doc.layers.length - 1]?.id;
  const into = layer ? findNode(p.doc, layer) : null, own = new Set<string>(), nodes: PathNode[] = [], paint = e.fillPaint;
  if (!into) return false;
  for (const rings of areas) {
    const d = ringsPath(rings), line = ownerOf(p.doc, into, d);
    if (line && !own.has(line.id)) own.add(line.id);
    else nodes.push(asArea({ id: newId('p'), kind: 'path', d, rule: 'evenodd', opacity: 1, blend: 'normal', ap: { items: [fill(paint)], effects: [] } }));
  }
  return e.edit(name, (doc) => { const d = updateNodes(doc, own, (n) => ({ ...n, ap: withFirstFill(n.ap, paint) }) as VNode), at = pathOf(d, into.id); return at && nodes.length ? insertInto(d, at, 0, nodes) : d; });
}

/** The Fill gaps setting as it looks on the screen: with the view zoomed out, an opening that looks small is wider in
 *  the drawing. Tried where the setting's own size closes nothing, so an area that is closed keeps its corners. */
const gapOnScreen = (ctx: ToolContext): number => fillSettings.gap / Math.min(1, ctx.view().zoom);

/** What to try one after the other: the setting's own size in every region, then the wider opening. */
function tries(ctx: ToolContext, doc: Doc, at: Pt): Array<[Rect, number]> {
  const wide = gapOnScreen(ctx), all = regions(doc, at);
  return (wide > fillSettings.gap ? [fillSettings.gap, wide] : [fillSettings.gap]).flatMap((gap) => all.map((r): [Rect, number] => [r, gap]));
}

function fillClick(ctx: ToolContext, at: Pt): void {
  const e = ctx.engine, doc = e.doc;
  if (!doc) return;
  const h = e.hit(at, 0);
  const target = h ? findNode(doc, h.id) : null;
  if (target && h?.part === 'fill' && (target.kind === 'path' || target.kind === 'compound') && target.ap.items.some((i) => i.kind === 'fill' && i.paint.type !== 'none')) {
    const paint = e.fillPaint;
    e.edit('Fill', (d) => updateNodes(d, [target.id], (n) => ({ ...n, ap: { ...n.ap, items: n.ap.items.map((i) => (i.kind === 'fill' ? { ...i, paint } : i)) } })));
    return;
  }
  let r: ReturnType<typeof fillAt> = { error: 'leak' };
  for (const [rect, gap] of tries(ctx, doc, at)) if ('error' in r && r.error === 'leak') r = fillAt(doc, rect, at.x, at.y, gap);
  if ('rings' in r) { if (e.fillPaint.type === 'none') e.notice('Choose a fill color first.', 'info'); else addFills(e, 'Fill', [r.rings]); return; }
  if (r.error === 'line' && target && isVStroke(target)) {
    const paint = e.fillPaint.type !== 'none' ? e.fillPaint : e.strokePaint;
    e.edit('Color', (d) => updateNodes(d, [target.id], (n) => ({ ...n, ap: { ...n.ap, items: n.ap.items.map((i) => (i.kind === 'fill' ? { ...i, paint } : i)) } })));
    return;
  }
  e.notice('No closed area under the click. Close the lines, or choose a larger gap.', 'info');
}

const dashed = (ctx: ToolContext, g: CanvasRenderingContext2D, lines: Pt[][], closed = false): void => {
  const v = ctx.view();
  g.save();
  g.strokeStyle = ctx.paint().accent; g.lineWidth = 1.5; g.setLineDash([5, 4]);
  g.beginPath();
  for (const l of lines) { l.forEach((q, i) => { const s = v.toScreen(q); if (i) g.lineTo(s.x, s.y); else g.moveTo(s.x, s.y); }); if (closed) g.closePath(); }
  g.stroke();
  g.restore();
};

function gapOverlay(ctx: ToolContext, g: CanvasRenderingContext2D): void {
  const doc = ctx.engine.doc;
  if (!doc) return;
  const lines: Pt[][] = [];
  for (const n of allNodes(doc)) if (n.kind === 'stroke' && n.guide && !n.hidden) { const l: Pt[] = []; for (let k = 0; k + 2 < n.pts.length; k += 3) l.push({ x: n.pts[k], y: n.pts[k + 1] }); lines.push(l); }
  if (drag?.kind === 'gap') lines.push([drag.from, drag.to]);
  if (lines.length) dashed(ctx, g, lines);
}

export const fillTool: ExtraTool = {
  id: 'areaFill', label: 'Fill Tool', group: 'shapeBuilder', order: 74.6, shortcut: 'Shift+Y',
  acts: ['canvas', 'stroke', 'path', 'compound'],
  icon: () => 'xFill',
  hint: () => 'Fill: click an area, Shift-drag a lasso to fill every closed area in it',
  cursor: () => CURSORS.bucket,
  options: (e) => [{ kind: 'title', text: 'Fill' }, gapOption(e)],
  down: (ctx, p) => { drag = p.shift ? { kind: 'lasso', pts: [p.doc] } : null; if (!p.shift) fillClick(ctx, p.doc); ctx.redraw(); },
  move: (ctx, p) => { if (drag?.kind === 'lasso') { drag.pts.push(p.doc); ctx.redraw(); } },
  up: (ctx) => {
    const d = drag;
    drag = null;
    const e = ctx.engine, doc = e.doc;
    if (d?.kind === 'lasso' && doc && d.pts.length > 2) {
      const ring: Ring = d.pts.map((q) => [q.x, q.y]);
      let areas: Ring[][] = [];
      for (const [rect, gap] of tries(ctx, doc, d.pts[0])) if (!areas.length) areas = fillAllIn(doc, rect, ring, gap);
      if (areas.length && e.fillPaint.type === 'none') e.notice('Choose a fill color first.', 'info');
      else if (!addFills(e, 'Fill', areas)) e.notice('No closed area in the lasso. Close the lines, or choose a larger gap.', 'info');
    }
    ctx.redraw();
  },
  cancel: (ctx) => { drag = null; ctx.redraw(); },
  deactivate: () => { drag = null; },
  overlay: (ctx, g) => { gapOverlay(ctx, g); if (drag?.kind === 'lasso') dashed(ctx, g, [drag.pts], true); },
};

export const closeGapTool: ExtraTool = {
  id: 'closeGap', label: 'Close Gap Tool', group: 'shapeBuilder', order: 74.7, shortcut: 'Shift+U',
  acts: ['canvas', 'stroke'],
  icon: () => 'xGap',
  hint: () => 'Close Gap: an invisible line across an opening, so Fill can close it',
  cursor: () => CURSORS.cross,
  options: (e) => [{ kind: 'title', text: 'Close Gap' }, gapOption(e)],
  down: (ctx, p) => { drag = { kind: 'gap', from: p.doc, to: p.doc }; ctx.redraw(); },
  move: (ctx, p) => { if (drag?.kind === 'gap') { drag.to = p.doc; ctx.redraw(); } },
  up: (ctx) => {
    const d = drag;
    drag = null;
    const e = ctx.engine, doc = e.doc, z = ctx.view().zoom;
    if (d?.kind !== 'gap' || !doc) { ctx.redraw(); return; }
    const line = gapLine(doc, d.from, d.to, 24 / z);
    if (!line) { e.notice('No two line ends near that line. Draw it across the opening.', 'info'); ctx.redraw(); return; }
    e.addNodes('Close Gap', [makeGap(line[0], line[1], 2 / z)], { select: false });
    ctx.redraw();
  },
  cancel: (ctx) => { drag = null; ctx.redraw(); },
  deactivate: () => { drag = null; },
  overlay: gapOverlay,
};
