import { geomBounds } from '../bounds';
import { childrenOf, findNode, newId, parentOf, pathOf, removeNodes, topObjects, updateAt, updateNodes, type IndexPath } from '../doc';
import { anchor, bezPoint, bezSplit, dist, fitCurve, flatIndex, flattenSub, hasIn, hasOut, isLineSeg, pathBounds, rectPath, rectsTouch, reversePath, segOf, segments, splitSegmentAt, unflatIndex } from '../geometry';
import { computeFaces, faceContains, type LiveFace } from '../livepaint';
import { boolean, cleanup, contains, area, intersections, offsetPath, pathSampler, polyKnife, simplifyWith, smoothPath, splitAtOffsets, toPaper, fromPaper, type BoolOp } from '../kernel';
import { emptyAppearance, fill, NONE, solid, BLACK } from '../paint';
import { gradientStrokeArt, gradientStrokeNodes, strokeRegion } from '../stroke-gradient';
import { brushGeometry } from '../effects';
import type { Anchor, Doc, FillRule, GroupNode, Join, Paint, PathData, PathNode, Pt, ShapeMode, StrokeItem, SubPath, VNode } from '../types';
import { cleanDoc, ungroupNodes, type OpResult } from './objects';
import { arrangement, geometryOf, isLive, liveExpanded, pathfinderNodes, shapeNode, splitContours, type PfOp, type TrapArgs } from '../pathfinder';

export type PathfinderOp = 'unite' | 'minus_front' | 'intersect' | 'exclude' | 'divide' | 'trim' | 'merge' | 'crop' | 'outline' | 'minus_back';
export { arrangement, geometryOf, shapeNode };

export function replaceSelection(doc: Doc, tops: string[], made: VNode[]): OpResult {
  if (!made.length) return { doc: removeNodes(doc, tops), ids: [] };
  const lastId = tops[tops.length - 1];
  let out = removeNodes(doc, tops.filter((id) => id !== lastId));
  const replacement: VNode = made.length === 1 ? made[0] : ({ id: newId('g'), kind: 'group', clip: false, children: made, opacity: 1, blend: 'normal', ap: emptyAppearance() } as GroupNode);
  out = updateAt(out, pathOf(out, lastId) as IndexPath, () => replacement);
  return { doc: out, ids: [replacement.id] };
}

export function pathfinder(doc: Doc, ids: string[], op: PathfinderOp | PfOp, live = false, trap?: TrapArgs, rate?: number): OpResult {
  const all = topObjects(doc, ids);
  const nodes = all.map((id) => findNode(doc, id) as VNode).filter(Boolean);
  if (live && (op === 'unite' || op === 'minus_front' || op === 'intersect' || op === 'exclude')) return makeCompoundShape(doc, all, op);
  const r = pathfinderNodes(nodes, op, { trap, rate });
  if (!r) return { doc, ids: all };
  if (r.add) {
    const last = nodes[nodes.length - 1].id;
    return { doc: updateAt(doc, pathOf(doc, last) as IndexPath, (x) => [x, ...r.made]), ids: r.made.map((m) => m.id) };
  }
  return replaceSelection(doc, r.used, r.made);
}

const SHAPE_MODES: Record<string, (i: number) => ShapeMode> = { unite: () => 'add', intersect: () => 'intersect', exclude: () => 'exclude', minus_front: (i) => (i === 0 ? 'add' : 'subtract') };

export function makeCompoundShape(doc: Doc, ids: string[], op: 'unite' | 'minus_front' | 'intersect' | 'exclude'): OpResult {
  const tops = topObjects(doc, ids).filter((id) => (pathOf(doc, id)?.length ?? 0) > 1);
  const nodes = tops.map((id) => findNode(doc, id) as VNode).filter((n) => !!n && !!geometryOf(n));
  if (nodes.length < 2) return { doc, ids: tops };
  const kids = nodes.map((n, i) => ({ ...n, smode: SHAPE_MODES[op](i) }) as VNode);
  const group: GroupNode = { id: newId('g'), kind: 'group', clip: false, compoundShape: true, name: 'Compound Shape', children: kids, opacity: 1, blend: 'normal', ap: emptyAppearance() };
  return replaceSelection(doc, nodes.map((n) => n.id), [group]);
}

export function setShapeMode(doc: Doc, ids: string[], mode: ShapeMode): OpResult | null {
  const want = new Map<string, ShapeMode>();
  for (const id of ids) {
    const n = findNode(doc, id), par = parentOf(doc, id);
    if (n?.kind === 'group' && n.compoundShape) n.children.forEach((c, i) => want.set(c.id, i === 0 ? 'add' : mode));
    else if (n && par?.kind === 'group' && par.compoundShape) want.set(id, mode);
  }
  if (!want.size) return null;
  return { doc: updateNodes(doc, [...want.keys()], (n) => ({ ...n, smode: want.get(n.id) })), ids };
}

export function releaseCompoundShape(doc: Doc, ids: string[]): OpResult {
  const groups = topObjects(doc, ids).filter((id) => { const n = findNode(doc, id); return n?.kind === 'group' && !!n.compoundShape; });
  if (!groups.length) return { doc, ids };
  const kids = groups.flatMap((id) => (findNode(doc, id) as GroupNode).children.map((c) => c.id));
  const r = ungroupNodes(doc, groups);
  return { doc: updateNodes(r.doc, kids, (n) => { const { smode: _s, ...rest } = n; return rest as VNode; }), ids: r.ids };
}

export function expandCompoundShape(doc: Doc, ids: string[]): OpResult {
  const groups = topObjects(doc, ids).filter((id) => { const n = findNode(doc, id); return n?.kind === 'group' && isLive(n); });
  let out = doc;
  const res: string[] = [];
  for (const id of groups) {
    const g = findNode(out, id) as GroupNode, art = liveExpanded(g);
    out = updateAt(out, pathOf(out, id) as IndexPath, () => (art.length ? art : null));
    res.push(...art.map((a) => a.id));
  }
  return { doc: out, ids: res };
}

const visibleFill = (n: VNode): boolean => (n.ap?.items ?? []).some((i) => i.kind === 'fill' && i.visible && i.paint.type !== 'none') || (childrenOf(n) ?? []).some(visibleFill);

export interface CrafterOpts { gap: number; openClosed: boolean; artwork: boolean }
const CRAFT: CrafterOpts = { gap: 0, openClosed: true, artwork: true };

interface NetRegion { node: VNode; d: PathData; rule: FillRule; traced?: boolean }
interface NetUnit extends NetRegion { leaves: PathNode[] }

function segDist(p: Pt, a: Pt, b: Pt): number {
  const dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
  const t = l2 > 0 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
  return Math.hypot(a.x + dx * t - p.x, a.y + dy * t - p.y);
}

function tracesLines(d: PathData, lines: Array<{ pts: Pt[]; closed: boolean }>): boolean {
  const near = (m: Pt): boolean => lines.some((l) => l.pts.some((q, k) => (k + 1 < l.pts.length || l.closed) && segDist(m, q, l.pts[(k + 1) % l.pts.length]) <= 0.75));
  const edges = d.flatMap((sp) => { const pts = flattenSub(sp, 0.25); return pts.map((a, i) => [a, pts[(i + 1) % pts.length]] as const); });
  const same = (p: Pt, q: Pt): boolean => Math.abs(p.x - q.x) < 0.01 && Math.abs(p.y - q.y) < 0.01;
  const seam = (e: readonly [Pt, Pt]): boolean => edges.some((o) => o !== e && ((same(o[0], e[0]) && same(o[1], e[1])) || (same(o[0], e[1]) && same(o[1], e[0]))));
  for (const e of edges) {
    const [a, b] = e;
    if (seam(e)) continue;
    for (const t of [0.25, 0.5, 0.75]) if (!near({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t })) return false;
  }
  return true;
}

function networkSplit(doc: Doc, tops: string[], o: CrafterOpts = CRAFT): { lines: PathNode[]; regions: NetRegion[] } {
  const units: NetUnit[] = [];
  const visit = (n: VNode): void => {
    if (n.hidden) return;
    if (n.kind === 'path') { if (!n.guide) units.push({ node: n, d: n.d, rule: n.rule, leaves: [n] }); return; }
    if (n.kind === 'compound') { const ks = n.children.filter((c) => !c.hidden && !c.guide); units.push({ node: n, d: ks.flatMap((c) => c.d), rule: n.rule, leaves: ks }); return; }
    childrenOf(n)?.forEach(visit);
  };
  for (const id of tops) { const n = findNode(doc, id); if (n) visit(n); }
  const closed = (u: NetUnit): boolean => u.d.length > 0 && u.d.every((sp) => sp.closed && sp.pts.length > 2);
  const filled = (u: NetUnit): boolean => visibleFill(u.node) && (o.openClosed || closed(u));
  const bare = units.filter((u) => !filled(u));
  const polys = new Map(bare.map((u) => [u, u.d.map((sp) => ({ pts: flattenSub(sp, 0.25), closed: sp.closed }))]));
  const traced = new Set(units.filter((u) => closed(u) && tracesLines(u.d, bare.filter((x) => x !== u).flatMap((x) => polys.get(x) ?? []))));
  return {
    lines: bare.filter((u) => !traced.has(u)).flatMap((u) => u.leaves),
    regions: units.filter((u) => filled(u) || traced.has(u)).map((u) => ({ node: u.node, d: u.d, rule: u.rule, traced: traced.has(u) })),
  };
}

interface NetPiece { leaf: number; sub: number; d: SubPath; faces: number[]; inside: boolean }

function polyDist(p: Pt, poly: Pt[]): number {
  let best = Infinity;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i], b = poly[(i + 1) % poly.length], dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
    const t = l2 > 0 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
    best = Math.min(best, Math.hypot(a.x + dx * t - p.x, a.y + dy * t - p.y));
  }
  return best;
}

function polyLength(f: Pt[]): number { let total = 0; for (let i = 1; i < f.length; i++) total += Math.hypot(f[i].x - f[i - 1].x, f[i].y - f[i - 1].y); return total; }

function midOf(sp: SubPath): Pt | null {
  const f = flattenSub(sp, 0.05), total = polyLength(f);
  if (f.length < 2 || total < 1e-6) return null;
  let run = total / 2;
  for (let i = 1; i < f.length; i++) {
    const l = Math.hypot(f[i].x - f[i - 1].x, f[i].y - f[i - 1].y);
    if (l >= run && l > 0) { const t = run / l; return { x: f[i - 1].x + (f[i].x - f[i - 1].x) * t, y: f[i - 1].y + (f[i].y - f[i - 1].y) * t }; }
    run -= l;
  }
  return f[f.length - 1];
}

function networkPieces(leaves: PathNode[], faces: LiveFace[]): NetPiece[] {
  const subs: Array<{ leaf: number; sub: number; sp: SubPath; box: ReturnType<typeof pathBounds> }> = [];
  leaves.forEach((n, leaf) => n.d.forEach((sp, sub) => { if (sp.pts.length > 1) subs.push({ leaf, sub, sp, box: pathBounds([sp]) }); }));
  const out: NetPiece[] = [];
  for (const s of subs) {
    const len = polyLength(flattenSub(s.sp, 0.05)), offs = new Set<number>();
    for (const o of subs) {
      if (o === s || !rectsTouch(s.box, o.box)) continue;
      try { for (const x of intersections(s.sp, o.sp)) if (s.sp.closed || (x.offsetA > 1e-3 && x.offsetA < len - 1e-3)) offs.add(Math.round(x.offsetA * 1e6) / 1e6); } catch { }
    }
    let pieces: SubPath[] = [s.sp];
    if (offs.size) { try { const r = splitAtOffsets(s.sp, [...offs]); if (r.length) pieces = r; } catch { pieces = [s.sp]; } }
    for (const d of pieces) {
      const m = midOf(d);
      const near = m ? faces.flatMap((f, i) => (f.polys.some((poly) => polyDist(m, poly) <= 0.2) ? [i] : [])) : [];
      const home = m && !near.length ? faces.findIndex((f) => faceContains(f, m)) : -1;
      out.push({ leaf: s.leaf, sub: s.sub, d, faces: near.length ? near : home >= 0 ? [home] : [], inside: home >= 0 });
    }
  }
  return out;
}

function joinPieces(a: SubPath, b: SubPath): SubPath {
  const last = a.pts[a.pts.length - 1], first = b.pts[0];
  return { ...a, closed: false, pts: [...a.pts.slice(0, -1), { ...first, ix: last.ix, iy: last.iy }, ...b.pts.slice(1)] };
}

function rebuildSub(sp: SubPath, pieces: NetPiece[], gone: Set<NetPiece>): SubPath[] {
  if (!pieces.some((p) => gone.has(p))) return [sp];
  const runs: SubPath[][] = [[]];
  for (const p of pieces) {
    if (gone.has(p)) { if (runs[runs.length - 1].length) runs.push([]); }
    else runs[runs.length - 1].push(p.d);
  }
  const kept = runs.filter((r) => r.length);
  if (sp.closed && kept.length > 1 && !gone.has(pieces[0]) && !gone.has(pieces[pieces.length - 1])) kept[0] = [...(kept.pop() as SubPath[]), ...kept[0]];
  return kept.map((r) => r.reduce((acc, d) => joinPieces(acc, d)));
}

export function shapeCrafterLineFaces(doc: Doc, ids: string[], o: CrafterOpts = CRAFT): LiveFace[] | null {
  const leaves = networkSplit(doc, topObjects(doc, ids), o).lines;
  const faces = leaves.length ? computeFaces(leaves, o.gap) : [];
  return faces.length ? faces : null;
}

export function shapeCrafterMerged(doc: Doc, ids: string[], o: CrafterOpts = CRAFT): PathData[] {
  const s = networkSplit(doc, topObjects(doc, ids), o);
  return s.lines.length ? s.regions.filter((r) => r.traced).map((r) => r.d) : [];
}

export function shapeCrafterPieces(doc: Doc, ids: string[], o: CrafterOpts = CRAFT): SubPath[] {
  const leaves = networkSplit(doc, topObjects(doc, ids), o).lines;
  return leaves.length ? networkPieces(leaves, computeFaces(leaves, o.gap)).map((p) => p.d) : [];
}

export function shapeCrafterEdge(doc: Doc, ids: string[], at: Pt, tol: number, erase: boolean, o: CrafterOpts = CRAFT): OpResult {
  const tops = topObjects(doc, ids), leaves = networkSplit(doc, tops, o).lines;
  if (!leaves.length) return { doc, ids: [] };
  const pieces = networkPieces(leaves, computeFaces(leaves, o.gap));
  let hit: NetPiece | null = null, best = tol;
  for (const p of pieces) { const f = flattenSub(p.d, 0.25); for (let i = 0; i + 1 < f.length; i++) { const dd = segDist(at, f[i], f[i + 1]); if (dd <= best) { best = dd; hit = p; } } }
  if (!hit) return { doc, ids: [] };
  const n = leaves[hit.leaf], own = pieces.filter((p) => p.leaf === hit.leaf && p.sub === hit.sub), gone = new Set([hit]);
  if (parentOf(doc, n.id)?.kind === 'compound') return { doc, ids: [] };
  const d = n.d.flatMap((sp, si) => (si === hit.sub ? rebuildSub(sp, own, gone) : [sp]));
  const kept = (out: Doc): string[] => tops.filter((id) => !!findNode(out, id));
  if (erase) {
    const out = updateNodes(doc, [n.id], (x) => (d.some((sp) => sp.pts.length > 1) ? ({ ...x, d, live: undefined } as VNode) : null));
    return { doc: out, ids: kept(out) };
  }
  if (own.length < 2) return { doc, ids: [] };
  const piece = { ...n, id: newId('p'), d: [{ ...hit.d, closed: false }], live: undefined } as PathNode;
  const out = updateAt(doc, pathOf(doc, n.id) as IndexPath, (x) => [{ ...x, d, live: undefined } as VNode, piece]);
  return { doc: out, ids: [...kept(out), ...(tops.includes(n.id) ? [piece.id] : [])] };
}

export function shapeCrafterCut(doc: Doc, ids: string[], points: Pt[], erase: boolean, o: CrafterOpts = CRAFT): { faces: PathData[]; removed: SubPath[] } {
  const tops = topObjects(doc, ids);
  const leaves = networkSplit(doc, tops, o).lines;
  if (!leaves.length) return { faces: [], removed: [] };
  const faces = computeFaces(leaves, o.gap), picked = new Set<number>();
  faces.forEach((f, i) => { if (points.some((p) => faceContains(f, p))) picked.add(i); });
  if (!picked.size) return { faces: [], removed: [] };
  const pieces = networkPieces(leaves, faces);
  return { faces: [...picked].map((i) => faces[i].d), removed: pieces.filter((p) => p.faces.length > 0 && p.faces.every((i) => picked.has(i)) && (erase || p.inside || p.faces.length > 1)).map((p) => p.d) };
}

function interiorOf(d: PathData): Pt | null {
  try { const q = (toPaper(d, 'evenodd') as unknown as { interiorPoint?: { x: number; y: number } }).interiorPoint; return q ? { x: q.x, y: q.y } : null; } catch { return null; }
}

function signedArea(sp: SubPath): number {
  const f = flattenSub(sp, 0.25);
  let s = 0;
  for (let i = 0; i < f.length; i++) { const a = f[i], b = f[(i + 1) % f.length]; s += a.x * b.y - b.x * a.y; }
  return s / 2;
}

function inPoly(p: Pt, poly: Pt[]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const a = poly[i], b = poly[j];
    if ((a.y > p.y) !== (b.y > p.y) && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  }
  return inside;
}

function netOutline(pieces: NetPiece[], area: Set<number>): PathData {
  const bounds = pieces.filter((p) => !p.inside && p.faces.filter((i) => area.has(i)).length === 1).map((p) => p.d).filter((d) => d.pts.length > 1);
  const rings = bounds.filter((d) => d.closed), edges = bounds.filter((d) => !d.closed);
  if (!edges.length && !rings.length) return [];
  const key = (q: Pt): string => `${Math.round(q.x * 100)},${Math.round(q.y * 100)}`;
  const ends = new Map<string, number[]>();
  edges.forEach((d, i) => { for (const q of [d.pts[0], d.pts[d.pts.length - 1]]) { const k = key(q); ends.set(k, [...(ends.get(k) ?? []), i]); } });
  if ([...ends.values()].some((l) => l.length % 2)) return [];
  const used = new Set<number>(), loops: SubPath[] = rings.map((d) => ({ ...d, pts: [...d.pts] }));
  for (let s = 0; s < edges.length; s++) {
    if (used.has(s)) continue;
    used.add(s);
    let cur = edges[s];
    const start = key(cur.pts[0]);
    while (key(cur.pts[cur.pts.length - 1]) !== start) {
      const at = key(cur.pts[cur.pts.length - 1]), next = (ends.get(at) ?? []).find((i) => !used.has(i));
      if (next === undefined) return [];
      used.add(next);
      const d = edges[next];
      cur = joinPieces(cur, key(d.pts[0]) === at ? d : reversePath([d])[0]);
    }
    const last = cur.pts[cur.pts.length - 1], pts = cur.pts.slice(0, -1);
    if (pts.length < 2) continue;
    pts[0] = { ...pts[0], ix: last.ix, iy: last.iy };
    loops.push({ pts, closed: true });
  }
  const polys = loops.map((sp) => flattenSub(sp, 0.25)), sizes = loops.map((sp) => Math.abs(signedArea(sp)));
  return loops.map((sp, i) => {
    const probe = polys[i][0], depth = loops.filter((_, j) => j !== i && sizes[j] > sizes[i] && inPoly(probe, polys[j])).length;
    return (signedArea(sp) > 0) === (depth % 2 === 0) ? sp : reversePath([sp])[0];
  });
}

function heldRegions(all: NetRegion[], faces: LiveFace[], picked: Set<number>, points: Pt[]): NetRegion[] {
  const box = pathBounds([...picked].flatMap((i) => faces[i].d));
  const within = (r: NetRegion): boolean => { const b = pathBounds(r.d); return b.x >= box.x - 0.5 && b.y >= box.y - 0.5 && b.x + b.w <= box.x + box.w + 0.5 && b.y + b.h <= box.y + box.h + 0.5; };
  return all.filter((r) => (r.traced || within(r)) && points.some((p) => contains(r.d, r.rule, p)));
}

function networkBuild(doc: Doc, tops: string[], points: Pt[], erase: boolean, paint: Paint, o: CrafterOpts = CRAFT): OpResult {
  const split = networkSplit(doc, tops, o), leaves = split.lines;
  if (!leaves.length) return { doc, ids: [] };
  const faces = computeFaces(leaves, o.gap), picked = new Set<number>();
  faces.forEach((f, i) => { if (points.some((p) => faceContains(f, p))) picked.add(i); });
  if (!picked.size) return { doc, ids: [] };
  const regions = heldRegions(split.regions, faces, picked, points);
  if (!erase) for (const r of regions) if (r.traced) faces.forEach((f, i) => { const q = interiorOf(f.d); if (q && contains(r.d, r.rule, q)) picked.add(i); });
  const pieces = networkPieces(leaves, faces);
  const gone = new Set(pieces.filter((p) => p.faces.length > 0 && p.faces.every((i) => picked.has(i)) && (erase || p.inside || p.faces.length > 1)));
  let out = doc, made: VNode | null = null;
  const src = leaves[0], st = src.ap.items.find((i): i is StrokeItem => i.kind === 'stroke' && i.visible);
  if (erase && !regions.length && !pieces.some((p) => !p.inside && p.faces.length === 1 && picked.has(p.faces[0]))) {
    const ring = new Set(pieces.flatMap((p) => (p.faces.some((i) => picked.has(i)) ? p.faces.filter((i) => !picked.has(i)) : [])));
    const covered = ring.size > 0 && [...ring].every((i) => { const q = interiorOf(faces[i].d); return !!q && split.regions.some((r) => contains(r.d, r.rule, q)); });
    const outline = ring.size && !covered ? netOutline(pieces, ring) : [];
    if (covered) for (const p of pieces) { if (p.faces.some((i) => picked.has(i))) gone.add(p); }
    else if (outline.length) {
      const all = new Set([...ring, ...picked]);
      for (const p of pieces) if (p.faces.length && p.faces.every((i) => all.has(i))) gone.add(p);
      made = shapeNode(outline, src, { items: [fill(paint), ...(st ? [{ ...st }] : [])], effects: [] });
      const node = made;
      out = updateAt(out, pathOf(out, tops[0]) as IndexPath, (x) => [node, x]);
    }
  }
  if (!erase) {
    let merged = netOutline(pieces, picked);
    const whole = merged.length > 0;
    if (!whole) for (const i of picked) merged = merged.length ? boolean(merged, faces[i].d, 'unite', 'evenodd', 'evenodd') : faces[i].d;
    for (const r of regions) if (!whole || !r.traced) merged = boolean(merged, r.d, 'unite', 'nonzero', r.rule);
    if (!merged.length) return { doc, ids: [] };
    const art = (r: NetRegion): boolean => visibleFill(r.node);
    const was = !o.artwork ? undefined : split.regions.find((r) => art(r) && contains(r.d, r.rule, points[0])) ?? (paint.type === 'none' ? regions.find(art) : undefined);
    made = shapeNode(merged, src, was ? structuredClone(was.node.ap) : { items: [fill(paint), ...(st ? [{ ...st }] : [])], effects: [] });
    const node = made;
    out = updateAt(out, pathOf(out, tops[0]) as IndexPath, (x) => [node, x]);
  }
  const next = new Map<string, PathData>();
  leaves.forEach((n, li) => {
    const own = pieces.filter((p) => p.leaf === li);
    if (!own.some((p) => gone.has(p))) return;
    next.set(n.id, n.d.flatMap((sp, si) => { const ps = own.filter((p) => p.sub === si); return ps.length ? rebuildSub(sp, ps, gone) : [sp]; }));
  });
  if (erase && !next.size && !regions.length) return { doc, ids: [] };
  out = updateNodes(out, [...next.keys()], (n) => { const d = next.get(n.id) as PathData; return d.some((sp) => sp.pts.length > 1) ? ({ ...n, d, live: undefined } as VNode) : null; });
  if (regions.length) out = removeNodes(out, regions.map((r) => r.node.id));
  const empty = tops.filter((id) => { const n = findNode(out, id), k = n ? childrenOf(n) : null; return !!k && !k.length; });
  if (empty.length) out = removeNodes(out, empty);
  const kept = tops.filter((id) => !!findNode(out, id));
  return { doc: out, ids: made ? [...kept, made.id] : kept };
}

export function shapeBuild(doc: Doc, ids: string[], points: Pt[], erase: boolean, paintOverride?: Paint | null, networkFill: Paint = NONE, o: CrafterOpts = CRAFT): OpResult {
  const tops = topObjects(doc, ids);
  if (!tops.some((id) => { const n = findNode(doc, id); return !!n && visibleFill(n); })) return networkBuild(doc, tops, points, erase, paintOverride ?? networkFill, o);
  const net = networkBuild(doc, tops, points, erase, paintOverride ?? networkFill, o);
  if (net.doc !== doc) return net;
  if (!o.artwork) paintOverride = paintOverride ?? networkFill;
  const open = (n: VNode): boolean => n.kind === 'path' && n.d.some((sp) => !sp.closed);
  const shapes = tops.map((id) => ({ id, n: findNode(doc, id) as VNode })).filter((x) => !!x.n && (o.openClosed || !open(x.n))).map((x) => ({ ...x, g: geometryOf(x.n) })).filter((x): x is { id: string; n: VNode; g: { d: PathData; rule: FillRule } } => !!x.g);
  if (!shapes.length) return { doc, ids: tops };
  const faces = arrangement(shapes.map((s) => s.g));
  const picked = new Set<number>();
  faces.forEach((f, i) => { if (points.some((p) => contains(f.d, 'nonzero', p))) picked.add(i); });
  if (!picked.size) return networkBuild(doc, tops, points, erase, paintOverride ?? networkFill, o);
  const keep = faces.filter((_, i) => !picked.has(i));
  const made: VNode[] = keep.map((f) => shapeNode(f.d, shapes[f.top].n));
  const used = shapes.map((s) => s.id);
  if (!erase) {
    let merged: PathData = [];
    let style: VNode = shapes[faces[[...picked][0]].top].n;
    for (const i of picked) { merged = merged.length ? boolean(merged, faces[i].d, 'unite') : faces[i].d; style = shapes[faces[i].top].n; }
    const n = shapeNode(merged, style);
    if (paintOverride) n.ap = { ...n.ap, items: n.ap.items.map((it) => (it.kind === 'fill' ? { ...it, paint: paintOverride } : it)) };
    made.push(n);
  }
  if (made.length < 2) return replaceSelection(doc, used, made);
  const lastId = used[used.length - 1];
  const rest = removeNodes(doc, used.filter((id) => id !== lastId));
  return { doc: updateAt(rest, pathOf(rest, lastId) as IndexPath, () => made), ids: made.map((n) => n.id) };
}


export type PathOp = 'offset' | 'outline_stroke' | 'simplify' | 'smooth' | 'join' | 'average' | 'reverse' | 'add_anchors' | 'remove_anchors' | 'divide_objects_below' | 'split_into_grid' | 'clean_up' | 'close' | 'open';
export interface PathOpArgs { separate?: 'pieces' | 'edges'; straight?: boolean; angle?: number; offset?: number; joins?: Join; miterLimit?: number; precision?: number; axis?: 'horizontal' | 'vertical' | 'both'; rows?: number; columns?: number; gutter?: number; anchors?: Map<string, Set<number>> }

function eachPathNode(doc: Doc, ids: string[], fn: (n: PathNode) => PathNode | VNode | VNode[] | null): Doc {
  const targets: string[] = [];
  const visit = (n: VNode): void => { if (n.kind === 'path') targets.push(n.id); else if (n.kind !== 'compound') childrenOf(n)?.forEach(visit); };
  for (const id of ids) { const n = findNode(doc, id); if (n) { if (n.kind === 'compound') targets.push(...n.children.map((c) => c.id)); else visit(n); } }
  return updateNodes(doc, targets, (n) => (n.kind === 'path' ? fn(n) : n));
}

export function pathOperation(doc: Doc, ids: string[], op: PathOp, a: PathOpArgs = {}): OpResult {
  const tops = topObjects(doc, ids);
  switch (op) {
    case 'offset': {
      const made: string[] = [];
      let out = doc;
      for (const id of tops) {
        const n = findNode(out, id);
        const g = n ? geometryOf(n) : null;
        if (!n || !g) continue;
        const d = offsetPath(g.d, a.offset ?? 10, a.joins ?? 'miter', a.miterLimit ?? 4, g.rule);
        if (!d.length) continue;
        const copy = shapeNode(d, n);
        const p = pathOf(out, id) as IndexPath;
        out = updateAt(out, p, (x) => (a.offset ?? 10) >= 0 ? [copy, x] : [x, copy]);
        made.push(copy.id);
      }
      return { doc: out, ids: made };
    }
    case 'outline_stroke': {
      let out = doc;
      const res: string[] = [];
      for (const id of tops) {
        const n = findNode(out, id);
        if (!n || (n.kind !== 'path' && n.kind !== 'compound')) { res.push(id); continue; }
        const g = geometryOf(n) as { d: PathData; rule: FillRule };
        const strokes = n.ap.items.filter((i) => i.kind === 'stroke' && i.visible) as StrokeItem[];
        const fills = n.ap.items.filter((i) => i.kind === 'fill' && i.visible);
        if (!strokes.length) { res.push(id); continue; }
        const parts: VNode[] = [];
        if (fills.length && fills.some((f) => f.paint.type !== 'none')) parts.push(shapeNode(g.d, n, { items: fills, effects: [] }));
        for (const s of strokes) {
          const pieces = s.brush ? brushGeometry(out, g.d, s) : null;
          if (pieces) { for (const pc of pieces) parts.push(shapeNode(pc.d, n, { items: [fill(pc.paint ?? s.paint, s.opacity * (pc.opacity ?? 1), s.blend)], effects: [] })); continue; }
          const d = strokeRegion(g.d, g.rule, s), art = gradientStrokeArt(out, g.d, s, g.rule);
          if (art) parts.push(...gradientStrokeNodes(art, d, s));
          else if (d.length && a.separate === 'pieces') for (const pc of splitContours(d)) parts.push(shapeNode(pc, n, { items: [fill(s.paint, s.opacity, s.blend)], effects: [] }));
          else if (d.length && a.separate === 'edges') for (const sp of d) parts.push(shapeNode([sp], n, { items: [{ ...s, paint: s.paint, width: 1, align: 'center', dash: [], startArrow: 'none', endArrow: 'none', profile: null, brush: null, effects: [] }], effects: [] }));
          else if (d.length) parts.push(shapeNode(d, n, { items: [fill(s.paint, s.opacity, s.blend)], effects: [] }));
        }
        const rep: VNode = parts.length === 1 ? parts[0] : ({ id: newId('g'), kind: 'group', clip: false, children: parts, opacity: n.opacity, blend: n.blend, ap: emptyAppearance() } as GroupNode);
        out = updateAt(out, pathOf(out, id) as IndexPath, () => rep);
        res.push(rep.id);
      }
      return { doc: out, ids: res };
    }
    case 'simplify': {
      const tol = 0.05 + (1 - Math.max(0, Math.min(100, a.precision ?? 50)) / 100) * 6;
      let changed = false;
      const out = eachPathNode(doc, tops, (n) => {
        const d = simplifyWith(n.d, tol, !!a.straight, a.angle ?? 0);
        if (d.every((sp, i) => sp === n.d[i])) return n;
        changed = true;
        return { ...n, d, live: undefined };
      });
      return { doc: changed ? out : doc, ids: tops };
    }
    case 'smooth': return { doc: eachPathNode(doc, tops, (n) => ({ ...n, d: smoothPath(n.d, 0.4), live: undefined })), ids: tops };
    case 'reverse': return { doc: eachPathNode(doc, tops, (n) => ({ ...n, d: reversePath(n.d) })), ids: tops };
    case 'close': return { doc: eachPathNode(doc, tops, (n) => ({ ...n, d: n.d.map((sp) => ({ ...sp, closed: sp.pts.length > 1 })) })), ids: tops };
    case 'open': return { doc: eachPathNode(doc, tops, (n) => ({ ...n, d: n.d.map((sp) => ({ ...sp, closed: false })), live: undefined })), ids: tops };
    case 'add_anchors': return { doc: eachPathNode(doc, tops, (n) => ({ ...n, live: undefined, d: n.d.map((sp) => { let cur = sp; const segCount = segments(sp).length; for (let i = segCount - 1; i >= 0; i--) cur = splitSegmentAt(cur, i, 0.5); return cur; }) })), ids: tops };
    case 'remove_anchors': {
      const sel = a.anchors ?? new Map();
      return { doc: eachPathNode(doc, tops, (n) => { const s = sel.get(n.id); if (!s || !s.size) return n; const d = removeAnchors(n.d, s); return d.length ? { ...n, d, live: undefined } : null; }), ids: tops };
    }
    case 'average': {
      const picked = new Map<string, Set<number>>();
      for (const [id, set] of a.anchors ?? new Map<string, Set<number>>()) { const real = [...set].filter((i) => i >= 0); if (real.length && findNode(doc, id)?.kind === 'path') picked.set(id, new Set(real)); }
      const whole = new Map<string, Set<number>>();
      const visit = (n: VNode): void => {
        if (n.kind === 'path') { const c = n.d.reduce((s, sp) => s + sp.pts.length, 0); whole.set(n.id, new Set(Array.from({ length: c }, (_, i) => i))); }
        else if (n.kind === 'compound') n.children.forEach(visit);
        else childrenOf(n)?.forEach(visit);
      };
      for (const id of tops) { const n = findNode(doc, id); if (n) visit(n); }
      const sel = picked.size ? picked : whole;
      const pts: Pt[] = [];
      for (const [id, set] of sel) { const n = findNode(doc, id); if (n?.kind === 'path') for (const i of set) { const u = unflatIndex(n.d, i); if (u) pts.push(n.d[u[0]].pts[u[1]]); } }
      if (!pts.length) return { doc, ids: tops };
      const cx = pts.reduce((s, p) => s + p.x, 0) / pts.length, cy = pts.reduce((s, p) => s + p.y, 0) / pts.length, ax = a.axis ?? 'both';
      const out = updateNodes(doc, [...sel.keys()], (n) => {
        if (n.kind !== 'path') return n;
        const set = sel.get(n.id) as Set<number>;
        return { ...n, live: undefined, d: n.d.map((sp, si) => ({ ...sp, pts: sp.pts.map((p, i) => { if (!set.has(flatIndex(n.d, si, i))) return p; const nx = ax === 'vertical' ? p.x : cx, ny = ax === 'horizontal' ? p.y : cy, dx = nx - p.x, dy = ny - p.y; return { ...p, x: nx, y: ny, ix: p.ix + dx, iy: p.iy + dy, ox: p.ox + dx, oy: p.oy + dy }; }) })) };
      });
      return { doc: out, ids: tops };
    }
    case 'join': return joinPaths(doc, tops, a.anchors ?? new Map());
    case 'divide_objects_below': return divideBelow(doc, tops);
    case 'split_into_grid': {
      const rows = Math.max(1, a.rows ?? 2), cols = Math.max(1, a.columns ?? 2), gut = a.gutter ?? 12;
      let out = doc;
      const made: string[] = [];
      for (const id of tops) {
        const n = findNode(out, id);
        if (!n) continue;
        const b = geomBounds(out, n), cw = (b.w - gut * (cols - 1)) / cols, rh = (b.h - gut * (rows - 1)) / rows;
        if (cw <= 0 || rh <= 0) continue;
        const cells: VNode[] = [];
        for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) cells.push({ id: newId('p'), kind: 'path', d: rectPath(b.x + c * (cw + gut), b.y + r * (rh + gut), cw, rh), rule: 'nonzero', opacity: n.opacity, blend: n.blend, ap: n.ap });
        out = updateAt(out, pathOf(out, id) as IndexPath, () => cells);
        made.push(...cells.map((x) => x.id));
      }
      return { doc: out, ids: made };
    }
    case 'clean_up': return { doc: cleanDoc(doc, ids).doc, ids: [] };
  }
}

function removeAnchors(d: PathData, sel: Set<number>): PathData {
  return d.map((sp, si) => {
    const keep = sp.pts.filter((_, i) => !sel.has(flatIndex(d, si, i)));
    return { closed: sp.closed && keep.length > 2, pts: keep };
  }).filter((sp) => sp.pts.length > 1);
}

export function joinPaths(doc: Doc, ids: string[], anchors: Map<string, Set<number>>): OpResult {
  const paths = ids.map((id) => findNode(doc, id)).filter((n): n is PathNode => !!n && n.kind === 'path');
  if (paths.length === 1) {
    const n = paths[0];
    const d = n.d.map((sp) => (sp.closed || sp.pts.length < 2 ? sp : (() => {
      const pts = sp.pts.map((p) => ({ ...p })), f = pts[0], l = pts[pts.length - 1];
      if (dist(f, l) < 0.01) { f.ix = l.ix; f.iy = l.iy; pts.pop(); }
      return { closed: true, pts };
    })()));
    return { doc: updateNodes(doc, [n.id], () => ({ ...n, d, live: undefined })), ids: [n.id] };
  }
  if (paths.length < 2) return { doc, ids };
  const opens = paths.filter((p) => p.d.length === 1 && !p.d[0].closed);
  if (opens.length < 2) return { doc, ids };
  let acc: SubPath = { closed: false, pts: opens[0].d[0].pts.map((p) => ({ ...p })) };
  const rest = opens.slice(1).map((p) => p.d[0]);
  while (rest.length) {
    let bi = 0, bd = Infinity, mode = 0;
    rest.forEach((sp, i) => {
      const a0 = acc.pts[0], a1 = acc.pts[acc.pts.length - 1], b0 = sp.pts[0], b1 = sp.pts[sp.pts.length - 1];
      const cands = [dist(a1, b0), dist(a1, b1), dist(a0, b1), dist(a0, b0)];
      cands.forEach((v, m) => { if (v < bd) { bd = v; bi = i; mode = m; } });
    });
    let sp = rest.splice(bi, 1)[0];
    if (mode === 1 || mode === 3) sp = reversePath([sp])[0];
    const joinPts = (x: Anchor[], y: Anchor[]): Anchor[] => {
      const last = x[x.length - 1], first = y[0];
      if (dist(last, first) < 0.01) { const merged: Anchor = { ...last, ox: first.ox, oy: first.oy }; return [...x.slice(0, -1), merged, ...y.slice(1)]; }
      return [...x, ...y];
    };
    acc = { closed: false, pts: mode === 0 || mode === 1 ? joinPts(acc.pts, sp.pts) : joinPts(sp.pts, acc.pts) };
  }
  void anchors;
  const keep = opens[opens.length - 1];
  const joined: PathNode = { ...opens[0], id: newId('p'), d: [acc], live: undefined };
  let out = removeNodes(doc, opens.filter((p) => p.id !== keep.id).map((p) => p.id));
  out = updateAt(out, pathOf(out, keep.id) as IndexPath, () => joined);
  return { doc: out, ids: [joined.id] };
}

function divideBelow(doc: Doc, tops: string[]): OpResult {
  const cutterId = tops[tops.length - 1], cutter = findNode(doc, cutterId);
  const cg = cutter ? geometryOf(cutter) : null;
  if (!cutter || !cg) return { doc, ids: tops };
  const cb = geomBounds(doc, cutter);
  let out = removeNodes(doc, [cutterId]);
  const made: string[] = [];
  const victims: string[] = [];
  const visit = (n: VNode): void => {
    if (n.hidden || n.locked) return;
    if ((n.kind === 'path' || n.kind === 'compound') && rectsTouch(geomBounds(out, n), cb)) victims.push(n.id);
    else if (n.kind !== 'compound') childrenOf(n)?.forEach(visit);
  };
  out.layers.forEach(visit);
  for (const id of victims) {
    const n = findNode(out, id);
    const g = n ? geometryOf(n) : null;
    if (!n || !g) continue;
    const inside = boolean(g.d, cg.d, 'intersect', g.rule, cg.rule), outside = boolean(g.d, cg.d, 'subtract', g.rule, cg.rule);
    if (!inside.length || !outside.length) continue;
    const a = shapeNode(outside, n), b = shapeNode(inside, n);
    out = updateAt(out, pathOf(out, id) as IndexPath, () => [a, b]);
    made.push(a.id, b.id);
  }
  return { doc: out, ids: made };
}

export function knifeCut(doc: Doc, ids: string[], stroke: Pt[]): OpResult {
  let out = doc;
  const made: string[] = [];
  for (const id of ids) {
    const n = findNode(out, id);
    const g = n ? geometryOf(n) : null;
    if (!n || !g || !g.d.every((sp) => sp.closed)) continue;
    const pieces = polyKnife(g.d, stroke, g.rule);
    if (pieces.length < 2) continue;
    const nodes = pieces.map((d) => shapeNode(d, n));
    out = updateAt(out, pathOf(out, id) as IndexPath, () => nodes);
    made.push(...nodes.map((x) => x.id));
  }
  return { doc: out, ids: made };
}

function cutSub(sp: SubPath, seg: number, t: number): SubPath[] | null {
  let cur = sp, cut = seg + 1;
  if (t <= 1e-3) cut = seg;
  else if (t >= 1 - 1e-3) cut = (seg + 1) % sp.pts.length;
  else cur = splitSegmentAt(sp, seg, t);
  const pts = cur.pts.map((p) => ({ ...p }));
  const tail = (p: Anchor): Anchor => ({ ...p, ox: p.x, oy: p.y, smooth: undefined });
  const head = (p: Anchor): Anchor => ({ ...p, ix: p.x, iy: p.y, smooth: undefined });
  if (sp.closed) {
    const rot = [...pts.slice(cut), ...pts.slice(0, cut)];
    if (rot.length < 2) return null;
    return [{ closed: false, pts: [head(rot[0]), ...rot.slice(1), tail(rot[0])] }];
  }
  if (cut <= 0 || cut >= pts.length - 1) return null;
  return [{ closed: false, pts: [...pts.slice(0, cut), tail(pts[cut])] }, { closed: false, pts: [head(pts[cut]), ...pts.slice(cut + 1)] }];
}

export function scissorsCut(doc: Doc, id: string, sub: number, seg: number, t: number): OpResult {
  const n = findNode(doc, id);
  if (!n || (n.kind !== 'path' && n.kind !== 'compound')) return { doc, ids: [] };
  if (n.kind === 'compound') {
    let k = 0, done = false;
    const kids = n.children.flatMap((c) => {
      const base = k;
      k += c.d.length;
      const hit = c.d.length === 1 && base === sub;
      const pieces = hit ? cutSub(c.d[0], seg, t) : null;
      if (!pieces) return [c];
      done = true;
      return pieces.map((pc, i) => ({ ...c, id: i === 0 ? c.id : newId('p'), d: [pc], live: undefined }));
    });
    if (!done) return { doc, ids: [] };
    return { doc: updateAt(doc, pathOf(doc, id) as IndexPath, () => [{ ...n, children: kids }]), ids: [id] };
  }
  const sp = n.d[sub];
  const pieces = sp ? cutSub(sp, seg, t) : null;
  if (!sp || !pieces) return { doc, ids: [] };
  const others = n.d.filter((_, i) => i !== sub);
  const nodes: PathNode[] = pieces.map((p, i) => ({ ...n, id: i === 0 ? n.id : newId('p'), d: i === 0 ? [p, ...others] : [p], live: undefined }));
  const out = updateAt(doc, pathOf(doc, id) as IndexPath, () => nodes);
  return { doc: out, ids: nodes.map((x) => x.id) };
}

function outsideRegion(sp: SubPath, region: PathData): SubPath[] | null {
  if (sp.pts.length < 2) return null;
  const offs: number[] = [];
  for (const r of region) { try { for (const x of intersections(sp, r)) offs.push(x.offsetA); } catch { } }
  let pieces: SubPath[] = [sp];
  if (offs.length) { try { pieces = splitAtOffsets(sp, offs); } catch { pieces = [sp]; } }
  const keep = pieces.filter((pc) => { const m = pathSampler([pc])?.at(0.5); return !m || !contains(region, 'nonzero', m); });
  return keep.length === pieces.length ? null : keep;
}

export function eraseRegion(doc: Doc, ids: string[], region: PathData): OpResult {
  let out = doc;
  const res: string[] = [];
  for (const id of ids) {
    const n = findNode(out, id);
    const g = n ? geometryOf(n) : null;
    if (!n || !g) continue;
    const filled = n.ap.items.some((i) => i.kind === 'fill' && i.paint.type !== 'none' && i.visible !== false);
    if (filled && g.d.every((sp) => sp.closed)) {
      if (!boolean(g.d, region, 'intersect', g.rule, 'nonzero').length) continue;
      const left = boolean(g.d, region, 'subtract', g.rule, 'nonzero');
      const rep = left.length ? splitContours(left).map((d) => shapeNode(d, n)) : [];
      out = updateAt(out, pathOf(out, id) as IndexPath, () => (rep.length ? rep : null));
      res.push(...rep.map((r) => r.id));
      continue;
    }
    const sw = Math.max(0, ...n.ap.items.filter((i): i is StrokeItem => i.kind === 'stroke' && i.paint.type !== 'none').map((i) => i.width));
    let reg = region;
    if (sw > 0) { try { const grown = offsetPath(region, sw / 2, 'round'); if (grown.length) reg = grown; } catch { } }
    let touched = false;
    const kept: SubPath[] = [];
    for (const sp of g.d) {
      const r = outsideRegion(sp, reg);
      if (r) { touched = true; kept.push(...r); } else kept.push(sp);
    }
    if (!touched) continue;
    const rep = kept.map((sp) => shapeNode([sp], n));
    out = updateAt(out, pathOf(out, id) as IndexPath, () => (rep.length ? rep : null));
    res.push(...rep.map((r) => r.id));
  }
  return { doc: out, ids: res };
}

export function eraseSegments(doc: Doc, id: string, region: PathData): OpResult {
  const n = findNode(doc, id);
  if (!n || n.kind !== 'path') return { doc, ids: [id] };
  const keep: SubPath[] = [];
  let any = false;
  for (const sp of n.d) {
    let cur: Anchor[] = [];
    const segs = segments(sp);
    const gone = segs.map((s) => {
      const mid = bezPoint(s, 0.5);
      return contains(region, 'nonzero', mid) || contains(region, 'nonzero', s[0]) && contains(region, 'nonzero', s[3]);
    });
    if (!gone.includes(true)) { keep.push(sp); continue; }
    any = true;
    const start = sp.closed ? gone.indexOf(true) : 0;
    for (let k = 0; k < segs.length; k++) {
      const i = (start + k) % segs.length;
      const a = sp.pts[i], b = sp.pts[(i + 1) % sp.pts.length];
      if (gone[i]) { if (cur.length > 1) keep.push({ closed: false, pts: cur }); cur = []; continue; }
      if (!cur.length) cur.push({ ...a });
      cur.push({ ...b });
    }
    if (cur.length > 1) keep.push({ closed: false, pts: cur });
  }
  if (!any) return { doc, ids: [id] };
  const out = updateAt(doc, pathOf(doc, id) as IndexPath, () => (keep.length ? keep.map((sp, i) => ({ ...n, id: i === 0 ? n.id : newId('p'), d: [sp], live: undefined })) : null));
  return { doc: out, ids: [id] };
}

export function smoothRegion(d: PathData, region: PathData, strength: number): PathData {
  let changed = false;
  const out = d.map((sp) => {
    const inside = sp.pts.map((p) => contains(region, 'nonzero', p));
    if (!inside.includes(true)) return sp;
    const turn = sp.closed ? Math.max(0, inside.indexOf(false)) : 0;
    let pts = [...sp.pts.slice(turn), ...sp.pts.slice(0, turn)];
    if (sp.closed) pts.push(pts[0]);
    const flags = pts.map((_, i) => inside[(i + turn) % inside.length]);
    let touched = false;
    for (let last = pts.length - 1; last >= 0; last--) {
      if (!flags[last]) continue;
      let first = last;
      while (first > 0 && flags[first - 1]) first--;
      const lo = Math.max(0, first - 1), hi = Math.min(pts.length - 1, last + 1);
      const fit = hi - lo < 2 ? null : smoothRun(pts.slice(lo, hi + 1), strength);
      if (fit) { pts = [...pts.slice(0, lo), ...fit, ...pts.slice(hi + 1)]; touched = true; }
      last = first;
    }
    if (!touched) return sp;
    changed = true;
    if (sp.closed) { const end = pts.pop() as Anchor; pts[0] = { ...pts[0], ix: end.ix, iy: end.iy }; }
    return { ...sp, pts };
  });
  return changed ? out : d;
}

function smoothRun(pts: Anchor[], strength: number): Anchor[] | null {
  const samples: Pt[] = [];
  for (let i = 0; i < pts.length - 1; i++) {
    const s = segOf(pts[i], pts[i + 1]), n = 10;
    for (let k = 0; k < n; k++) samples.push(bezPoint(s, k / n));
  }
  const a0 = pts[0], a1 = pts[pts.length - 1];
  samples.push({ x: a1.x, y: a1.y });
  let cur = samples;
  for (let it = 0; it < 6; it++) cur = cur.map((q, i) => (i === 0 || i === cur.length - 1 ? q : { x: cur[i - 1].x * 0.25 + q.x * 0.5 + cur[i + 1].x * 0.25, y: cur[i - 1].y * 0.25 + q.y * 0.5 + cur[i + 1].y * 0.25 }));
  const along = (a: Anchor, x: number, y: number): Pt | undefined => { const l = Math.hypot(a.x - x, a.y - y); return a.smooth && l > 1e-6 ? { x: (a.x - x) / l, y: (a.y - y) / l } : undefined; };
  const fit = fitCurve(cur, Math.max(0.05, strength), along(a0, a0.ix, a0.iy), along(a1, a1.ox, a1.oy));
  if (fit.length < 2) return null;
  fit[0] = { ...fit[0], ix: a0.ix, iy: a0.iy, smooth: a0.smooth };
  fit[fit.length - 1] = { ...fit[fit.length - 1], ox: a1.ox, oy: a1.oy, smooth: a1.smooth };
  return fit;
}

export function anchorSegmentsTouch(a: Anchor, b: Anchor): boolean { return isLineSeg(segOf(a, b)) && !hasIn(a) && !hasOut(b); }
export { bezSplit, pathBounds, anchor, cleanup };
