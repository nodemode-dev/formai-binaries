import { geomBounds, invalidateBounds, nodePath, selectionBounds, visualBounds } from './bounds';
import { artGuides, bristleKind, defaultBrushes, TILE_KEYS } from './brushes';
import { allNodes, ancestors, childrenOf, clip, clipIndexOf, cloneNode, cloneNodes, findNode, freeName, inDocOrder, insertInto, isContainer, isLocked, isVisible, layerOf, makeLayer, newDoc, newId, nodeAt, nodeLabel, parentOf, pathOf, removeNodes, topObjects, topSelectable, updateNodes, walk, type IndexPath } from './doc';
import { EFFECT_IDS, effectDef, effectDefaults, has3d, onTraceReady, setTraceDraft, flipProfile, normalizeWidthPoints, widthProfileNamed } from './effects';
import { gradientGeom, invalidateLayers } from './render';
import { Emitter } from './events';
import { detachFrames, reflow, threadChains } from './flow';
import { harmonyColors, isNeutral } from './harmony';
import { apply, arcPath, ellipsePath, emptyRect, fitCurve, flarePath, insideFill, invert, isEmptyRect, linePath, mul, nearestOnPath, normRect, parseSvgD, pathBounds, piePath, polygonPath, rectPath, rectsTouch, reflectAbout, rotateAbout, scaleAbout, shearAbout, spiralPath, starPath, translate, unionRect } from './geometry';
import { hitTest, nodeTouchesRect, type Hit } from './hit';
import { penFor, type Pen } from './pen';
import { liveChildren } from './live';
import { buildMesh } from './mesh';
import { MESH_MIME, registerMesh, setMeshSource, type Mesh } from './modelmesh';
import { mapPaints, unlinked } from './ops/swatch-links';
import { addInside, align, arrange, clipsInside, drawInside, duplicateNodes, fillRuleTargets, groupNodes, makeClip, makeCompound, moveRelative, moveToParent, releaseClip, releaseCompound, setFillRule, setProps, transformNodes, ungroupNodes, type AlignAction, type ArrangeOrder, type OpResult } from './ops/objects';
import { expandAppearance, expandFx } from './ops/expand';
import { duplicateLayers, flattenArtwork, hiddenArt, mergeLayers, releaseToLayers, reverseOrder } from './ops/layers';
import { allTargets, expandCornersOp, setCornersOp, type CornerTargets } from './ops/corner-ops';
import type { CornerSpec } from './types';
import { clampArtboardSide } from './types';
import { convertLive, editLive, type ConvertKind, type LivePatch } from './ops/live-shapes';
import { addTextStyle, applyCharStyle, applyParaStyle, deleteTextStyle, fontsUsed, redefineTextStyle, renameTextStyle, replaceFont, type FontUse, type TextStyleKind } from './ops/text-styles';
import { anchorCount, mixPathfinder, objectOnPath, trapShapes, ungroupAll, type OnPathArgs, type TrapArgs } from './ops/illustrator';
import { expandGradients } from './ops/gradient-expand';
import { expandCompoundShape, geometryOf, pathOperation, pathfinder, releaseCompoundShape, setShapeMode, shapeBuild, shapeCrafterCut, shapeCrafterEdge, shapeCrafterLineFaces, shapeCrafterMerged, shapeCrafterPieces, type CrafterOpts, type PathOp, type PathOpArgs, type PathfinderOp } from './ops/paths';
import { isLive, liveExpanded, pathfinderOptions, setPathfinderOptions, type PathfinderOptions } from './pathfinder';
import { basicAppearance, BLACK, effect, emptyAppearance, fill, firstFill, firstStroke, freeformGradient, hex, NONE, resolvePaint, sameColor, solid, stroke, toRgb, WHITE, withFirstFill, withFirstStroke } from './paint';
import { fillOf, hasOwn, strokeOf } from './own-paint';
import { intersections, splitAtOffsets } from './kernel';
import { edgePaths, faceContains, interiorOf, liveFaceNodes, liveFaces, type LiveFace } from './livepaint';
import { artChildren, sessionGeometry, type PatternGeometry, type PatternSession } from './pattern';
import { Project } from './project';
import { applySymbolism, bakedInstance, partArt, withPartEdit, type SymbolismArgs, type SymbolismMethod, type SymbolismOp } from './symbolism';
import { defaultSlice, findPart, isDynamic, registrationPoint, sessionArt, sessionStart, type SymbolRegistration, type SymbolSession } from './symbols';
import { symbolPartHit } from './hit';
import type { ImageLink, ImageNode, RGB, ShapeMode, SymbolDef } from './types';
import { DEFAULT_CHAR, DEFAULT_PARA, layoutText, plainText, styleSpans, touchSpans } from './text';
import { transformNode } from './transform';
import type { Appearance, Artboard, ExportAsset, ExportAssetItem, BlendMode, BrushDef, BrushKind, CharStyle, CharTouch,Color, Doc, EngineEvents, FillRule, GraphicStyle, LayerNode, Mat, Notice, Paint, ParaStyle, PathData, PathNode, PatternDef, Pt, Rect, StrokeItem, SubPath, TextNode, TextWrap, ToolId, TraceView, Units, VNode, GroupNode } from './types';
import { Viewport } from './viewport';
import { styleLibrary } from './style-libraries';
import type { SwatchLibrary } from './swatch-libraries';
import { paintKey, tinted } from './paint';
import { meshAddLine, meshFromMapper, meshRemoveLines, withMeshHandle, withMeshPoint, type MeshSpec } from './envelope';
import { envelopeFrame, envelopeMapper, envelopeOutline } from './live';
import { quadDistort } from './ops/distort';
import { puppetApply, puppetMesh, PuppetSolver } from './puppet';
import { dimensionNode, dimensionSpec } from './dimension';
import { expandedIntertwine, inArea, intertwineFlip as flipIntertwine, intertwineLasso, intertwineNode, intertwineOverlapping, weaveZones } from './intertwine';
import { shapePairs } from './shape-parts';
import { expandedShaper, recognizeShape, samplePolyline, shaperFill, shaperNode, shaperRegionAt, shaperRegions, shaperScribble, type ShapeKind, type ShaperOp } from './shaper';
import type { IntertwineSpec } from './types';
import { cleanData, graphNode, graphSpec, GRAPH_TYPES, restyleText, seriesOfPart } from './graph';
import { applyDataSetDoc, captureValues, kindFits, uniqueName, type ResolvedImage } from './variables';
import { History } from './history';
import { editPath, lowerNode, migrateDoc, withEditPath } from './kinds';
import { patchJoints, sharedJoint, type Joint } from './joints';
import { keepPointIds } from './point-ids';
import { pointCorrespondence, type PointMap } from './point-map';
import { lockedChange } from './guard';
import { collectClipboardExt, docUses, mergeClipboardExt } from './clipboard';
import { vf, vt } from '../i18n/text';
import { withDefaults } from './color-management';
import type { ColorSettings } from './types';
import type { DataSet, GraphColumnDesign, GraphData, GraphDesign, GraphSeriesType, GraphSpec, GraphType, Variable, VariableKind } from './types';
import { cornerScale, rectCorners } from './geometry';
import type { DimensionSpec, EnvelopeNode, EnvelopeOptions, EnvelopeSpec } from './types';
import type { PerspGrid, PerspPlane, PerspView } from './types';
import { attachKeep, attachPlace, DEFAULT_PERSP_VIEW, gridOf, leafPlaneBounds, mapLeaves, moveLeaf, perspLeaves, placeMatrix, planeAt, planeDeltaWorld, planeLocalRect, presetGrid, releaseNode, reprojectDoc, sanitizeGrid, scaleLeaf, type PlaneDelta } from './perspective';

const styleLinked = (n: VNode, st: GraphicStyle): boolean => JSON.stringify(n.ap) === JSON.stringify(st.ap) && (n.kind === 'text' || (n.opacity === st.opacity && n.blend === st.blend));
const withStyle = (n: VNode, st: GraphicStyle): VNode => (n.kind === 'text' ? { ...n, ap: st.ap, style: st.id } : { ...n, ap: st.ap, opacity: st.opacity, blend: st.blend, style: st.id });

export * from './types';
export { Project } from './project';
export { documentInfo, documentInfoText, type DocumentInfo } from './document-info';
export type { SymbolismArgs, SymbolismMethod, SymbolismOp } from './symbolism';
export const SYMBOLISM_NAMES: Record<SymbolismOp, string> = { shift: 'Symbol Shifter', scrunch: 'Symbol Scruncher', size: 'Symbol Sizer', spin: 'Symbol Spinner', stain: 'Symbol Stainer', screen: 'Symbol Screener', style: 'Symbol Styler' };
export { Viewport } from './viewport';
export { registerNodeKind, nodeKind, nodeKinds, isKindNode, lowerNode, lowerDoc, registerLowering, type Lowering, canConvertToPath, convertToPath, editPath, withEditPath, migrateDoc, type NodeKindModule, type KindPart } from './kinds';
export { JOINTS, jointOf, type Joint } from './joints';
export { keepPointIds } from './point-ids';
export { pointCorrespondence, type PointMap, type PointRef, type AddedPoint, type DroppedPoint } from './point-map';
export { setCanvasFactory, type CanvasFactory, type AnyCanvas } from './canvas';
export { lockedChange } from './guard';
export { clipIndexOf, clipParts } from './doc';
export { registerClipboardExt, type ClipboardExt } from './clipboard';
export { docSvg, type DocSvgOptions } from './svg';
export { drawsOwn, fillOf, hasOwn, onlyType, ownArt, strokeOf } from './own-paint';

export interface ViewFlags {
  outline: boolean; rulers: boolean; guides: boolean; guidesLocked: boolean; grid: boolean; smartGuides: boolean; smartLabels: boolean; smartMeasure: boolean; smartHighlight: boolean; smartSpacing: boolean; snapGrid: boolean; snapPoint: boolean;
  boundingBox: boolean; edges: boolean; artboards: boolean; threads: boolean; transparencyGrid: boolean; previewBounds: boolean; scaleStrokes: boolean;
  transformPatterns: boolean; scaleCorners: boolean; cornerWidget: boolean; gradientAnnotator: boolean; pixelPreview: boolean; snapPixel: boolean;
  overprintPreview: boolean; separation: null | 'C' | 'M' | 'Y' | 'K' | string;
}
export interface ToolOptions {
  polygonSides: number; starPoints: number; starRatio: number; cornerRadius: number; spiralDecay: number; spiralSegments: number; flareRays: number;
  gridRows: number; gridCols: number; pencilFidelity: number; pencilSmooth: number; keepSelected: boolean; brushSize: number; blobSize: number;
  eraserSize: number; widthPreset: string; magicTolerance: number; symbolDensity: number; symbolIntensity: number; symbolMethod: SymbolismMethod; meshRows: number; meshCols: number; blendSteps: number;
  shapeMode: 'normal' | 'behind' | 'inside'; textMode: 'point' | 'area' | 'path'; vertical: boolean; arcConvex: boolean; liquifySize: number; liquifyKind: string; crafterShow: boolean;
  crafterGap: boolean; crafterGapSize: string; crafterGapCustom: number; crafterOpenClosed: boolean; crafterSplit: boolean; crafterColor: string; crafterSelect: string; crafterHiFill: boolean; crafterHiStroke: boolean; crafterHiColor: RGB;
  ftMode?: 'transform' | 'perspective' | 'free'; ftConstrain?: boolean;
  puppetExpand?: number; puppetMesh?: boolean; dim?: Partial<DimensionSpec>; dimPick?: 'center' | 'three';
  graph?: Partial<GraphSpec>;
}
export interface ClipboardData { stamp: string; nodes: VNode[]; symbols: Doc['symbols']; swatches: Doc['swatches']; patterns: Doc['patterns']; brushes: Doc['brushes']; images: Doc['images']; designs?: GraphDesign[]; assets: Map<string, Blob>; bounds: Rect; ext?: Record<string, unknown> }

export interface OutlineRun { d: PathData; style: CharStyle }

export type RecordedOp =
  | { op: 'transform'; m: Mat; c: Pt; copy: boolean; name: string }
  | { op: 'add'; name: string; nodes: VNode[] }
  | { op: 'fill'; paint: Paint }
  | { op: 'stroke'; patch: Partial<StrokeItem> }
  | { op: 'props'; patch: Record<string, unknown> }
  | { op: 'style'; id: string };

export type SelectMode = 'replace' | 'add' | 'subtract' | 'toggle';
export interface ErrorEntry { at: number; what: string; message: string }

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

export class Engine extends Emitter<EngineEvents> {
  projects: Project[] = [];
  private currentId: string | null = null;
  tool: ToolId = 'selection';
  fillPaint: Paint = solid(WHITE);
  strokePaint: Paint = solid(BLACK);
  strokeWidth = 1;
  fillPicked = false;
  activeSlot: 'fill' | 'stroke' = 'fill';
  newArtBasic = true;
  maskDefaults = { clip: true, invert: false };
  /** How Make Clipping Mask and the clipping mask of a layer work: top, as in Illustrator (the top object clips and loses
   *  its paint), or under, as in Rive (the bottom object clips, its fill under the clipped objects and its stroke over them). */
  clipStyle: 'top' | 'under' = 'top';
  colorDefaults: ColorSettings = {};
  view: ViewFlags = { outline: false, rulers: true, guides: true, guidesLocked: false, grid: false, smartGuides: true, smartLabels: true, smartMeasure: true, smartHighlight: true, smartSpacing: true, snapGrid: false, snapPoint: true, boundingBox: true, edges: true, artboards: true, threads: true, transparencyGrid: false, previewBounds: false, scaleStrokes: true, transformPatterns: true, scaleCorners: true, cornerWidget: true, gradientAnnotator: true, pixelPreview: false, snapPixel: false, overprintPreview: false, separation: null };
  options: ToolOptions = { polygonSides: 6, starPoints: 5, starRatio: 0.5, cornerRadius: 0, spiralDecay: 0.8, spiralSegments: 10, flareRays: 15, gridRows: 5, gridCols: 5, pencilFidelity: 0.5, pencilSmooth: 0.3, keepSelected: false, brushSize: 3, blobSize: 12, eraserSize: 12, widthPreset: 'uniform', magicTolerance: 32, symbolDensity: 5, symbolIntensity: 5, symbolMethod: 'user', meshRows: 4, meshCols: 4, blendSteps: 8, shapeMode: 'normal', textMode: 'point', vertical: false, arcConvex: true, liquifySize: 60, liquifyKind: 'warp', crafterShow: true, crafterGap: false, crafterGapSize: 'small', crafterGapCustom: 3, crafterOpenClosed: true, crafterSplit: false, crafterColor: 'artwork', crafterSelect: 'freeform', crafterHiFill: true, crafterHiStroke: true, crafterHiColor: { r: 255, g: 79, b: 79 } };
  currentBrush: string | null = null;
  currentSymbol: string | null = null;
  currentStyle: string | null = null;
  clipboard: ClipboardData | null = null;
  readonly failures: ErrorEntry[] = [];
  lastTransform: { m: Mat; copy: boolean } | null = null;
  /** How a host shows the document when it stretches or slants it (a block with unequal scales): from the document to
   *  what is seen, with the host's turn left out and area 1, and back. Null when shapes are seen as they are. */
  shown: { to: Mat; from: Mat } | null = null;
  /** The pen lines are drawn with in that view, as wide all round as they look in an even one; null in an even one. */
  get pen(): Pen | null {
    const s = this.shown;
    if (!s) return null;
    if (this.penOf !== s) { this.penOf = s; this.penNow = penFor(s.to); }
    return this.penNow;
  }
  private penOf: object | null = null;
  private penNow: Pen | null = null;
  setShown(m: Mat | null): void {
    const w = m ? Math.hypot(m[0], m[1]) : 0, det = m ? m[0] * m[3] - m[1] * m[2] : 0, z = Math.sqrt(Math.abs(det));
    const to: Mat = m && w > 1e-9 && z > 1e-9 ? [w / z, 0, (m[0] * m[2] + m[1] * m[3]) / (w * z), det / (w * z), 0, 0] : [1, 0, 0, 1, 0, 0];
    if (Math.abs(to[0] - 1) + Math.abs(to[2]) + Math.abs(to[3] - 1) < 1e-6) { this.shown = null; return; }
    const was = this.shown?.to;
    if (!was || was.some((v, i) => Math.abs(v - to[i]) > 1e-9)) this.shown = { to, from: invert(to) };
  }
  /** A turn or a reflection `m` (its a, b, c and d) about a document point, made in what is seen. */
  turned(m: Mat, at: Pt): Mat {
    const s = this.shown, l = s ? mul(s.from, mul([m[0], m[1], m[2], m[3], 0, 0], s.to)) : m;
    return [l[0], l[1], l[2], l[3], at.x - l[0] * at.x - l[2] * at.y, at.y - l[1] * at.x - l[3] * at.y];
  }
  get xfOpts(): { strokes: boolean; patterns: boolean; gradients: boolean; shown?: Mat } { return { strokes: this.view.scaleStrokes, patterns: this.view.transformPatterns, gradients: true, shown: this.shown?.to }; }
  lastEffect: { id: string; params: Record<string, number | string | boolean> } | null = null;
  overlay: { lines: Array<{ x1: number; y1: number; x2: number; y2: number }>; label: string | null; at: Pt | null; tags: Array<{ x: number; y: number; v: number }> } = { lines: [], label: null, at: null, tags: [] };
  private busy = 0;
  private gestureDepth = 0;
  private gestureEdits = 0;
  private dragBase: Doc | null = null;
  private dragName = '';
  private bakes: ReadonlyMap<string, VNode> | null = null;

  private static live: Engine | null = null;
  /** The engine that traced pictures and 3D models report to: the newest one, until `attach` names another. */
  static get attached(): Engine | null { return Engine.live; }
  static detach(): void {
    Engine.live = null;
    onTraceReady(() => undefined);
    setMeshSource(() => undefined, () => undefined);
  }

  constructor() {
    super();
    this.attach();
  }

  attach(): void {
    Engine.live = this;
    onTraceReady(() => { invalidateLayers(); this.emit('render', null); });
    setMeshSource((key) => { for (const p of this.projects) { const b = p.assets.get(key); if (b) return b; } return undefined; }, () => { invalidateLayers(); this.emit('render', null); });
  }

  get current(): Project | null { return this.projects.find((p) => p.id === this.currentId) ?? null; }
  get doc(): Doc | null { return this.current?.doc ?? null; }

  notice(text: string, kind: Notice['kind'] = 'info'): void {
    if (kind === 'error') { this.failures.push({ at: Date.now(), what: 'Engine', message: text }); if (this.failures.length > 100) this.failures.shift(); }
    this.emit('notice', { text, kind });
  }
  async task<T>(fn: () => Promise<T>): Promise<T> {
    this.busy++;
    if (this.busy === 1) this.emit('busy', true);
    try { return await fn(); } finally { this.busy--; if (!this.busy) this.emit('busy', false); }
  }
  get isBusy(): boolean { return this.busy > 0; }

  refresh(): void {
    invalidateBounds();
    for (const k of ['doc', 'selection', 'history', 'render', 'options'] as const) this.emit(k, null);
  }
  repaint(): void { this.emit('render', null); }

  newDocument(w: number, h: number, opts: { title?: string; units?: Units; colorMode?: 'rgb' | 'cmyk'; artboards?: number } = {}): Project {
    const d = newDoc(w, h, opts);
    d.brushes = defaultBrushes(newId);
    this.fillPicked = false; this.fillPaint = solid(WHITE); this.strokePaint = solid(BLACK); this.strokeWidth = 1;
    const created = this.addProject(d, opts.title ?? 'Untitled');
    this.emit('colors', null);
    return created;
  }

  addProject(doc: Doc, name: string): Project {
    const p = new Project(newId('d'), reflow(migrateDoc(withDefaults(doc, this.colorDefaults))), name);
    p.viewport.width = this.viewSize.w || p.viewport.width;
    p.viewport.height = this.viewSize.h || p.viewport.height;
    const ab = doc.artboards[0];
    if (ab) p.viewport.fitRect(ab.x, ab.y, ab.w, ab.h);
    this.projects.push(p);
    this.currentId = p.id;
    this.emit('projects', null);
    this.emit('active', null);
    this.emit('viewport', null);
    this.refresh();
    return p;
  }
  switchTo(id: string): void {
    if (id === this.currentId || !this.projects.some((p) => p.id === id)) return;
    this.cancelDrag();
    this.currentId = id;
    this.emit('projects', null); this.emit('active', null); this.emit('viewport', null); this.refresh();
  }
  closeProject(id: string): void {
    const i = this.projects.findIndex((p) => p.id === id);
    if (i < 0) return;
    this.projects.splice(i, 1);
    if (this.currentId === id) this.currentId = this.projects[Math.min(i, this.projects.length - 1)]?.id ?? null;
    this.emit('projects', null); this.emit('active', null); this.emit('viewport', null); this.refresh();
  }
  markSaved(p: Project, name: string, libraryName: string | null): void { p.name = name; p.libraryName = libraryName; p.history.markSaved(); this.emit('projects', null); this.emit('history', null); }

  edit(name: string, fn: (doc: Doc, p: Project) => Doc | { doc: Doc; select?: string[] | null }, opts: { keepAnchors?: boolean; merge?: boolean; mergeKey?: string } = {}): boolean {
    const p = this.current;
    if (!p) return false;
    if (this.dragBase) this.cancelDrag();
    try {
      const r = fn(p.doc, p);
      const made = this.syncSymbolEdit(p, reflow('layers' in r ? r : r.doc)), sel = 'layers' in r ? undefined : r.select;
      if (made === p.doc && sel === undefined) return false;
      if (this.refused(p.doc, made)) return false;
      const next = made === p.doc ? made : this.kept(name, p.doc, made);
      p.doc = next;
      if (sel) p.selection = new Set(sel);
      this.pruneSelection(p, opts.keepAnchors);
      const burst = this.gestureDepth > 0 && this.gestureEdits > 0;
      const pushed = p.history.push(name, next, [...p.selection], opts.merge || burst, burst ? undefined : opts.mergeKey);
      if (pushed) this.gestureEdits++;
      this.refresh();
      if (pushed) this.committed(name, next, p.history.merged);
      return true;
    } catch (err) {
      this.notice(`${name}: ${message(err)}`, 'error');
      return false;
    }
  }

  private pruneSelection(p: Project, keepAnchors = true): void {
    for (const id of [...p.selection]) if (!findNode(p.doc, id)) p.selection.delete(id);
    for (const id of [...p.layerSel]) if (findNode(p.doc, id)?.kind !== 'layer') p.layerSel.delete(id);
    for (const id of [...p.anchors.keys()]) if (!findNode(p.doc, id) || !keepAnchors) p.anchors.delete(id);
    if (!findNode(p.doc, p.activeLayer) || layerOf(p.doc, p.activeLayer)?.id !== p.activeLayer) p.activeLayer = p.doc.layers[p.doc.layers.length - 1]?.id ?? '';
    if (p.isolation && !findNode(p.doc, p.isolation)) p.isolation = null;
    if (p.patternEdit && !findNode(p.doc, p.patternEdit.group)) { p.patternEdit = null; if (p.isolation) p.isolation = null; }
    if (p.symbolEdit && !findNode(p.doc, p.symbolEdit.group)) { p.symbolEdit = null; if (p.isolation) p.isolation = null; }
    if (this.symbolPart && !p.selection.has(this.symbolPart.instance)) this.symbolPart = null;
  }

  beginGesture(): void { if (this.gestureDepth++ === 0) { this.gestureEdits = 0; setTraceDraft(true); } }
  endGesture(): void {
    this.gestureDepth = Math.max(0, this.gestureDepth - 1);
    if (this.gestureDepth === 0 && setTraceDraft(false)) { invalidateLayers(); this.emit('render', null); }
  }
  private step: { p: Project; at: number } | null = null;
  beginStep(): void { const p = this.current; this.step = p ? { p, at: p.history.mark() } : null; }
  endStep(): void { const s = this.step; this.step = null; if (s && s.p.history.squash(s.at)) this.emit('history', null); }

  recorder: ((op: RecordedOp) => void) | null = null;
  recordMute = 0;
  private dragXf: { m: Mat; copy: boolean; c: Pt } | null = null;
  private rec(op: RecordedOp): void { if (this.recorder && this.recordMute === 0) this.recorder(op); }
  noteDragTransform(m: Mat, copy: boolean): void {
    const p = this.current, base = this.dragBase;
    if (!p || !base) return;
    const c = this.dragXf?.c ?? (() => { const b = selectionBounds(base, topObjects(base, p.selection).map((id) => findNode(base, id)).filter((n): n is VNode => !!n), false); return { x: b.x + b.w / 2, y: b.y + b.h / 2 }; })();
    this.dragXf = { m, copy, c };
  }
  playOp(op: RecordedOp): boolean {
    switch (op.op) {
      case 'transform': {
        const b = this.selectionBounds(false);
        if (!b) return false;
        const c = { x: b.x + b.w / 2, y: b.y + b.h / 2 }, t = apply(op.m, op.c.x, op.c.y), m: Mat = [op.m[0], op.m[1], op.m[2], op.m[3], 0, 0];
        return this.transform(mul(translate(c.x + t.x - op.c.x, c.y + t.y - op.c.y), mul(m, translate(-c.x, -c.y))), { copy: op.copy, name: op.name });
      }
      case 'add': return this.addNodes(op.name, op.nodes.map((n) => cloneNode(n))).length > 0;
      case 'fill': if (!this.hasSelection) return false; this.setFill(op.paint); return true;
      case 'stroke': if (!this.hasSelection) return false; this.setStroke(op.patch); return true;
      case 'props': if (!this.hasSelection) return false; this.setObjectProps(op.patch as Parameters<Engine['setObjectProps']>[0]); return true;
      case 'style': if (!this.hasSelection) return false; this.applyGraphicStyle(op.id); return true;
      default: return false;
    }
  }
  beginDrag(name: string): void { const p = this.current; if (!p) return; this.dragBase = p.doc; this.dragName = name; this.dragXf = null; }
  dragTo(doc: Doc): void { const p = this.current; if (!p || !this.dragBase || this.refused(this.dragBase, doc)) return; p.doc = this.syncSymbolEdit(p, reflow(doc)); invalidateBounds(); this.emit('render', null); }
  reflowAll(): void { for (const p of this.projects) { if (p.id === this.currentId && this.dragBase) continue; const d = reflow(p.doc); if (d !== p.doc) p.doc = d; } this.refresh(); }
  get dragging(): boolean { return this.dragBase !== null; }
  get dragOrigin(): Doc | null { return this.dragBase; }
  commitDrag(select?: string[]): boolean {
    const p = this.current;
    if (!p || !this.dragBase) return false;
    const changed = p.doc !== this.dragBase;
    if (changed) p.doc = this.kept(this.dragName, this.dragBase, p.doc);
    this.dragBase = null;
    if (select) p.selection = new Set(select);
    this.pruneSelection(p);
    const pushed = changed && p.history.push(this.dragName, p.doc, [...p.selection]);
    const xf = this.dragXf;
    this.dragXf = null;
    if (changed && xf) { this.lastTransform = { m: xf.m, copy: xf.copy }; this.rec({ op: 'transform', m: xf.m, c: xf.c, copy: xf.copy, name: this.dragName }); }
    this.refresh();
    if (pushed) this.committed(this.dragName, p.doc, p.history.merged);
    return changed;
  }
  cancelDrag(): void { const p = this.current; if (!p || !this.dragBase) return; p.doc = this.dragBase; this.dragBase = null; this.dragXf = null; this.refresh(); }

  private toolDepth = 0;
  private refusedAt = 0;
  asTool<T>(fn: () => T): T {
    this.toolDepth++;
    try { return fn(); } finally { this.toolDepth--; }
  }
  get inTool(): boolean { return this.toolDepth > 0; }
  private refused(before: Doc, after: Doc): boolean {
    if (!this.toolDepth || !lockedChange(before, after)) return false;
    const now = Date.now();
    if (now - this.refusedAt > 1500) this.notice(vt('Hidden or locked layers and objects cannot be edited. Show or unlock them first.'), 'info');
    this.refusedAt = now;
    return true;
  }
  commitHook: ((name: string, before: Doc, after: Doc, points?: PointMap) => Doc) | null = null;
  pointIds = false;
  private lastPoints: PointMap | undefined;
  private kept(name: string, before: Doc, after: Doc): Doc {
    let out = this.pointIds ? keepPointIds(before, after) : after;
    const points = this.pointIds ? pointCorrespondence(before, out) : undefined;
    this.lastPoints = points;
    if (this.commitHook) {
      try { out = this.commitHook(name, before, out, points) ?? out; } catch (err) { this.notice(`${name}: ${message(err)}`, 'error'); }
    }
    return out;
  }
  private committed(name: string, doc: Doc, merge: boolean): void {
    const points = this.lastPoints;
    this.lastPoints = undefined;
    this.emit('commit', points ? { name, doc, merge, points } : { name, doc, merge });
  }
  replaceDocument(doc: Doc, opts: { selection?: string[]; keepAnchors?: boolean } = {}): void {
    const p = this.current;
    if (!p) return;
    if (this.dragBase) { this.dragBase = null; this.dragXf = null; }
    p.doc = reflow(migrateDoc(this.pointIds ? keepPointIds(p.doc, doc) : doc));
    if (opts.selection) p.selection = new Set(opts.selection);
    this.pruneSelection(p, opts.keepAnchors ?? true);
    this.refresh();
  }

  undo(steps = 1): boolean { const p = this.current; if (!p) return false; let s = null; for (let i = 0; i < steps; i++) s = p.history.undo() ?? s; if (!s) return false; this.restore(p, s.doc, s.selection); return true; }
  redo(steps = 1): boolean { const p = this.current; if (!p) return false; let s = null; for (let i = 0; i < steps; i++) s = p.history.redo() ?? s; if (!s) return false; this.restore(p, s.doc, s.selection); return true; }
  jumpHistory(i: number): void { const p = this.current; if (!p) return; const s = p.history.jump(i); if (s) this.restore(p, s.doc, s.selection); }
  get historySteps(): { names: string[]; current: number } { return this.current?.history.steps() ?? { names: [], current: 0 }; }
  private restore(p: Project, doc: Doc, sel: string[]): void { this.cancelDrag(); p.doc = reflow(doc); p.selection = new Set(sel); p.anchors.clear(); this.pruneSelection(p); this.refresh(); }

  private viewSize = { w: 0, h: 0 };
  setViewSize(w: number, h: number): void { this.viewSize = { w, h }; for (const p of this.projects) { if (p.viewport.width === w && p.viewport.height === h) continue; const ab = p.doc.artboards[p.activeArtboard]; const fitted = p.viewport.fitted; p.viewport.resize(w, h); if (fitted && ab) p.viewport.fitRect(ab.x, ab.y, ab.w, ab.h); } this.emit('viewport', null); }
  zoomTo(z: number, at?: Pt): void { const p = this.current; if (!p) return; const v = p.viewport; v.zoomAt(z, at?.x ?? v.centerX, at?.y ?? v.height / 2); this.emit('viewport', null); }
  zoomStep(dir: 1 | -1, at?: Pt): void {
    const p = this.current; if (!p) return;
    const steps = [0.0313, 0.0417, 0.0625, 0.0833, 0.125, 0.1667, 0.25, 0.3333, 0.5, 0.6667, 1, 1.5, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 640];
    const z = p.viewport.zoom, next = dir > 0 ? steps.find((s) => s > z * 1.001) ?? steps[steps.length - 1] : [...steps].reverse().find((s) => s < z / 1.001) ?? steps[0];
    this.zoomTo(next, at);
  }
  fit(): void { const p = this.current; if (!p) return; const ab = p.doc.artboards[p.activeArtboard] ?? p.doc.artboards[0]; if (ab) p.viewport.fitRect(ab.x, ab.y, ab.w, ab.h); this.emit('viewport', null); }
  fitAll(): void {
    const p = this.current; if (!p) return;
    let r = p.doc.artboards.reduce((a, b) => unionRect(a, { x: b.x, y: b.y, w: b.w, h: b.h }), emptyRect());
    for (const l of p.doc.layers) { const b = visualBounds(p.doc, l); if (!isEmptyRect(b)) r = unionRect(r, b); }
    if (!isEmptyRect(r)) p.viewport.fitRect(r.x, r.y, r.w, r.h);
    this.emit('viewport', null);
  }
  fitSelection(): void { const p = this.current; if (!p) return; const b = this.selectionBounds(); if (!b) return; p.viewport.fitRect(b.x, b.y, Math.max(b.w, 1), Math.max(b.h, 1), 80); this.emit('viewport', null); }
  pan(dx: number, dy: number): void { const p = this.current; if (!p) return; p.viewport.panBy(dx, dy); this.emit('viewport', null); }
  setViewRotation(deg: number): void { const p = this.current; if (!p) return; p.viewport.rotation = ((deg % 360) + 360) % 360; this.emit('viewport', null); }
  private overprintBeforeSeparations: boolean | null = null;
  setView(patch: Partial<ViewFlags>): void {
    if ('separation' in patch && patch.separation !== this.view.separation) {
      if (patch.separation && this.overprintBeforeSeparations === null) { this.overprintBeforeSeparations = this.view.overprintPreview; patch = { ...patch, overprintPreview: true }; }
      else if (!patch.separation && this.overprintBeforeSeparations !== null) { patch = { ...patch, overprintPreview: this.overprintBeforeSeparations }; this.overprintBeforeSeparations = null; }
    }
    this.view = { ...this.view, ...patch }; cornerScale.on = this.view.scaleCorners; this.emit('options', null); this.emit('render', null); this.emit('overlay', null); }
  update(patch: Partial<ToolOptions>): void { if (patch.shapeMode && patch.shapeMode !== this.options.shapeMode) this.insideOf = null; this.options = { ...this.options, ...patch }; this.emit('options', null); }
  setTool(id: ToolId): void { if (this.tool === id) return; this.tool = id; this.emit('tool', null); this.emit('overlay', null); }
  setOverlay(o: Partial<Engine['overlay']>): void { this.overlay = { ...this.overlay, ...o }; this.emit('overlay', null); }
  clearOverlay(): void { if (!this.overlay.lines.length && !this.overlay.label && !this.overlay.tags.length) return; this.overlay = { lines: [], label: null, at: null, tags: [] }; this.emit('overlay', null); }

  selectedIds(): string[] { const p = this.current; return p ? inDocOrder(p.doc, p.selection) : []; }
  selected(): VNode[] { const p = this.current; return p ? this.selectedIds().map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n) : []; }
  targetIds(ids?: string[] | null): string[] { const p = this.current; if (!p) return []; return ids && ids.length ? ids.filter((id) => !!findNode(p.doc, id)) : topObjects(p.doc, p.selection); }
  get hasSelection(): boolean { return (this.current?.selection.size ?? 0) > 0; }
  selectionBounds(preview = this.view.previewBounds): Rect | null {
    const p = this.current;
    if (!p || !p.selection.size) return null;
    const b = selectionBounds(p.doc, topObjects(p.doc, p.selection).map((id) => findNode(p.doc, id) as VNode).filter(Boolean), preview);
    return isEmptyRect(b) ? null : b;
  }
  select(ids: string[], mode: SelectMode = 'replace'): void {
    const p = this.current; if (!p) return;
    p.layerTarget = null;
    p.layerSel.clear();
    const valid = ids.filter((id) => { const n = findNode(p.doc, id); return !!n && n.kind !== 'layer' && !isLocked(p.doc, id) && isVisible(p.doc, id); });
    const s = mode === 'replace' ? new Set<string>() : new Set(p.selection);
    for (const id of valid) {
      if (mode === 'subtract') s.delete(id);
      else if (mode === 'toggle') { if (s.has(id)) s.delete(id); else s.add(id); }
      else s.add(id);
    }
    p.selection = s;
    this.symbolPart = null;
    for (const id of [...p.anchors.keys()]) if (!s.has(id)) p.anchors.delete(id);
    const first = valid[valid.length - 1];
    if (first) { const l = layerOf(p.doc, first); if (l) p.activeLayer = l.id; }
    p.history.noteSelection([...s]);
    this.emit('selection', null); this.emit('render', null); this.emit('overlay', null); this.emit('options', null);
  }
  deselect(): void { this.select([], 'replace'); }
  targetLayer(id: string): void {
    const p = this.current, l = p ? findNode(p.doc, id) : null;
    if (!p || !l || l.kind !== 'layer') return;
    this.select(l.children.filter((c) => !c.locked && !c.hidden).map((c) => c.id));
    p.layerTarget = id;
    p.activeLayer = id;
    this.emit('selection', null);
  }
  appearanceTarget(): VNode | null {
    const p = this.current; if (!p) return null;
    const l = p.layerTarget ? findNode(p.doc, p.layerTarget) : null;
    return l && l.kind === 'layer' ? l : this.selected()[0] ?? null;
  }
  selectAll(onArtboard = false): void {
    const p = this.current; if (!p) return;
    const ab = p.doc.artboards[p.activeArtboard];
    const base = p.isolation ? (childrenOf(findNode(p.doc, p.isolation) as VNode) ?? []) : p.doc.layers.flatMap((l) => this.layerObjects(l));
    this.select(base.filter((n) => !n.locked && !n.hidden && (!onArtboard || !ab || rectsTouch(geomBounds(p.doc, n), { x: ab.x, y: ab.y, w: ab.w, h: ab.h }))).map((n) => n.id));
  }
  private layerObjects(l: VNode): VNode[] { if (l.hidden || l.locked) return []; return (childrenOf(l) ?? []).flatMap((c) => (c.kind === 'layer' ? this.layerObjects(c) : [c])); }
  selectInverse(): void {
    const p = this.current; if (!p) return;
    const all = p.doc.layers.flatMap((l) => this.layerObjects(l)).map((n) => n.id);
    this.select(all.filter((id) => !p.selection.has(id)));
  }
  selectInRect(r: Rect, mode: SelectMode, deep: boolean): void { this.selectWhere((doc, n) => nodeTouchesRect(doc, n, r), mode, deep); }
  selectWhere(test: (doc: Doc, n: VNode) => boolean, mode: SelectMode, deep: boolean): void {
    const p = this.current; if (!p) return;
    const ids: string[] = [];
    const visit = (nodes: VNode[]): void => {
      for (const n of nodes) {
        if (n.hidden || n.locked) continue;
        if (n.kind === 'layer') { if (!n.template) visit(n.children); continue; }
        if (deep && (n.kind === 'group' || n.kind === 'compound')) { visit(n.kind === 'compound' ? n.children : n.children); continue; }
        if (n.kind === 'envelope' && n.editContents) { visit(n.children); continue; }
        if (test(p.doc, n)) ids.push(n.id);
      }
    };
    const base = p.isolation ? (childrenOf(findNode(p.doc, p.isolation) as VNode) ?? []) : p.doc.layers;
    visit(base);
    this.select(ids, mode);
  }
  hit(pt: Pt, tolPx = 4, exclude?: Set<string>): Hit | null { const p = this.current; if (!p) return null; return hitTest(p.doc, pt, { tol: tolPx / p.viewport.zoom, outline: this.view.outline, exclude, pen: this.pen }); }
  selectBehind(pt: Pt, skip: Set<string>): string | null {
    const p = this.current; if (!p) return null;
    for (const id of p.selection) skip.add(this.selectableFor(id));
    let h = this.hit(pt, 4, skip);
    if (!h) { skip.clear(); h = this.hit(pt, 4); }
    if (!h) return null;
    const id = this.selectableFor(h.id);
    this.select([id]);
    return id;
  }
  selectSimilar(refId: string, c: { fill?: number | null; stroke?: number | null; weight?: number | null; opacity?: number | null; blend?: boolean }, mode: SelectMode = 'replace'): number {
    const p = this.current; if (!p) return 0;
    const ref = findNode(p.doc, refId);
    if (!ref) return 0;
    const paintKey = (n: VNode, kind: 'fill' | 'stroke'): Paint | null => { if (n.kind === 'text') { const st = n.spans[0]?.style; return st ? (kind === 'fill' ? st.fill : st.stroke) : null; } const i = kind === 'fill' ? firstFill(n.ap) : firstStroke(n.ap); return i ? resolvePaint(p.doc, i.paint) : { type: 'none' }; };
    const near = (a: Paint | null, b: Paint | null, tol: number): boolean => {
      if (!a || !b) return a === b;
      const cols = (x: Paint): Color[] | null => (x.type === 'none' ? [] : x.type === 'color' ? [x.color] : x.type === 'gradient' ? (x.gradient.points?.length ? x.gradient.points.map((q) => q.color) : x.gradient.stops.map((s) => s.color)) : null);
      const ca = cols(a), cb = cols(b);
      if (!ca || !cb) return JSON.stringify(a) === JSON.stringify(b);
      if (a.type !== b.type || ca.length !== cb.length) return false;
      return ca.every((x, i) => { const u = toRgb(x), v = toRgb(cb[i]); return Math.max(Math.abs(u.r - v.r), Math.abs(u.g - v.g), Math.abs(u.b - v.b)) <= tol; });
    };
    const weight = (n: VNode): number => (n.kind === 'text' ? n.spans[0]?.style.strokeWidth ?? 0 : firstStroke(n.ap)?.width ?? 0);
    const rf = paintKey(ref, 'fill'), rs = paintKey(ref, 'stroke');
    const ok = (n: VNode): boolean =>
      (c.fill == null || near(paintKey(n, 'fill'), rf, c.fill)) && (c.stroke == null || near(paintKey(n, 'stroke'), rs, c.stroke)) &&
      (c.weight == null || Math.abs(weight(n) - weight(ref)) <= c.weight) && (c.opacity == null || Math.abs(n.opacity - ref.opacity) * 100 <= c.opacity) && (!c.blend || n.blend === ref.blend);
    const ids = allNodes(p.doc).filter((n) => n.kind !== 'layer' && !n.locked && !n.hidden && ancestors(p.doc, n.id).every((a) => a.kind === 'layer') && ok(n)).map((n) => n.id);
    this.select(ids, mode);
    return ids.length;
  }
  selectableFor(hitId: string): string { const p = this.current; return p ? topSelectable(p.doc, hitId, p.isolation) : hitId; }
  setAnchors(id: string, set: Set<number> | null): void { const p = this.current; if (!p) return; if (set && set.size) p.anchors.set(id, set); else p.anchors.delete(id); this.emit('overlay', null); this.emit('selection', null); }
  clearAnchors(): void { const p = this.current; if (!p || !p.anchors.size) return; p.anchors.clear(); this.emit('overlay', null); }

  selectSame(attr: string, refId?: string): void {
    const p = this.current; if (!p) return;
    const ref = refId ? findNode(p.doc, refId) : this.selected()[0];
    if (!ref) return;
    const key = (n: VNode): string => {
      const f = firstFill(n.ap), s = firstStroke(n.ap);
      switch (attr) {
        case 'fill_color': return f ? JSON.stringify(resolvePaint(p.doc, f.paint)) : 'none';
        case 'stroke_color': return s ? JSON.stringify(resolvePaint(p.doc, s.paint)) : 'none';
        case 'stroke_weight': return s ? String(s.width) : '0';
        case 'fill_and_stroke': return `${f ? JSON.stringify(f.paint) : ''}|${s ? JSON.stringify(s.paint) : ''}`;
        case 'opacity': return String(n.opacity);
        case 'blending_mode': return n.blend;
        case 'appearance': return JSON.stringify(n.ap);
        case 'graphic_style': return n.style ?? '';
        case 'shape': return n.kind === 'path' && n.live ? n.live.kind : n.kind;
        case 'font_family': return n.kind === 'text' ? n.spans[0]?.style.font ?? '' : '\u0000';
        case 'font_size': return n.kind === 'text' ? String(n.spans[0]?.style.size) : '\u0000';
        case 'symbol_instance': return n.kind === 'symbol' ? n.symbol : '\u0000';
        default: return n.kind;
      }
    };
    const want = key(ref);
    this.select(allNodes(p.doc).filter((n) => n.kind !== 'layer' && !n.locked && key(n) === want && !ancestors(p.doc, n.id).some((a) => a.kind !== 'layer')).map((n) => n.id));
  }
  selectByKind(kind: 'open_paths' | 'stray_points' | 'text' | 'point_text' | 'area_text' | 'clipping_masks' | 'brush_strokes' | 'same_layers' | 'direction_handles'): void {
    const p = this.current; if (!p) return;
    const nodes = allNodes(p.doc).filter((n) => {
      if (n.locked || n.hidden) return false;
      switch (kind) {
        case 'open_paths': return n.kind === 'path' && n.d.some((sp) => !sp.closed);
        case 'stray_points': return n.kind === 'path' && n.d.every((sp) => sp.pts.length < 2);
        case 'text': return n.kind === 'text';
        case 'point_text': return n.kind === 'text' && n.mode === 'point';
        case 'area_text': return n.kind === 'text' && n.mode === 'area';
        case 'clipping_masks': return n.kind === 'group' && n.clip;
        case 'brush_strokes': return n.ap.items.some((i) => i.kind === 'stroke' && !!i.brush);
        case 'same_layers': { const ls = new Set(this.selectedIds().map((id) => layerOf(p.doc, id)?.id)); return n.kind !== 'layer' && ls.has(layerOf(p.doc, n.id)?.id) && ancestors(p.doc, n.id).every((a) => a.kind === 'layer'); }
        case 'direction_handles': return false;
      }
    });
    this.select(nodes.map((n) => n.id));
  }

  get activeLayer(): string { return this.current?.activeLayer ?? ''; }
  setActiveLayer(id: string): void { const p = this.current; if (!p || !findNode(p.doc, id)) return; p.activeLayer = id; this.emit('selection', null); }
  private insertionPoint(doc: Doc, p: Project, opts: { layer?: string; above?: string } = {}): { parent: IndexPath; index: number } {
    if (opts.above) { const ap = pathOf(doc, opts.above); if (ap) return { parent: ap.slice(0, -1), index: ap[ap.length - 1] + 1 }; }
    if (p.isolation && !opts.layer) { const ip = pathOf(doc, p.isolation); const n = ip ? nodeAt(doc, ip) : null; if (ip && n) return { parent: ip, index: (childrenOf(n) ?? []).length }; }
    let lid = opts.layer ?? p.activeLayer;
    if (!findNode(doc, lid) || findNode(doc, lid)?.kind !== 'layer') lid = doc.layers[doc.layers.length - 1]?.id ?? '';
    const lp = pathOf(doc, lid) as IndexPath;
    const l = nodeAt(doc, lp) as VNode;
    if (this.options.shapeMode === 'behind' && !opts.layer) return { parent: lp, index: 0 };
    return { parent: lp, index: (childrenOf(l) ?? []).length };
  }
  private insideOf: string | null = null;
  /** What Draw Inside draws into: a clip group that is there (`made`), or a selected shape to make one of. Of a line picked with the fill inside it, the fill. */
  private insideTarget(p: Project): { id: string; made: boolean } | null {
    const all = this.options.shapeMode === 'inside' ? this.selected() : [], shape = all.length === 2 ? this.pickedShapes()[0] : undefined;
    const sel = shape ? all.filter((s) => s.id === shape.fill) : all, n = sel[0];
    if (!n) return null;
    const home = parentOf(p.doc, n.id), clips = (g: VNode | null): g is GroupNode | LayerNode => (g?.kind === 'group' || g?.kind === 'layer') && !!g.clip && g.children.length > 1;
    if (home?.id === this.insideOf && sel.every((s) => parentOf(p.doc, s.id)?.id === home?.id)) return { id: home.id, made: true };
    if (sel.length > 1) return null;
    if (home?.kind === 'group' && home.children.length === 2 && home.children[0] === n && home.children[1].id === this.insideOf) return { id: this.insideOf, made: true };
    if (clips(n)) return { id: n.id, made: true };
    if (clips(home) && home.children[clipIndexOf(home)].id === n.id) return { id: home.id, made: true };
    return clipsInside(p.doc, n) ? { id: n.id, made: false } : null;
  }

  /** `first` changes the document ahead of the nodes in the same undo step (a style they are drawn with). */
  addNodes(name: string, nodes: VNode[], opts: { layer?: string; above?: string; select?: boolean; first?: (d: Doc) => Doc } = {}): string[] {
    const p = this.current;
    if (!p || !nodes.length) return [];
    if (!p.doc.layers.length) this.edit('New Layer', (d) => ({ ...d, layers: [makeLayer(vf('Layer {n}', { n: 1 }), 0)] }));
    const target = opts.layer || opts.above ? null : this.insideTarget(p), select = opts.select !== false ? nodes.map((n) => n.id) : target && !target.made ? [target.id] : undefined;
    const ok = this.edit(name, (was) => {
      const d = opts.first ? opts.first(was) : was;
      if (target) {
        const r = target.made ? addInside(d, target.id, nodes) : drawInside(d, target.id, nodes, this.clipStyle === 'under');
        this.insideOf = r.ids[0];
        return { doc: r.doc, select };
      }
      const at = this.insertionPoint(d, p, opts);
      return { doc: insertInto(d, at.parent, at.index, nodes), select };
    });
    if (ok && !opts.layer && !opts.above) this.rec({ op: 'add', name, nodes });
    return nodes.map((n) => n.id);
  }

  newArtAppearance(closed = true): Appearance {
    return { items: [fill(closed ? this.fillPaint : this.fillPaint), stroke(this.strokePaint, this.strokeWidth)], effects: [] };
  }
  makePath(d: PathData, extra: Partial<PathNode> = {}): PathNode {
    return { id: newId('p'), kind: 'path', d, rule: 'nonzero', opacity: 1, blend: 'normal', ap: this.newArtAppearance(d.every((s) => s.closed)), ...extra };
  }
  shapePath(kind: string, x: number, y: number, w: number, h: number, extra: { radius?: number; sides?: number; points?: number; ratio?: number; turns?: number; x2?: number; y2?: number } = {}): PathNode {
    const I: Mat = [1, 0, 0, 1, 0, 0];
    switch (kind) {
      case 'rectangle': case 'rounded_rectangle': {
        const r = extra.radius ?? (kind === 'rounded_rectangle' ? Math.min(12, Math.min(Math.abs(w), Math.abs(h)) / 4) : this.options.cornerRadius);
        return this.makePath(rectPath(x, y, w, h, [r, r, r, r]), { live: { kind: 'rect', x, y, w, h, radii: [r, r, r, r], corner: 'round', xf: I } });
      }
      case 'ellipse': return this.makePath(ellipsePath(x, y, w, h), { live: { kind: 'ellipse', x, y, w, h, start: 0, end: 360, xf: I } });
      case 'polygon': { const sides = extra.sides ?? this.options.polygonSides, r = Math.min(w, h) / 2; return this.makePath(polygonPath(x + w / 2, y + h / 2, r, sides), { live: { kind: 'polygon', cx: x + w / 2, cy: y + h / 2, r, sides, radius: 0, xf: I } }); }
      case 'star': { const pts = extra.points ?? this.options.starPoints, r1 = Math.min(w, h) / 2, r2 = r1 * (extra.ratio ?? this.options.starRatio); return this.makePath(starPath(x + w / 2, y + h / 2, r1, r2, pts), { live: { kind: 'star', cx: x + w / 2, cy: y + h / 2, r1, r2, points: pts, xf: I } }); }
      case 'line': { const x2 = extra.x2 ?? x + w, y2 = extra.y2 ?? y + h; return { ...this.makePath(linePath(x, y, x2, y2), { live: { kind: 'line', x1: x, y1: y, x2, y2 } }), ap: { items: [stroke(this.strokePaint.type === 'none' ? solid(BLACK) : this.strokePaint, this.strokeWidth)], effects: [] } }; }
      case 'arc': { const x2 = extra.x2 ?? x + w, y2 = extra.y2 ?? y + h; return { ...this.makePath(arcPath(x, y, x2, y2, 0.5, this.options.arcConvex)), ap: { items: [fill(NONE), stroke(this.strokePaint.type === 'none' ? solid(BLACK) : this.strokePaint, this.strokeWidth)], effects: [] } }; }
      case 'spiral': { const segs = Math.round((extra.turns ?? this.options.spiralSegments / 4) * 4); return { ...this.makePath(spiralPath(x + w / 2, y + h / 2, Math.min(w, h) / 2, this.options.spiralDecay, Math.max(2, segs), true)), ap: { items: [fill(NONE), stroke(this.strokePaint.type === 'none' ? solid(BLACK) : this.strokePaint, this.strokeWidth)], effects: [] } }; }
      case 'flare': return { ...this.makePath(flarePath(x + w / 2, y + h / 2, Math.min(w, h) / 2, extra.points ?? this.options.flareRays)), ap: { items: [fill(NONE), stroke(this.strokePaint.type === 'none' ? solid(BLACK) : this.strokePaint, Math.max(0.5, this.strokeWidth))], effects: [] } };
      default: return this.makePath(rectPath(x, y, w, h));
    }
  }
  gridGroup(kind: 'rectangular' | 'polar', x: number, y: number, w: number, h: number, rows: number, cols: number): VNode {
    const st = { items: [fill(NONE), stroke(this.strokePaint.type === 'none' ? solid(BLACK) : this.strokePaint, this.strokeWidth)], effects: [] };
    const kids: VNode[] = [];
    const mk = (d: PathData): VNode => ({ id: newId('p'), kind: 'path', d, rule: 'nonzero', opacity: 1, blend: 'normal', ap: st });
    if (kind === 'rectangular') {
      kids.push(mk(rectPath(x, y, w, h)));
      for (let i = 1; i < cols; i++) kids.push(mk(linePath(x + (w * i) / cols, y, x + (w * i) / cols, y + h)));
      for (let j = 1; j < rows; j++) kids.push(mk(linePath(x, y + (h * j) / rows, x + w, y + (h * j) / rows)));
    } else {
      const cx = x + w / 2, cy = y + h / 2;
      for (let i = 1; i <= Math.max(1, rows); i++) { const k = i / Math.max(1, rows); kids.push(mk(ellipsePath(cx - (w / 2) * k, cy - (h / 2) * k, w * k, h * k))); }
      for (let j = 0; j < cols; j++) { const a = (j * 2 * Math.PI) / Math.max(1, cols); kids.push(mk(linePath(cx, cy, cx + Math.cos(a) * (w / 2), cy + Math.sin(a) * (h / 2)))); }
    }
    return { id: newId('g'), kind: 'group', clip: false, children: kids, opacity: 1, blend: 'normal', ap: emptyAppearance() };
  }
  pathFromPoints(points: Pt[], smooth: boolean, closed: boolean, fidelity = 2): PathData {
    if (!smooth) return [{ closed, pts: points.map((p) => ({ x: p.x, y: p.y, ix: p.x, iy: p.y, ox: p.x, oy: p.y })) }];
    return [{ closed, pts: fitCurve(closed ? [...points, points[0]] : points, fidelity).slice(0, closed ? -1 : undefined) }];
  }
  pathFromSvg(d: string): PathData { return parseSvgD(d); }

  applyToSelection(name: string, fn: (n: VNode) => VNode, ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const sp = ids ? null : this.activeSymbolPart();
    if (sp) return this.edit(name, (d) => updateNodes(d, [sp.instance], (n) => (n.kind === 'symbol' ? withPartEdit(d, n, sp.part, fn) : n)));
    const targets = this.targetIds(ids);
    if (!targets.length) return false;
    return this.edit(name, (d) => updateNodes(d, targets, fn));
  }
  private paintDeep(n: VNode, kinds: ReadonlyArray<'fill' | 'stroke'>, fn: (ap: Appearance, n: VNode) => Appearance): VNode {
    if (kinds.some((k) => hasOwn(n, k))) return { ...n, ap: fn(n.ap, n) };
    if (n.kind === 'group' || n.kind === 'blend' || n.kind === 'repeat' || n.kind === 'envelope') return { ...n, children: n.children.map((c) => this.paintDeep(c, kinds, fn)) } as VNode;
    if (n.kind === 'text') {
      const ap0 = fn({ items: [fill(n.spans[0]?.style.fill ?? NONE), stroke(n.spans[0]?.style.stroke ?? NONE, n.spans[0]?.style.strokeWidth ?? 1)], effects: [] }, n);
      const f = firstFill(ap0), s = firstStroke(ap0);
      return { ...n, spans: n.spans.map((sp) => ({ ...sp, style: { ...sp.style, fill: f ? f.paint : sp.style.fill, stroke: s ? s.paint : sp.style.stroke, strokeWidth: s ? s.width : sp.style.strokeWidth } })) };
    }
    return { ...n, ap: fn(n.ap, n) };
  }
  typeFill(): Paint {
    const f = this.fillPaint, c = f.type === 'color' ? toRgb(f.color) : null;
    return f.type === 'none' || (!this.fillPicked && c && c.r > 245 && c.g > 245 && c.b > 245) ? solid(BLACK) : f;
  }
  setFill(paint: Paint, ids?: string[]): void {
    this.fillPicked = true;
    this.fillPaint = paint;
    this.emit('colors', null);
    const lps = ids ? null : this.livePaintSelected();
    if (lps) { if (lps.faces.length) this.livePaintFill(lps.group, lps.faces, paint); return; }
    const sf = ids ? null : this.shaperFaceSelected();
    if (sf) { this.shaperFill(sf.group, sf.at, paint); return; }
    // a line picked with the fill inside it keeps its own color
    const lines = new Set(ids ? [] : this.pickedShapes().map((x) => x.line));
    if (!this.applyToSelection('Fill', (n) => (lines.has(n.id) ? n : n.kind === 'group' && n.livePaint ? { ...n, livePaint: { ...n.livePaint, fills: liveFaces(n).map((f) => ({ at: interiorOf(f), paint })) } } : this.paintDeep(n, ['fill'], (ap) => withFirstFill(ap, paint))), ids ?? this.ownLayer('fill'))) this.emit('options', null);
    else if (!ids) this.rec({ op: 'fill', paint });
  }
  editLiveShape(patch: LivePatch, ids?: string[], name = 'Shape'): boolean {
    return this.applyToSelection(name, (n) => (n.kind === 'path' && n.live ? editLive(n, patch) : n), ids);
  }
  convertLiveShape(kind: ConvertKind, ids?: string[]): boolean {
    const p = this.current;
    if (!p || !this.targetIds(ids).some((id) => { const n = findNode(p.doc, id); return n?.kind === 'path' && !!n.live && convertLive(n, kind) !== n; })) return false;
    return this.applyToSelection('Convert to Shape', (n) => (n.kind === 'path' && n.live ? convertLive(n, kind) : n), ids);
  }
  setFreeform(mode: 'points' | 'lines' = 'points', ids?: string[], colors?: Color[]): boolean {
    const p = this.current; if (!p) return false;
    const fp = this.fillPaint, base = colors ?? (fp.type === 'gradient' ? (fp.gradient.points?.length ? fp.gradient.points.map((x) => x.color) : fp.gradient.stops.map((s) => s.color)) : fp.type === 'color' && !isNeutral(fp.color) ? ((h) => [h[2], h[3], h[1], h[4]])(harmonyColors(fp.color, 'analogous')) : []);
    let first: Paint | null = null;
    const ok = this.applyToSelection('Freeform Gradient', (n) => {
      if (n.kind === 'text' || n.kind === 'layer') return n;
      const g = freeformGradient(geomBounds(p.doc, n), base, mode), paint: Paint = { type: 'gradient', gradient: g };
      first ??= paint;
      return { ...n, ap: withFirstFill(n.ap, paint) };
    }, ids);
    if (first) { this.fillPaint = first; this.emit('colors', null); }
    return ok;
  }
  setStroke(patch: Partial<StrokeItem>, ids?: string[]): void {
    if (patch.paint) this.strokePaint = patch.paint;
    if (patch.width !== undefined) this.strokeWidth = patch.width;
    this.emit('colors', null);
    const lps = ids ? null : this.livePaintSelected();
    if (lps) { if (lps.edges.length) this.livePaintEdges(lps, patch); return; }
    const shapes = ids ? [] : this.pickedShapes(), fills = new Set(shapes.map((x) => x.fill)), lines = new Set(shapes.map((x) => x.line));
    // of a line picked with its fill the line alone changes; a brush stroke's color is its fill
    const one = (n: VNode): VNode => (fills.has(n.id) ? n : lines.has(n.id) && n.kind === 'stroke' ? { ...n, ...(patch.width !== undefined ? { size: Math.max(0.2, patch.width) } : {}), ap: patch.paint ? withFirstFill(n.ap, patch.paint) : n.ap } : this.paintDeep(n, ['stroke'], (ap) => withFirstStroke(ap, patch)));
    if (!this.applyToSelection('Stroke', one, ids ?? this.ownLayer('stroke'))) this.emit('options', null);
    else if (!ids) this.rec({ op: 'stroke', patch });
  }
  /** The targeted layer, as the ids of an edit, when it has a fill or stroke of its own. */
  private ownLayer(kind: 'fill' | 'stroke'): string[] | undefined { const n = this.appearanceTarget(); return n?.kind === 'layer' && hasOwn(n, kind) ? [n.id] : undefined; }
  swapFillStroke(): void {
    const f = this.fillPaint, s = this.strokePaint;
    this.fillPaint = s; this.strokePaint = f;
    this.emit('colors', null);
    this.applyToSelection('Swap Fill and Stroke', (n) => this.paintDeep(n, ['fill', 'stroke'], (ap) => { const a = firstFill(ap), b = firstStroke(ap); return withFirstStroke(withFirstFill(ap, b ? b.paint : NONE), { paint: a ? a.paint : NONE }); }));
  }
  defaultFillStroke(): void { this.fillPicked = false; this.fillPaint = solid(WHITE); this.strokePaint = solid(BLACK); this.strokeWidth = 1; this.emit('colors', null); this.applyToSelection('Default Fill and Stroke', (n) => this.paintDeep(n, ['fill', 'stroke'], () => basicAppearance(solid(WHITE), solid(BLACK), 1))); }
  setActiveSlot(s: 'fill' | 'stroke'): void { this.activeSlot = s; this.emit('colors', null); }
  setActivePaint(paint: Paint): void { if (this.activeSlot === 'fill') this.setFill(paint); else this.setStroke({ paint }); }
  /** The lines that are selected together with the fill inside them. */
  private pickedShapes(): Array<{ line: string; fill: string }> { const p = this.current; return p && p.selection.size > 1 ? shapePairs(p.doc, [...p.selection]) : []; }
  /** The colors and the line's width where the selection is one shape: a line and what fills it. */
  pickedShape(): { fill: Paint; stroke: Paint; width: number } | null {
    const all = this.pickedShapes(), doc = this.doc, area = doc && all.length ? findNode(doc, all[0].fill) : null, line = doc && all.length ? findNode(doc, all[0].line) : null;
    if (!area || !line || all.some((x) => x.line !== line.id) || all.length + 1 !== this.current?.selection.size) return null;
    const s = firstStroke(line.ap);
    return { fill: firstFill(area.ap)?.paint ?? NONE, stroke: (line.kind === 'stroke' ? firstFill(line.ap) : s)?.paint ?? NONE, width: line.kind === 'stroke' ? line.size : s?.width ?? 0 };
  }
  syncPaintFromSelection(): void {
    const n = this.appearanceTarget(), shape = this.pickedShape();
    if (!n || (n.kind === 'group' && (n.livePaint || n.trace))) return;
    if (shape) { this.fillPaint = shape.fill; this.strokePaint = shape.stroke; this.strokeWidth = shape.width; this.emit('colors', null); return; }
    const s = strokeOf(n);
    this.fillPaint = fillOf(n) ?? NONE; this.strokePaint = s ? s.paint : NONE; if (s) this.strokeWidth = s.width;
    this.emit('colors', null);
  }
  setAppearance(ap: Appearance, ids?: string[], name = 'Appearance'): void { this.applyToSelection(name, (n) => ({ ...n, ap }), ids); }
  editAppearance(name: string, fn: (ap: Appearance) => Appearance, ids?: string[]): void { this.applyToSelection(name, (n) => ({ ...n, ap: fn(n.ap) }), ids); }
  setObjectProps(patch: Partial<Pick<VNode, 'name' | 'hidden' | 'locked' | 'opacity' | 'blend' | 'isolate' | 'knockout' | 'knockoutShape' | 'note'>>, ids?: string[]): void {
    const p = this.current; if (!p) return;
    const t = ids && ids.length ? ids : this.targetIds();
    if (!t.length) return;
    if (patch.locked && ids?.length) {
      const keep = [...p.selection];
      this.edit('Object Options', (d) => {
        const out = setProps(d, t, patch), shut = new Set(t);
        return { doc: out, select: keep.filter((id) => !shut.has(id) && !ancestors(out, id).some((a) => shut.has(a.id))) };
      });
      return;
    }
    if (this.edit(patch.opacity !== undefined ? 'Opacity' : patch.blend ? 'Blending Mode' : patch.name !== undefined ? 'Rename' : patch.knockout !== undefined || patch.knockoutShape !== undefined ? 'Knockout' : 'Object Options', (d) => setProps(d, t, patch)) && !(ids && ids.length) && patch.name === undefined) this.rec({ op: 'props', patch });
  }

  setStrokeGradientMode(mode: 'within' | 'along' | 'across', ids?: string[]): boolean {
    const graded = (p: Paint | undefined): p is Extract<Paint, { type: 'gradient' }> => p?.type === 'gradient' && p.gradient.kind !== 'freeform';
    const has = (n: VNode): boolean => (n.kind === 'text' ? graded(n.spans[0]?.style.stroke) : graded(firstStroke(n.ap)?.paint)) || (childrenOf(n) ?? []).some(has);
    if (graded(this.strokePaint)) { this.strokePaint = { ...this.strokePaint, gradient: { ...this.strokePaint.gradient, strokeMode: mode } }; this.emit('colors', null); }
    if (!this.targetIds(ids).some((id) => { const n = this.nodeById(id); return !!n && has(n); })) return false;
    return this.applyToSelection('Gradient Stroke', (n) => this.paintDeep(n, ['stroke'], (ap) => { const s = firstStroke(ap); return s && graded(s.paint) ? withFirstStroke(ap, { paint: { ...s.paint, gradient: { ...s.paint.gradient, strokeMode: mode } } }) : ap; }), ids);
  }

  makeOpacityMask(ids?: string[]): boolean {
    const t = this.targetIds(ids);
    if (t.length < 2) { this.notice('Select the artwork and, on top of it, the object to use as its opacity mask.'); return false; }
    return this.edit('Make Opacity Mask', (d) => {
      const top = findNode(d, t[t.length - 1]) as VNode, rest = t.slice(0, -1);
      let out = removeNodes(d, [top.id]), target = rest[0];
      if (rest.length > 1) { const g = groupNodes(out, rest); out = g.doc; target = g.ids[0]; }
      out = updateNodes(out, [target], (n) => ({ ...n, mask: { art: top, clip: this.maskDefaults.clip, invert: this.maskDefaults.invert, disabled: false, linked: true } }));
      return { doc: out, select: [target] };
    });
  }
  releaseOpacityMask(ids?: string[]): boolean {
    const t = this.targetIds(ids).filter((id) => !!this.nodeById(id)?.mask);
    if (!t.length) return false;
    return this.edit('Release Opacity Mask', (d) => {
      let out = d;
      const sel: string[] = [];
      for (const id of t) { const n = findNode(out, id); if (!n?.mask) continue; const art = n.mask.art; out = updateNodes(out, [id], (x) => [{ ...x, mask: null }, art]); sel.push(id, art.id); }
      return { doc: out, select: sel };
    });
  }
  setOpacityMask(patch: Partial<{ clip: boolean; invert: boolean; disabled: boolean; linked: boolean }>, ids?: string[]): boolean {
    return this.applyToSelection('Opacity Mask Options', (n) => (n.mask ? { ...n, mask: { ...n.mask, ...patch } } : n), ids);
  }

  addEffect(id: string, params?: Record<string, number | string | boolean>, ids?: string[], item?: number): boolean {
    if (!EFFECT_IDS.has(id)) { this.notice(vf('There is no effect called {id}.', { id }), 'error'); return false; }
    if (id.startsWith('pathfinder.') && !this.targetIds(ids).every((t) => this.nodeById(t)?.kind === 'group')) { this.notice('Pathfinder effects apply to groups. Group the objects first.'); return false; }
    const prm = { ...effectDefaults(id), ...(params ?? {}) };
    this.lastEffect = { id, params: prm };
    if (item !== undefined) return this.applyToSelection('Effect', (n) => (n.ap.items[item] ? { ...n, ap: { ...n.ap, items: n.ap.items.map((it, i) => (i === item ? { ...it, effects: [...it.effects, effect(id, prm)] } : it)) } } : n), ids);
    return this.applyToSelection('Effect', (n) => ({ ...n, ap: { ...n.ap, effects: [...n.ap.effects, effect(id, prm)] } }), ids);
  }
  addEffects(list: Array<{ id: string; params: Record<string, number | string | boolean> }>, ids?: string[], item?: number): boolean {
    const fx = list.filter((e) => EFFECT_IDS.has(e.id)).map((e) => effect(e.id, { ...effectDefaults(e.id), ...e.params }));
    if (!fx.length) return false;
    const last = fx[fx.length - 1];
    this.lastEffect = { id: last.id, params: last.params };
    if (item !== undefined) return this.applyToSelection('Effect Gallery', (n) => (n.ap.items[item] ? { ...n, ap: { ...n.ap, items: n.ap.items.map((it, i) => (i === item ? { ...it, effects: [...it.effects, ...fx] } : it)) } } : n), ids);
    return this.applyToSelection('Effect Gallery', (n) => ({ ...n, ap: { ...n.ap, effects: [...n.ap.effects, ...fx] } }), ids);
  }
  applyLastEffect(): void { if (this.lastEffect) this.addEffect(this.lastEffect.id, this.lastEffect.params); }
  set3d(kind: string | null, patch: Record<string, number | string | boolean>, ids?: string[]): boolean {
    const is3d = (id: string): boolean => id.startsWith('3d.');
    if (kind && !EFFECT_IDS.has(kind)) return false;
    return this.applyToSelection('3D and Materials', (n) => {
      const at = n.ap.effects.findIndex((e) => is3d(e.id));
      if (!kind && !Object.keys(patch).length) return at < 0 ? n : { ...n, ap: { ...n.ap, effects: n.ap.effects.filter((e) => !is3d(e.id)) } };
      if (at < 0) return kind ? { ...n, ap: { ...n.ap, effects: [...n.ap.effects, effect(kind, { ...effectDefaults(kind), ...patch })] } } : n;
      const cur = n.ap.effects[at], id = kind ?? cur.id, defs = effectDefaults(id), spec = effectDef(id);
      const params = Object.fromEntries(Object.entries({ ...defs, ...cur.params, ...patch }).filter(([k]) => k in defs));
      for (const p of spec?.params ?? []) if (p.kind === 'select' && !(p.choices ?? []).includes(String(params[p.key]))) params[p.key] = p.def;
      return { ...n, ap: { ...n.ap, effects: n.ap.effects.map((e, i) => (i === at ? { ...e, id, params, visible: true } : e)) } };
    }, ids);
  }

  deleteSelection(ids?: string[]): void {
    const p = this.current; if (!p) return;
    if (!ids && p.anchors.size) { this.deleteAnchors(); return; }
    const lps = ids ? null : this.livePaintSelected();
    if (lps) { this.beginStep(); if (lps.faces.length) this.livePaintFill(lps.group, lps.faces, NONE); if (lps.edges.length) this.livePaintEdges(lps, { paint: NONE }); this.endStep(); return; }
    const t = this.targetIds(ids);
    if (!t.length) return;
    this.edit('Clear', (d) => ({ doc: removeNodes(detachFrames(d, new Set(t)), t), select: [] }));
  }
  deleteAnchors(): void {
    const p = this.current; if (!p) return;
    const map = new Map(p.anchors);
    this.edit('Delete Anchor Points', (d) => {
      const r = pathOperation(d, [...map.keys()], 'remove_anchors', { anchors: map });
      return { doc: r.doc, select: [...p.selection].filter((id) => findNode(r.doc, id)) };
    });
    p.anchors.clear();
  }
  cornerTargets(): CornerTargets {
    const p = this.current, m: CornerTargets = new Map();
    if (!p) return m;
    for (const [id, set] of p.anchors) if (!(set.size === 1 && set.has(-2))) m.set(id, set.has(-1) ? null : new Set(set));
    return m.size ? m : allTargets(p.doc, this.targetIds());
  }
  setCorners(patch: Partial<CornerSpec> | null, targets?: CornerTargets): boolean {
    return this.edit('Corners', (d) => setCornersOp(d, targets ?? this.cornerTargets(), patch));
  }
  /** The paths with picked points, and which (null: all of them). A stroke has no handles of its own, so it is left out. */
  private jointTargets(): CornerTargets {
    const p = this.current, m: CornerTargets = new Map();
    if (p) for (const [id, set] of p.anchors) {
      const n = findNode(p.doc, id);
      if (!(set.size === 1 && set.has(-2)) && (n?.kind === 'path' || (n?.kind === 'text' && editPath(n)))) m.set(id, set.has(-1) ? null : new Set(set));
    }
    return m;
  }
  /** How the handles of the picked points go together: the joint they share, '' where they differ, null with none picked. */
  pickedJoint(): Joint | '' | null {
    const doc = this.doc;
    let found: Joint | null = null;
    if (doc) for (const [id, which] of this.jointTargets()) {
      const n = findNode(doc, id), d = n ? editPath(n) : null, j = d ? sharedJoint(d, which) : undefined;
      if (j === undefined) continue;
      if (j === null || (found && found !== j)) return '';
      found = j;
    }
    return found;
  }
  setJoint(joint: Joint): boolean {
    const targets = this.jointTargets();
    if (!targets.size) return false;
    return this.edit('Convert Anchor Point', (doc) => updateNodes(doc, [...targets.keys()], (n) => {
      const d = editPath(n), out = d ? patchJoints(d, targets.get(n.id) ?? null, joint) : d;
      return out && out !== d ? withEditPath(n, out) : n;
    }));
  }
  expandCorners(): boolean {
    return this.edit('Expand Corners',(d) => expandCornersOp(d, this.targetIds()));
  }
  run(name: string, op:(doc: Doc, ids: string[]) => OpResult, ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const t = this.targetIds(ids);
    return this.edit(name, (d) => { const r = op(d, t); return { doc: r.doc, select: r.ids.length ? r.ids : undefined }; });
  }
  group(ids?: string[]): boolean { return this.run('Group', groupNodes, ids); }
  ungroup(ids?: string[]): boolean { return this.run('Ungroup', ungroupNodes, ids); }
  ungroupAll(ids?: string[]): boolean { return this.run('Ungroup All', ungroupAll, ids); }
  mixPathfinder(mode: 'hard' | 'soft', rate = 50, ids?: string[]): boolean { return this.run(mode === 'hard' ? 'Pathfinder Hard Mix' : 'Pathfinder Soft Mix', (d, t) => mixPathfinder(d, t, mode, rate), ids); }
  trap(args: TrapArgs, ids?: string[]): boolean { return this.run('Pathfinder Trap', (d, t) => trapShapes(d, t, args), ids); }
  objectOnPath(args: OnPathArgs, ids?: string[]): boolean { return this.run('Object on Path', (d, t) => objectOnPath(d, t, args), ids); }
  anchorCount(ids?: string[]): number { const p = this.current; return p ? anchorCount(p.doc, this.targetIds(ids)) : 0; }
  arrange(order: ArrangeOrder, ids?: string[]): boolean { const t = this.targetIds(ids); return this.edit({ bring_to_front: 'Bring to Front', bring_forward: 'Bring Forward', send_backward: 'Send Backward', send_to_back: 'Send to Back' }[order], (d) => arrange(d, t, order)); }
  duplicate(dx = 0, dy = 0, ids?: string[]): boolean { return this.run('Duplicate', (d, t) => duplicateNodes(d, t, dx, dy), ids); }
  makeCompound(ids?: string[], rule?: 'nonzero' | 'evenodd'): boolean { return this.run('Make Compound Path', (d, t) => makeCompound(d, t, rule), ids); }
  releaseCompound(ids?: string[]): boolean { return this.run('Release Compound Path', releaseCompound, ids); }
  fillRuleOf(ids?: string[]): FillRule | 'mixed' | null {
    const p = this.current; if (!p) return null;
    const rules = new Set(fillRuleTargets(p.doc, this.targetIds(ids)).map((id) => { const n = findNode(p.doc, id); return n && (n.kind === 'path' || n.kind === 'compound') ? n.rule : 'nonzero'; }));
    return rules.size > 1 ? 'mixed' : ([...rules][0] ?? null);
  }
  setFillRule(rule: FillRule, ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const t = fillRuleTargets(p.doc, this.targetIds(ids));
    if (!t.some((id) => { const n = findNode(p.doc, id); return !!n && (n.kind === 'path' || n.kind === 'compound') && n.rule !== rule; })) return false;
    return this.edit(rule === 'evenodd' ? 'Use Even-Odd Fill Rule' : 'Use Non-Zero Winding Fill Rule', (d) => setFillRule(d, t, rule).doc);
  }
  overprintOf(kind: 'fill' | 'stroke', ids?: string[]): boolean | 'mixed' | null {
    const p = this.current; if (!p) return null;
    const seen = new Set<boolean>();
    const walk = (n: VNode): void => {
      if (n.kind === 'group' || n.kind === 'blend' || n.kind === 'repeat' || n.kind === 'envelope') { n.children.forEach(walk); return; }
      if (n.kind === 'text') return;
      const it = kind === 'fill' ? firstFill(n.ap) : firstStroke(n.ap);
      if (it) seen.add(!!it.overprint);
    };
    for (const id of this.targetIds(ids)) { const n = findNode(p.doc, id); if (n) walk(n); }
    return seen.size > 1 ? 'mixed' : (seen.size ? [...seen][0] : null);
  }
  setOverprint(kind: 'fill' | 'stroke', on: boolean, ids?: string[]): boolean {
    if (this.overprintOf(kind, ids) === null) return false;
    const label = kind === 'fill' ? 'Overprint Fill' : 'Overprint Stroke';
    return this.applyToSelection(label, (n) => this.paintDeep(n, [], (ap) => {
      const i = ap.items.findIndex((x) => x.kind === kind);
      if (i < 0) return ap;
      const items = ap.items.slice();
      items[i] = { ...items[i], overprint: on } as typeof items[number];
      return { ...ap, items };
    }), ids);
  }
  makeClip(ids?: string[]): boolean { return this.run('Make Clipping Mask', (d, i) => makeClip(d, i, this.clipStyle === 'under'), ids); }
  releaseClip(ids?: string[]): boolean { return this.run('Release Clipping Mask', releaseClip, ids); }
  pathfinder(op: PathfinderOp, ids?: string[], live = false): boolean { return this.run(live ? 'Make Compound Shape' : `Pathfinder ${op.replace(/_/g, ' ')}`, (d, t) => pathfinder(d, t, op, live), ids); }
  makeCompoundShape(ids?: string[]): boolean { return this.run('Make Compound Shape', (d, t) => pathfinder(d, t, 'unite', true), ids); }
  shapeMode(mode: ShapeMode, ids?: string[]): boolean {
    const p = this.current, t = this.targetIds(ids);
    if (!p || !setShapeMode(p.doc, t, mode)) return false;
    return this.edit('Shape Mode', (d) => setShapeMode(d, t, mode)?.doc ?? d);
  }
  canShapeMode(ids?: string[]): boolean { const p = this.current; return !!p && setShapeMode(p.doc, this.targetIds(ids), 'add') !== null; }
  compoundShapeTargets(ids?: string[]): string[] { const d = this.doc; return d ? this.targetIds(ids).filter((id) => { const n = findNode(d, id); return n?.kind === 'group' && isLive(n); }) : []; }
  expandCompoundShape(ids?: string[]): boolean { return this.compoundShapeTargets(ids).length > 0 && this.run('Expand Compound Shape', expandCompoundShape, this.compoundShapeTargets(ids)); }
  releaseCompoundShape(ids?: string[]): boolean { return this.compoundShapeTargets(ids).length > 0 && this.run('Release Compound Shape', releaseCompoundShape, this.compoundShapeTargets(ids)); }
  pathfinderOptions(): PathfinderOptions { return { ...pathfinderOptions() }; }
  setPathfinderOptions(patch: Partial<PathfinderOptions>): boolean {
    if (!setPathfinderOptions(patch)) return false;
    invalidateBounds();
    this.emit('render', null);
    return true;
  }
  pathOp(op: PathOp, args: PathOpArgs = {}, ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const label: Record<PathOp, string> = { offset: 'Offset Path', outline_stroke: 'Outline Stroke', simplify: 'Simplify', smooth: 'Smooth', join: 'Join', average: 'Average', reverse: 'Reverse Path Direction', add_anchors: 'Add Anchor Points', remove_anchors: 'Remove Anchor Points', divide_objects_below: 'Divide Objects Below', split_into_grid: 'Split Into Grid', clean_up: 'Clean Up', close: 'Close Path', open: 'Open Path' };
    return this.run(label[op], (d, t) => pathOperation(d, t, op, { anchors: p.anchors, ...args }), ids);
  }
  crafterOpts(): CrafterOpts {
    const o = this.options, sizes: Record<string, number> = { small: 3, medium: 6, large: 12 };
    return { gap: o.crafterGap ? (sizes[o.crafterGapSize] ?? Math.max(0, o.crafterGapCustom)) : 0, openClosed: o.crafterOpenClosed, artwork: o.crafterColor === 'artwork' };
  }
  shapeBuild(points: Pt[], erase: boolean, ids?: string[]): boolean {
    const before = this.current?.doc, o = this.crafterOpts();
    const ok = this.run(erase ? 'Shape Crafter Delete' : 'Shape Crafter', (d, t) => shapeBuild(d, t, points, erase, undefined, this.fillPaint, o), ids);
    if (before && this.current?.doc === before) { this.notice(erase ? 'Nothing erased: an edge goes only when every region beside it is erased.' : 'Nothing merged: drag across the regions to merge.'); return false; }
    return ok;
  }
  shapeCrafterEdge(at: Pt, tol: number, erase: boolean, ids?: string[]): boolean {
    const before = this.current?.doc, o = this.crafterOpts();
    this.run(erase ? 'Shape Crafter Delete' : 'Shape Crafter', (d, t) => shapeCrafterEdge(d, t, at, tol, erase, o), ids);
    return !!before && this.current?.doc !== before;
  }
  shapeCrafterCut(points: Pt[], erase: boolean, ids?: string[]): { faces: PathData[]; removed: SubPath[] } {
    const p = this.current;
    return p ? shapeCrafterCut(p.doc, this.targetIds(ids), points, erase, this.crafterOpts()) : { faces: [], removed: [] };
  }
  shapeCrafterLineFaces(ids?: string[]): LiveFace[] | null {
    const p = this.current;
    return p ? shapeCrafterLineFaces(p.doc, this.targetIds(ids), this.crafterOpts()) : null;
  }
  shapeCrafterMerged(ids?: string[]): PathData[] {
    const p = this.current;
    return p ? shapeCrafterMerged(p.doc, this.targetIds(ids), this.crafterOpts()) : [];
  }
  shapeCrafterPieces(ids?: string[]): SubPath[] {
    const p = this.current;
    return p ? shapeCrafterPieces(p.doc, this.targetIds(ids), this.crafterOpts()) : [];
  }
  align(action: AlignAction, to: 'selection' | 'artboard' | 'key' = 'selection', key: string | null = null, spacing: number | null = null, ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const t = this.targetIds(ids);
    const ab = p.doc.artboards[p.activeArtboard];
    const target = to === 'artboard' && ab ? { x: ab.x, y: ab.y, w: ab.w, h: ab.h } : t.length === 1 && to === 'selection' && ab ? { x: ab.x, y: ab.y, w: ab.w, h: ab.h } : null;
    return this.edit(action.startsWith('distribute') ? 'Distribute' : 'Align', (d) => align(d, t, action, target, to === 'key' ? key : null, spacing, this.view.previewBounds));
  }
  transform(m: Mat, opts: { copy?: boolean; ids?: string[]; name?: string; each?: boolean } = {}): boolean {
    const p = this.current; if (!p) return false;
    const t = this.targetIds(opts.ids);
    if (!t.length) return false;
    this.lastTransform = { m, copy: !!opts.copy };
    const o = this.xfOpts;
    const b = selectionBounds(p.doc, t.map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n), false);
    const ok = this.edit(opts.name ?? 'Transform', (d) => { const r = transformNodes(d, t, m, opts.copy, o); return { doc: r.doc, select: r.ids }; });
    if (ok && !opts.ids) this.rec({ op: 'transform', m, c: { x: b.x + b.w / 2, y: b.y + b.h / 2 }, copy: !!opts.copy, name: opts.name ?? 'Transform' });
    return ok;
  }
  transformEach(make: (b: Rect) => Mat, opts: { copy?: boolean; ids?: string[] } = {}): boolean {
    const p = this.current; if (!p) return false;
    const t = this.targetIds(opts.ids);
    const o = this.xfOpts;
    return this.edit('Transform Each', (d) => {
      let out = d;
      const sel: string[] = [];
      for (const id of t) { const n = findNode(out, id); if (!n) continue; const r = transformNodes(out, [id], make(geomBounds(out, n)), opts.copy, o); out = r.doc; sel.push(...r.ids); }
      return { doc: out, select: sel };
    });
  }
  transformAgain(): boolean { return this.lastTransform ? this.transform(this.lastTransform.m, { copy: this.lastTransform.copy, name: 'Transform Again' }) : false; }
  moveBy(dx: number, dy: number, copy = false): boolean { return this.transform(translate(dx, dy), { copy, name: copy ? 'Copy' : 'Move' }); }
  rotateBy(deg: number, origin?: Pt, copy = false): boolean { const b = this.selectionBounds(false); if (!b) return false; const o = origin ?? { x: b.x + b.w / 2, y: b.y + b.h / 2 }; return this.transform(this.turned(rotateAbout(-deg, 0, 0), o), { copy, name: 'Rotate' }); }
  scaleBy(sx: number, sy: number, origin?: Pt, copy = false): boolean { const b = this.selectionBounds(false); if (!b) return false; const o = origin ?? { x: b.x + b.w / 2, y: b.y + b.h / 2 }; return this.transform(scaleAbout(sx, sy, o.x, o.y), { copy, name: 'Scale' }); }
  reflect(axis: 'horizontal' | 'vertical', origin?: Pt, copy = false): boolean { const b = this.selectionBounds(false); if (!b) return false; const o = origin ?? { x: b.x + b.w / 2, y: b.y + b.h / 2 }; return this.transform(reflectAbout(axis, o.x, o.y), { copy, name: 'Reflect' }); }
  shear(deg: number, axis: 'horizontal' | 'vertical', origin?: Pt, copy = false): boolean { const b = this.selectionBounds(false); if (!b) return false; const o = origin ?? { x: b.x + b.w / 2, y: b.y + b.h / 2 }; return this.transform(shearAbout(deg, axis, o.x, o.y), { copy, name: 'Shear' }); }
  setBounds(r: Partial<Rect>, ids?: string[]): boolean {
    const t = this.targetIds(ids), p = this.current;
    if (!p || !t.length) return false;
    const b = selectionBounds(p.doc, t.map((id) => findNode(p.doc, id) as VNode), this.view.previewBounds);
    if (isEmptyRect(b)) return false;
    const sx = r.w !== undefined && b.w > 1e-9 ? r.w / b.w : 1, sy = r.h !== undefined && b.h > 1e-9 ? r.h / b.h : 1;
    let m = scaleAbout(sx, sy, b.x, b.y);
    m = mul(translate((r.x ?? b.x) - b.x, (r.y ?? b.y) - b.y), m);
    return this.transform(m, { ids: t, name: 'Transform' });
  }

  lockSelection(): void { const t = this.targetIds(); if (t.length) this.edit('Lock', (d) => ({ doc: setProps(d, t, { locked: true }), select: [] })); }
  unlockAll(): void { const p = this.current; if (!p) return; const ids = allNodes(p.doc).filter((n) => n.locked && n.kind !== 'layer').map((n) => n.id); if (ids.length) this.edit('Unlock All', (d) => ({ doc: setProps(d, ids, { locked: false }), select: ids })); }
  hideSelection(): void { const t = this.targetIds(); if (t.length) this.edit('Hide', (d) => ({ doc: setProps(d, t, { hidden: true }), select: [] })); }
  showAll(): void { const p = this.current; if (!p) return; const ids = allNodes(p.doc).filter((n) => n.hidden && n.kind !== 'layer').map((n) => n.id); if (ids.length) this.edit('Show All', (d) => ({ doc: setProps(d, ids, { hidden: false }), select: ids })); }

  private layerName(doc: Doc): string { const all = allNodes(doc).filter((n) => n.kind === 'layer'); return freeName((n) => vf('Layer {n}', { n }), all.length + 1, all.map((l) => l.name)); }
  addLayer(name?: string, opts: { above?: string; sublayerOf?: string } = {}): string {
    const p = this.current; if (!p) return '';
    const l = makeLayer(name ?? this.layerName(p.doc), p.doc.layers.length);
    this.edit('New Layer', (d) => {
      if (opts.sublayerOf) { const lp = pathOf(d, opts.sublayerOf); if (lp) { const parent = nodeAt(d, lp) as VNode; return insertInto(d, lp, (childrenOf(parent) ?? []).length, [l]); } }
      if (opts.above) { const ap = pathOf(d, opts.above); if (ap) return insertInto(d, ap.slice(0, -1), ap[ap.length - 1] + 1, [l]); }
      return { ...d, layers: [...d.layers, l] };
    });
    p.activeLayer = l.id;
    this.emit('selection', null);
    return l.id;
  }
  setLayer(id: string, patch: Partial<{ name: string; hidden: boolean; locked: boolean; printable: boolean; template: boolean; color: string; opacity: number }>): void {
    const keep = this.current ? [...this.current.selection] : [];
    this.edit('Layer Options', (d) => {
      const out = updateNodes(d, [id], (n) => (n.kind === 'layer' ? { ...n, ...patch } : { ...n, ...patch }) as VNode);
      const at = patch.locked ? findNode(out, id) : null;
      if (!at) return out;
      const inside = new Set<string>();
      const gather = (n: VNode): void => { for (const c of childrenOf(n) ?? []) { inside.add(c.id); gather(c); } };
      gather(at);
      return { doc: out, select: keep.filter((s) => !inside.has(s)) };
    });
  }
  deleteLayer(id: string): void {
    const p = this.current; if (!p) return;
    if (p.doc.layers.length <= 1 && p.doc.layers[0]?.id === id) { this.edit('Delete Layer', (d) => ({ doc: { ...d, layers: [{ ...d.layers[0], children: [] }] }, select: [] })); return; }
    this.edit('Delete Layer', (d) => ({ doc: removeNodes(d, [id]), select: [] }));
  }
  moveToLayer(layerId: string, ids?: string[]): boolean { return this.run('Send to Layer', (d, t) => moveToParent(d, t, layerId), ids); }
  moveRelative(ids: string[], targetId: string, where: 'above' | 'below' | 'inside'): boolean { return this.edit('Move', (d) => { const r = moveRelative(d, ids, targetId, where); return { doc: r.doc, select: r.ids.filter((id) => findNode(r.doc, id)?.kind !== 'layer') }; }); }
  collectInNewLayer(ids?: string[]): void {
    const p = this.current; if (!p) return;
    const t = this.targetIds(ids);
    if (!t.length) return;
    const l = makeLayer(this.layerName(p.doc), p.doc.layers.length);
    this.edit('Collect in New Layer', (d) => { const withL = { ...d, layers: [...d.layers, l] }; const r = moveToParent(withL, t, l.id); return { doc: r.doc, select: r.ids }; });
  }
  get layerSelection(): string[] { const p = this.current; return p ? [...p.layerSel].filter((id) => findNode(p.doc, id)?.kind === 'layer') : []; }
  selectLayers(ids: string[], mode: SelectMode = 'replace'): void {
    const p = this.current; if (!p) return;
    const valid = ids.filter((id) => findNode(p.doc, id)?.kind === 'layer'), s = mode === 'replace' ? new Set<string>() : new Set(p.layerSel);
    for (const id of valid) { if (mode === 'subtract') s.delete(id); else if (mode === 'toggle' && s.has(id)) s.delete(id); else s.add(id); }
    p.layerSel = s;
    this.landOnLayer(p, valid[valid.length - 1]);
    this.emit('selection', null);
  }
  private landOnLayer(p: Project, id?: string): void { if (id && layerOf(p.doc, id)?.id === id) p.activeLayer = id; }
  private layerPick(ids?: string[]): string[] { const p = this.current; if (!p) return []; const g = ids && ids.length ? ids : this.layerSelection; return (g.length ? g : [p.activeLayer]).filter((id) => findNode(p.doc, id)?.kind === 'layer'); }
  duplicateLayers(ids?: string[]): string[] {
    const p = this.current; if (!p) return [];
    const pick = this.layerPick(ids);
    let made: string[] = [];
    this.edit('Duplicate Layer', (d) => { const r = duplicateLayers(d, pick); made = r.ids; return r.doc; });
    if (made.length) { p.layerSel = new Set(made); this.landOnLayer(p, made[0]); this.emit('selection', null); }
    return made;
  }
  mergeLayers(ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const pick = ids && ids.length ? ids : this.layerSelection;
    let made: string[] = [];
    const ok = this.edit('Merge Selected', (d) => { const r = mergeLayers(d, pick); made = r.ids; return r.doc; });
    if (ok && made.length) { p.layerSel = new Set(made); this.landOnLayer(p, made[0]); this.emit('selection', null); }
    return ok;
  }
  get hiddenArtCount(): number { const p = this.current; return p ? hiddenArt(p.doc) : 0; }
  flattenArtwork(discardHidden = false, target?: string): boolean {
    const p = this.current; if (!p) return false;
    let made: string[] = [];
    const ok = this.edit('Flatten Artwork', (d) => { const r = flattenArtwork(d, target ?? p.activeLayer ?? null, discardHidden); made = r.ids; return r.doc; });
    if (ok && made.length) { p.layerSel = new Set(made); this.landOnLayer(p, made[0]); this.emit('selection', null); }
    return ok;
  }
  releaseToLayers(mode: 'sequence' | 'build', id?: string): string[] {
    const p = this.current; if (!p) return [];
    const host = id ?? this.layerSelection[0] ?? this.targetIds().find((t) => findNode(p.doc, t)?.kind === 'group') ?? p.activeLayer;
    let made: string[] = [];
    this.edit(mode === 'build' ? 'Release to Layers (Build)' : 'Release to Layers (Sequence)', (d) => { const r = releaseToLayers(d, host, mode); made = r.ids; return r.doc; });
    if (made.length) { p.layerSel = new Set(made); this.emit('selection', null); }
    return made;
  }
  reverseOrder(ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const ls = this.layerSelection, pick = ids && ids.length ? ids : ls.length > 1 ? ls : this.targetIds();
    return this.edit('Reverse Order', (d) => reverseOrder(d, pick).doc);
  }
  isolate(id: string | null): void {
    const p = this.current; if (!p) return;
    if (p.patternEdit) { if (id === null) this.exitPatternEdit(true); return; }
    if (p.symbolEdit) { if (id === null) this.exitSymbolEdit(true); return; }
    const n = id ? findNode(p.doc, id) : null;
    p.isolation = n && (isContainer(n) && n.kind !== 'layer' && n.kind !== 'compound') ? id : null;
    p.selection.clear();
    this.emit('selection', null); this.emit('render', null); this.emit('overlay', null); this.emit('options', null);
  }

  addArtboard(r: Rect, name?: string): void {
    const p = this.current; if (!p) return;
    const a: Artboard = { id: newId('a'), name: name ?? freeName((n) => vf('Artboard {n}', { n }), p.doc.artboards.length + 1, p.doc.artboards.map((b) => b.name)), x: r.x, y: r.y, w: clampArtboardSide(r.w), h: clampArtboardSide(r.h), bg: null };
    this.edit('New Artboard', (d) => ({ ...d, artboards: [...d.artboards, a] }));
    p.activeArtboard = p.doc.artboards.length - 1;
  }
  setArtboard(i: number, patch: Partial<Artboard>): void { this.edit('Artboard Options', (d) => ({ ...d, artboards: d.artboards.map((a, k) => (k === i ? { ...a, ...patch, w: clampArtboardSide(patch.w ?? a.w), h: clampArtboardSide(patch.h ?? a.h) } : a)) })); }
  deleteArtboard(i: number): void { const p = this.current; if (!p || p.doc.artboards.length < 2) return; this.edit('Delete Artboard', (d) => ({ ...d, artboards: d.artboards.filter((_, k) => k !== i) })); p.activeArtboard = i < p.activeArtboard ? p.activeArtboard - 1 : Math.min(p.activeArtboard, p.doc.artboards.length - 1); }
  setActiveArtboard(i: number): void { const p = this.current; if (!p || i < 0 || i >= p.doc.artboards.length) return; p.activeArtboard = i; this.emit('options', null); this.emit('render', null); }
  fitArtboard(i: number, to: 'art' | 'selection'): void {
    const p = this.current; if (!p) return;
    let b: Rect | null = null;
    if (to === 'selection') b = this.selectionBounds(true);
    else { const all = p.doc.layers.reduce((r, l) => unionRect(r, visualBounds(p.doc, l)), emptyRect()); b = isEmptyRect(all) ? null : all; }
    if (b) this.setArtboard(i, { x: b.x, y: b.y, w: b.w, h: b.h });
  }
  rearrangeArtboards(columns: number, spacing: number): void {
    this.edit('Rearrange Artboards', (d) => {
      let x = 0, y = 0, rowH = 0;
      const moves: Array<{ dx: number; dy: number; a: Artboard }> = [];
      const boards = d.artboards.map((a, i) => { if (i % columns === 0 && i) { x = 0; y += rowH + spacing; rowH = 0; } const nb = { ...a, x, y }; moves.push({ dx: x - a.x, dy: y - a.y, a }); x += a.w + spacing; rowH = Math.max(rowH, a.h); return nb; });
      let out: Doc = { ...d, artboards: boards };
      for (const m of moves) {
        if (!m.dx && !m.dy) continue;
        const inside = allNodes(d).filter((n) => n.kind !== 'layer' && ancestors(d, n.id).every((a) => a.kind === 'layer')).filter((n) => { const b = geomBounds(d, n); const c = { x: b.x + b.w / 2, y: b.y + b.h / 2 }; return c.x >= m.a.x && c.x <= m.a.x + m.a.w && c.y >= m.a.y && c.y <= m.a.y + m.a.h; });
        out = updateNodes(out, inside.map((n) => n.id), (n) => transformNode(n, translate(m.dx, m.dy)));
      }
      return out;
    });
  }

  addGuide(vertical: boolean, pos: number): void { this.edit('Add Guide', (d) => ({ ...d, guides: [...d.guides, { id: newId('u'), vertical, pos }] })); }
  moveGuide(id: string, pos: number): void { this.edit('Move Guide', (d) => ({ ...d, guides: d.guides.map((g) => (g.id === id ? { ...g, pos } : g)) })); }
  removeGuide(id: string): void { this.edit('Delete Guide', (d) => ({ ...d, guides: d.guides.filter((g) => g.id !== id) })); }
  clearGuides(): void { this.edit('Clear Guides', (d) => ({ ...d, guides: [] })); }
  makeGuides(ids?: string[]): void { const t = this.targetIds(ids); this.edit('Make Guides', (d) => updateNodes(d, t, (n) => (n.kind === 'path' ? { ...n, guide: true } : n))); }
  releaseGuides(): void { const p = this.current; if (!p) return; const ids = allNodes(p.doc).filter((n) => n.kind === 'path' && n.guide).map((n) => n.id); this.edit('Release Guides', (d) => ({ doc: updateNodes(d, ids, (n) => (n.kind === 'path' ? { ...n, guide: false } : n)), select: ids })); }

  addText(text: string, x: number, y: number, opts: { mode?: 'point' | 'area' | 'path'; width?: number; height?: number; path?: PathData; framePath?: PathData; style?: Partial<CharStyle>; para?: Partial<ParaStyle>; name?: string; layer?: string; vertical?: boolean } = {}): string {
    const fillPaint = this.typeFill();
    const style: CharStyle = { ...DEFAULT_CHAR, fill: fillPaint, stroke: NONE, ...(opts.style ?? {}) };
    const mode = opts.mode ?? 'point';
    const node: TextNode = { id: newId('t'), kind: 'text', mode, spans: [{ text, style }], para: { ...DEFAULT_PARA, ...(opts.para ?? {}) }, xf: [1, 0, 0, 1, mode === 'area' ? 0 : x, mode === 'area' ? 0 : y], opacity: 1, blend: 'normal', ap: emptyAppearance(), ...(opts.name ? { name: opts.name } : {}), ...(opts.vertical ? { vertical: true } : {}) };
    if (mode === 'area') { node.frame = { x, y, w: opts.width ?? 200, h: opts.height ?? 100 }; node.area = { columns: 1, rows: 1, gutter: 12, inset: 0, firstBaseline: 'ascent' }; if (opts.framePath?.some((sp) => sp.closed)) node.framePath = opts.framePath; }
    if (mode === 'path') { node.path = opts.path; node.pathStart = 0; node.xf = [1, 0, 0, 1, 0, 0]; }
    return this.addNodes('Type', [node], { layer: opts.layer })[0] ?? '';
  }
  setTextSpans(id: string, spans: TextNode['spans'], name = 'Typing', merge = false): boolean { return this.edit(name, (d) => updateNodes(d, [id], (n) => (n.kind === 'text' ? { ...n, spans } : n)), { keepAnchors: true, merge, mergeKey: id }); }
  setCharStyle(patch: Partial<CharStyle>, ids?: string[], range?: [number, number]): boolean {
    return this.applyToSelection('Character', (n) => (n.kind === 'text' ? { ...n, spans: range ? styleSpans(n.spans, range[0], range[1], patch) : n.spans.map((s) => ({ ...s, style: { ...s.style, ...patch } })) } : n), ids);
  }
  setParaStyle(patch: Partial<ParaStyle>, ids?: string[]): boolean { return this.applyToSelection('Paragraph', (n) => (n.kind === 'text' ? { ...n, para: { ...n.para, ...patch } } : n), ids); }
  setCharTouch(id: string, index: number, touch: CharTouch | null, name = 'Glyph Touch'): boolean { return this.edit(name, (d) => updateNodes(d, [id], (n) => (n.kind === 'text' ? { ...n, spans: touchSpans(n.spans, index, touch) } : n)), { keepAnchors: true }); }
  setTextNode(id: string, patch: Partial<TextNode>, name = 'Type Options'): boolean { return this.edit(name, (d) => updateNodes(d, [id], (n) => (n.kind === 'text' ? ({ ...n, ...patch } as TextNode) : n))); }
  setTextOrientation(vertical: boolean, ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const t = this.targetIds(ids).filter((id) => { const n = findNode(p.doc, id); return n?.kind === 'text' && !!n.vertical !== vertical; });
    if (!t.length) return false;
    return this.edit('Type Orientation', (d) => updateNodes(d, t, (n) => (n.kind === 'text' ? ({ ...n, vertical: vertical || undefined }) as TextNode : n)), { keepAnchors: true });
  }
  textOf(id: string): string { const n = this.doc ? findNode(this.doc, id) : null; return n?.kind === 'text' ? plainText(n) : ''; }
  threadText(ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const t = this.targetIds(ids).map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n);
    const ok = t.filter((n) => (n.kind === 'text' && n.mode === 'area') || ((n.kind === 'path' || n.kind === 'compound') && (nodePath(n) ?? []).some((sp) => sp.closed)));
    const head = ok.find((n): n is TextNode => n.kind === 'text');
    if (ok.length < 2 || !head) { this.notice('Select area type and at least one more area type object or closed path to thread into.'); return false; }
    return this.edit('Threaded Text', (d) => {
      const chains = threadChains(d), order: string[] = [];
      for (const n of ok) { if (order.includes(n.id)) continue; const c = chains.find((ch) => ch.some((x) => x.id === n.id)); if (c) order.push(...c.map((x) => x.id).filter((id) => !order.includes(id))); else order.push(n.id); }
      const st = head.spans[0]?.style ?? DEFAULT_CHAR;
      return updateNodes(d, order, (n) => {
        const next = order[order.indexOf(n.id) + 1];
        if (n.kind === 'text') return { ...n, next };
        const d0 = nodePath(n) ?? [], b = geomBounds(d, n);
        const frame: TextNode = { id: n.id, kind: 'text', mode: 'area', spans: [{ text: '', style: st }], para: head.para, xf: [1, 0, 0, 1, 0, 0], frame: b, framePath: d0, area: head.area ?? { columns: 1, rows: 1, gutter: 12, inset: 0, firstBaseline: 'ascent' }, opacity: 1, blend: 'normal', ap: emptyAppearance(), next, ...(n.name ? { name: n.name } : {}) };
        return frame;
      });
    });
  }
  releaseThread(ids?: string[], all = false): boolean {
    const p = this.current; if (!p) return false;
    const t = new Set(this.targetIds(ids));
    const hit = threadChains(p.doc).filter((c) => c.some((x) => t.has(x.id)));
    if (!hit.length) { this.notice('Select threaded type first.'); return false; }
    if (all) return this.edit('Remove Threading', (d) => updateNodes(d, hit.flat().map((x) => x.id), (n) => (n.kind === 'text' ? { ...n, next: undefined } : n)));
    return this.edit('Release Threaded Text', (d) => detachFrames(d, t));
  }
  private styleSource(): TextNode | null { return this.selected().find((n): n is TextNode => n.kind === 'text') ?? null; }
  addTextStyle(kind: TextStyleKind, name: string): string {
    let id = '';
    const from = this.styleSource();
    this.edit(kind === 'char' ? 'New Character Style' : 'New Paragraph Style', (d) => { const r = addTextStyle(d, kind, name, from); id = r.id; return r.doc; });
    return id;
  }
  applyTextStyle(kind: TextStyleKind, id: string | null, ids?: string[], range?: [number, number]): boolean {
    const p = this.current; if (!p) return false;
    const t = this.targetIds(ids).filter((x) => findNode(p.doc, x)?.kind === 'text');
    if (!t.length) return false;
    return this.edit(kind === 'char' ? 'Character Style' : 'Paragraph Style', (d) => (kind === 'char' ? applyCharStyle(d, t, id, range) : applyParaStyle(d, t, id)), { keepAnchors: true });
  }
  redefineTextStyle(kind: TextStyleKind, id: string, range?: [number, number]): boolean {
    const from = this.styleSource();
    if (!from) { this.notice('Select type with the attributes the style should take.'); return false; }
    return this.edit('Redefine Style', (d) => redefineTextStyle(d, kind, id, from, range));
  }
  fontsUsed(): FontUse[] { const d = this.doc; return d ? fontsUsed(d) : []; }
  replaceFont(from: { font: string; style?: string }, to: { font: string; style: string }, ids?: string[]): number {
    let count = 0;
    this.edit('Replace Font', (d) => { const r = replaceFont(d, from, to, ids); count = r.count; return r.doc; });
    return count;
  }
  deleteTextStyle(kind: TextStyleKind, id: string): boolean { return this.edit('Delete Style', (d) => deleteTextStyle(d, kind, id)); }
  renameTextStyle(kind: TextStyleKind, id: string, name: string): boolean { return this.edit('Style Options', (d) => renameTextStyle(d, kind, id, name)); }
  setTextWrap(wrap: TextWrap | null, ids?: string[]): boolean { return this.applyToSelection(wrap ? 'Text Wrap' : 'Release Text Wrap', (n) => (n.kind === 'layer' ? n : ({ ...n, wrap: wrap ?? undefined }) as VNode), ids); }
  private outlined(t: TextNode, runs: OutlineRun[]): VNode {
    const b = runs.length > 1 ? layoutText(t).bounds : null, m: Mat = t.mode === 'path' ? [1, 0, 0, 1, 0, 0] : t.xf;
    const across = (q: Paint): Paint => {
      if (!b || q.type !== 'gradient' || q.gradient.geom || q.gradient.kind === 'freeform') return q;
      const g = gradientGeom(q.gradient, b), a = apply(m, g.x1, g.y1), z = apply(m, g.x2, g.y2);
      return { ...q, gradient: { ...q.gradient, geom: { x1: a.x, y1: a.y, x2: z.x, y2: z.y } } };
    };
    const look = { opacity: t.opacity, blend: t.blend, name: t.name };
    const parts = runs.map(({ d, style: st }): VNode => {
      const items = [...(st.fill.type !== 'none' ? [fill(across(st.fill))] : []), ...(st.stroke.type !== 'none' ? [stroke(across(st.stroke), st.strokeWidth)] : []), ...t.ap.items.map((i) => ({ ...i, paint: across(i.paint) }))];
      return { id: newId('c'), kind: 'compound', rule: 'nonzero', children: d.map((sp) => ({ id: newId(), kind: 'path', d: [sp], rule: 'nonzero', opacity: 1, blend: 'normal', ap: emptyAppearance() })), opacity: 1, blend: 'normal', ap: { items, effects: b ? [] : t.ap.effects }, ...(b ? {} : look) };
    });
    return b ? { id: newId('g'), kind: 'group', clip: false, children: parts, ap: { items: [], effects: t.ap.effects }, ...look } : parts[0];
  }
  /** `provider` gives the outlines of a text, whole or as runs of characters painted alike, each with its style. Runs keep every color: more than one becomes a group with a compound path for each. */
  async createOutlines(provider: (n: TextNode) => Promise<PathData | OutlineRun[] | null>, ids?: string[]): Promise<boolean> {
    const p = this.current; if (!p) return false;
    const texts = this.targetIds(ids).map((id) => findNode(p.doc, id)).filter((n): n is TextNode => n?.kind === 'text');
    if (!texts.length) return false;
    const made = new Map<string, VNode>();
    for (const t of texts) {
      const got = (await provider(t)) ?? [], st = t.spans[0]?.style ?? DEFAULT_CHAR;
      const runs = got.length && 'style' in got[0] ? (got as OutlineRun[]).filter((r) => r.d.length) : got.length ? [{ d: got as PathData, style: st }] : [];
      if (!runs.length) { this.notice(vf('The outlines of “{text}” need its font, {font}, which formpath could not load.', { text: clip(plainText(t), 30), font: t.spans[0]?.style.font ?? '' }), 'error'); continue; }
      made.set(t.id, this.outlined(t, runs));
    }
    if (!made.size) return false;
    return this.edit('Create Outlines', (d) => ({ doc: updateNodes(d, [...made.keys()], (n) => made.get(n.id) ?? n), select: [...made.values()].map((n) => n.id) }));
  }

  addSwatch(name: string, paint: Paint, global = false, spot = false, group?: string): string {
    const id = newId('s');
    this.edit('New Swatch', (d) => ({ ...d, swatches: [...d.swatches, { id, name, paint, global, spot, ...(group ? { group } : {}) }] }));
    return id;
  }
  editSwatch(id: string, patch: Partial<{ name: string; paint: Paint; global: boolean; spot: boolean }>): void {
    this.edit('Swatch Options', (d) => {
      const sw = d.swatches.find((s) => s.id === id);
      let out: Doc = { ...d, swatches: d.swatches.map((s) => (s.id === id ? { ...s, ...patch } : s)) };
      if (sw && (sw.global || sw.spot) && patch.paint && patch.paint.type === 'color' && sw.paint.type === 'color') {
        const newColor = patch.paint.color, relink = (p: Paint): Paint => (p.type === 'color' && p.swatch === id ? { ...p, color: newColor } : p);
        out = mapPaints(out, relink);
        out = { ...out, swatches: out.swatches.map((s) => { const paint = relink(s.paint); return paint === s.paint ? s : { ...s, paint }; }) };
        this.fillPaint = relink(this.fillPaint); this.strokePaint = relink(this.strokePaint);
      }
      return out;
    });
    this.emit('colors', null);
  }
  deleteSwatch(id: string): void { this.deleteSwatches([id]); }
  deleteSwatches(ids: string[]): void {
    const gone = new Set(ids.filter((id) => !this.doc?.swatches.find((s) => s.id === id)?.name.startsWith('[')));
    if (!gone.size) return;
    this.edit(gone.size > 1 ? 'Delete Swatches' : 'Delete Swatch', (d) => ({ ...mapPaints(d, unlinked(d, gone)), swatches: d.swatches.filter((s) => !gone.has(s.id)).map((s) => (s.paint.type === 'color' && s.paint.swatch && gone.has(s.paint.swatch) ? { ...s, paint: { type: 'color' as const, color: tinted(s.paint.color, s.paint.tint ?? 100) } } : s)) }));
  }
  addTintSwatch(parent: string, tint: number): string {
    const sw = this.doc?.swatches.find((s) => s.id === parent);
    if (!sw || sw.paint.type !== 'color' || !(sw.global || sw.spot)) { this.notice('Tints come from global or spot swatches: pick one first.', 'error'); return ''; }
    const t = Math.round(Math.max(0, Math.min(100, tint)));
    return this.addSwatch(`${sw.name} ${t}%`, { type: 'color', color: sw.paint.color, swatch: sw.id, tint: t }, false, false, sw.group);
  }
  swatchGroups(): string[] { const out: string[] = []; for (const s of this.doc?.swatches ?? []) if (s.group && !out.includes(s.group)) out.push(s.group); return out; }
  groupSwatches(ids: string[], name: string): boolean {
    const keep = new Set(ids), d0 = this.doc;
    if (!d0 || !name.trim()) return false;
    const picked = d0.swatches.filter((s) => keep.has(s.id) && !s.name.startsWith('['));
    if (!picked.length) { this.notice('Select swatches to put in the group (Shift or Mod click several).', 'error'); return false; }
    return this.edit('New Color Group', (d) => ({ ...d, swatches: [...d.swatches.filter((s) => !picked.some((p) => p.id === s.id)), ...picked.map((s) => ({ ...s, group: name.trim() }))] }));
  }
  moveSwatches(ids: string[], group: string | null, before: string | null = null): boolean {
    const keep = new Set(ids);
    if (!this.doc || !keep.size) return false;
    return this.edit(group ? 'Move to Color Group' : 'Move out of Color Group', (d) => {
      const moving = d.swatches.filter((s) => keep.has(s.id) && !s.name.startsWith('[')).map((s) => { const { group: _g, ...rest } = s; void _g; return group ? { ...rest, group } : rest; });
      const rest = d.swatches.filter((s) => !moving.some((m) => m.id === s.id));
      let at = before ? rest.findIndex((s) => s.id === before) : -1;
      if (at < 0) { const lastIn = group ? rest.map((s) => s.group).lastIndexOf(group) : rest.map((s) => !s.group).lastIndexOf(true); at = lastIn + 1; }
      return { ...d, swatches: [...rest.slice(0, at), ...moving, ...rest.slice(at)] };
    });
  }
  renameSwatchGroup(from: string, to: string): boolean {
    const name = to.trim();
    if (!name || name === from || !this.doc?.swatches.some((s) => s.group === from)) return false;
    return this.edit('Rename Color Group', (d) => ({ ...d, swatches: d.swatches.map((s) => (s.group === from ? { ...s, group: name } : s)) }));
  }
  ungroupSwatches(group: string, remove = false): boolean {
    if (!this.doc?.swatches.some((s) => s.group === group)) return false;
    return this.edit(remove ? 'Delete Color Group' : 'Ungroup Color Group', (d) => ({ ...(remove ? mapPaints(d, unlinked(d, new Set(d.swatches.filter((s) => s.group === group).map((s) => s.id)))) : d), swatches: remove ? d.swatches.filter((s) => s.group !== group) : d.swatches.map((s) => { if (s.group !== group) return s; const { group: _g, ...rest } = s; void _g; return rest; }) }));
  }
  addLibrarySwatches(lib: SwatchLibrary, only?: string[], opts: { group?: string | null } = {}): string[] {
    if (!this.current) return [];
    const ids: string[] = [];
    this.edit(`Add ${lib.name} Swatches`, (d) => {
      let swatches = [...d.swatches], patterns = [...d.patterns];
      for (const g of lib.groups) for (const s of g.swatches) {
        if (only && !only.includes(s.name)) continue;
        const group = opts.group === null ? undefined : opts.group ?? (g.name || undefined);
        const dup = swatches.find((x) => x.name === s.name && paintKey(x.paint) === paintKey(s.paint) && x.paint.type !== 'pattern');
        if (dup) { ids.push(dup.id); continue; }
        let paint = s.paint;
        if (s.pattern) {
          const had = patterns.find((p) => p.name === s.name);
          const pid = had?.id ?? newId('pt');
          if (!had) patterns = [...patterns, { id: pid, name: s.name, tile: s.pattern.tile, art: cloneNode(s.pattern.art), type: s.pattern.type, hs: s.pattern.hs, vs: s.pattern.vs }];
          const existing = swatches.find((x) => x.paint.type === 'pattern' && x.paint.pattern === pid);
          if (existing) { ids.push(existing.id); continue; }
          paint = { type: 'pattern', pattern: pid, xf: [1, 0, 0, 1, 0, 0] };
        }
        const id = newId('s');
        ids.push(id);
        swatches = [...swatches, { id, name: s.name, paint, global: !!s.global || !!s.spot, spot: !!s.spot, ...(group ? { group } : {}) }];
      }
      return { ...d, swatches, patterns };
    });
    return ids;
  }
  addUsedColors(): void {
    const p = this.current; if (!p) return;
    const found: Paint[] = [];
    for (const n of allNodes(p.doc)) for (const i of n.ap.items) { const pp = i.paint; if (pp.type === 'color' && !found.some((f) => f.type === 'color' && sameColor(f.color, pp.color)) && !p.doc.swatches.some((s) => s.paint.type === 'color' && sameColor(s.paint.color, pp.color))) found.push(pp); }
    if (!found.length) return;
    this.edit('Add Used Colors', (d) => ({ ...d, swatches: [...d.swatches, ...found.map((f) => ({ id: newId('s'), name: f.type === 'color' ? hex(f.color) : 'Color', paint: { ...f, swatch: undefined } as Paint, global: false, spot: false }))] }));
  }

  addGraphicStyle(name: string, fromId?: string): string {
    const p = this.current; if (!p) return '';
    const n = fromId ? findNode(p.doc, fromId) : this.appearanceTarget();
    if (!n) return '';
    const id = newId('g');
    this.edit('New Graphic Style', (d) => updateNodes({ ...d, styles: [...d.styles, { id, name, ap: n.ap, opacity: n.opacity, blend: n.blend }] }, [n.id], (x) => ({ ...x, style: id })));
    return id;
  }
  graphicStyleOf(n: VNode | null): string | null {
    const st = n?.style ? this.doc?.styles.find((s) => s.id === n.style) : null;
    return n && st && styleLinked(n, st) ? st.id : null;
  }
  redefineGraphicStyle(id: string, fromId?: string): boolean {
    const p = this.current; if (!p) return false;
    const st = p.doc.styles.find((s) => s.id === id || s.name === id), src = fromId ? findNode(p.doc, fromId) : this.appearanceTarget();
    if (!st || !src) return false;
    const next = { ...st, ap: src.ap, opacity: src.opacity, blend: src.blend };
    return this.edit('Redefine Graphic Style', (d) => {
      const linked = allNodes(d).filter((n) => n.style === st.id || n.id === src.id).map((n) => n.id);
      const out = updateNodes(d, linked, (n) => (n.id === src.id || styleLinked(n, st) ? (n.kind === 'text' ? { ...n, ap: next.ap, style: st.id } : { ...n, ap: next.ap, opacity: next.opacity, blend: next.blend, style: st.id }) : { ...n, style: undefined }));
      return { ...out, styles: out.styles.map((s) => (s.id === st.id ? next : s)) };
    });
  }
  breakGraphicStyleLink(ids?: string[]): boolean { return this.applyToSelection('Break Link to Graphic Style', (n) => (n.style ? { ...n, style: undefined } : n), ids); }
  loadStyleLibrary(key: string): string[] {
    const p = this.current, lib = styleLibrary(key);
    if (!p || !lib) return [];
    const have = new Map(p.doc.styles.map((s) => [s.name, s.id])), add = lib.styles.filter((s) => !have.has(s.name)).map((s) => ({ ...s, id: newId('g') }));
    if (add.length) this.edit(`Load ${lib.name}`, (d) => ({ ...d, styles: [...d.styles, ...add] }));
    return lib.styles.map((s) => have.get(s.name) ?? add.find((x) => x.name === s.name)?.id ?? '').filter(Boolean);
  }
  applyGraphicStyle(id: string, ids?: string[]): void {
    const st = this.doc?.styles.find((s) => s.id === id || s.name === id);
    if (!st) return;
    this.currentStyle = st.id;
    if (this.applyToSelection('Graphic Style', (n) => withStyle(n, st), ids) && !ids) this.rec({ op: 'style', id: st.name });
  }
  useLibraryStyle(key: string, name: string, ids?: string[]): string {
    const p = this.current, lib = styleLibrary(key), src = lib?.styles.find((s) => s.name === name);
    if (!p || !lib || !src) return '';
    const have = p.doc.styles.find((s) => s.name === src.name), st: GraphicStyle = have ?? { ...src, id: newId('g') }, t = this.targetIds(ids);
    this.currentStyle = st.id;
    this.edit(`Graphic Style ${st.name}`, (d) => updateNodes(have ? d : { ...d, styles: [...d.styles, st] }, t, (n) => withStyle(n, st)));
    return st.id;
  }

  private symbolArtOf(nodes: VNode[], reg: Pt): VNode {
    return nodes.length === 1 ? transformNode(cloneNode(nodes[0]), translate(-reg.x, -reg.y)) : { id: newId('g'), kind: 'group', clip: false, opacity: 1, blend: 'normal', ap: emptyAppearance(), children: nodes.map((n) => transformNode(cloneNode(n), translate(-reg.x, -reg.y))) };
  }
  makeSymbol(name: string, ids?: string[], o: { type?: 'static' | 'dynamic'; reg?: SymbolRegistration; slice?: boolean } = {}): string {
    const p = this.current; if (!p) return '';
    const t = this.targetIds(ids);
    const nodes = t.map((id) => findNode(p.doc, id) as VNode).filter(Boolean);
    if (!nodes.length) return '';
    const b = selectionBounds(p.doc, nodes);
    const reg = registrationPoint(b, o.reg ?? 'c');
    const art = this.symbolArtOf(nodes, reg);
    const sid = newId('y'), slice = o.slice ? defaultSlice(geomBounds(p.doc, art)) : null;
    const inst = { id: newId('i'), kind: 'symbol' as const, symbol: sid, xf: [1, 0, 0, 1, reg.x, reg.y] as Mat, opacity: 1, blend: 'normal' as BlendMode, ap: emptyAppearance() };
    this.edit('New Symbol', (d) => {
      const withSym = { ...d, symbols: [...d.symbols, { id: sid, name, art, reg: { x: 0, y: 0 }, type: o.type ?? 'dynamic', ...(slice ? { slice } : {}) }] };
      const last = t[t.length - 1];
      const lp = pathOf(withSym, last) as IndexPath;
      let out = removeNodes(withSym, t.filter((x) => x !== last));
      out = updateNodes(out, [last], () => inst);
      void lp;
      return { doc: out, select: [inst.id] };
    });
    this.currentSymbol = sid;
    return sid;
  }
  placeSymbol(symbolId: string, at: Pt, scale = 1): string {
    const sym = this.doc?.symbols.find((s) => s.id === symbolId || s.name === symbolId);
    if (!sym) return '';
    return this.addNodes('Place Symbol Instance', [{ id: newId('i'), kind: 'symbol', symbol: sym.id, xf: [scale, 0, 0, scale, at.x, at.y], opacity: 1, blend: 'normal', ap: emptyAppearance() }])[0] ?? '';
  }
  symbolDef(key?: string | null): SymbolDef | null {
    const d = this.doc, k = key ?? this.currentSymbol;
    return d && k ? d.symbols.find((s) => s.id === k || s.name === k) ?? null : null;
  }
  selectedInstances(ids?: string[]): Array<VNode & { kind: 'symbol' }> {
    const p = this.current;
    return p ? this.targetIds(ids).map((id) => findNode(p.doc, id)).filter((n): n is VNode & { kind: 'symbol' } => n?.kind === 'symbol') : [];
  }
  addLibrarySymbols(list: Array<{ name: string; art: VNode; type?: 'static' | 'dynamic'; slice?: SymbolDef['slice'] }>): string[] {
    const p = this.current; if (!p || !list.length) return [];
    const ids: string[] = [], add: SymbolDef[] = [];
    for (const s of list) {
      const have = p.doc.symbols.find((x) => x.name === s.name) ?? add.find((x) => x.name === s.name);
      if (have) { ids.push(have.id); continue; }
      const def: SymbolDef = { id: newId('y'), name: s.name, art: cloneNode(s.art), reg: { x: 0, y: 0 }, type: s.type ?? 'dynamic', ...(s.slice ? { slice: s.slice } : {}) };
      add.push(def); ids.push(def.id);
    }
    if (add.length) this.edit(add.length === 1 ? `Add Symbol ${add[0].name}` : 'Add Symbols', (d) => ({ ...d, symbols: [...d.symbols, ...add] }));
    this.currentSymbol = ids[ids.length - 1] ?? this.currentSymbol;
    this.emit('options', null);
    return ids;
  }
  duplicateSymbol(key?: string | null): string {
    const s = this.symbolDef(key);
    if (!s || !this.doc) return '';
    const names = new Set(this.doc.symbols.map((x) => x.name));
    let name = vf('{name} copy', { name: s.name }), k = 2;
    while (names.has(name)) name = vf('{name} copy {n}', { name: s.name, n: k++ });
    const def: SymbolDef = { ...s, id: newId('y'), name, art: cloneNode(s.art) };
    this.edit('Duplicate Symbol', (d) => ({ ...d, symbols: [...d.symbols, def] }));
    this.currentSymbol = def.id;
    this.emit('options', null);
    return def.id;
  }
  redefineSymbol(key?: string | null, ids?: string[]): boolean {
    const p = this.current, s = this.symbolDef(key);
    if (!p || !s) return false;
    const t = this.targetIds(ids).filter((id) => { const n = findNode(p.doc, id); return !!n && !(n.kind === 'symbol' && n.symbol === s.id); });
    const nodes = t.map((id) => findNode(p.doc, id) as VNode).filter(Boolean);
    if (!nodes.length) { this.notice('Select the artwork that should become the symbol.'); return false; }
    const b = selectionBounds(p.doc, nodes), reg = registrationPoint(b, 'c'), art = this.symbolArtOf(nodes, reg);
    const inst: VNode = { id: newId('i'), kind: 'symbol', symbol: s.id, xf: [1, 0, 0, 1, reg.x, reg.y], opacity: 1, blend: 'normal', ap: emptyAppearance() };
    const slice = s.slice ? defaultSlice(geomBounds(p.doc, art)) : s.slice;
    return this.edit('Redefine Symbol', (d) => {
      const withSym = { ...d, symbols: d.symbols.map((x) => (x.id === s.id ? { ...x, art, ...(slice !== undefined ? { slice } : {}) } : x)) };
      const last = t[t.length - 1];
      let out = removeNodes(withSym, t.filter((x) => x !== last));
      out = updateNodes(out, [last], () => inst);
      out = updateNodes(out, allNodes(out).filter((n) => n.kind === 'symbol' && n.symbol === s.id && n.parts).map((n) => n.id), (n) => (n.kind === 'symbol' ? { ...n, parts: undefined } : n));
      return { doc: out, select: [inst.id] };
    });
  }
  replaceSymbol(key: string, ids?: string[]): number {
    const s = this.symbolDef(key), insts = this.selectedInstances(ids);
    if (!s || !insts.length) return 0;
    this.edit('Replace Symbol', (d) => updateNodes(d, insts.map((n) => n.id), (n) => (n.kind === 'symbol' ? { ...n, symbol: s.id, parts: undefined } : n)));
    return insts.length;
  }
  setSymbolOptions(key: string, o: { name?: string; type?: 'static' | 'dynamic'; slice?: SymbolDef['slice'] | boolean }): boolean {
    const p = this.current, s = this.symbolDef(key);
    if (!p || !s) return false;
    const name = o.name?.trim();
    const slice = o.slice === true ? s.slice ?? defaultSlice(geomBounds(p.doc, s.art)) : o.slice === false ? null : o.slice;
    return this.edit('Symbol Options', (d) => ({ ...d, symbols: d.symbols.map((x) => (x.id === s.id ? { ...x, ...(name ? { name } : {}), ...(o.type ? { type: o.type } : {}), ...(slice !== undefined ? { slice } : {}) } : x)) }));
  }
  resetSymbolParts(ids?: string[]): number {
    const insts = this.selectedInstances(ids).filter((n) => n.parts);
    if (!insts.length) return 0;
    this.edit('Reset Symbol Overrides', (d) => updateNodes(d, insts.map((n) => n.id), (n) => (n.kind === 'symbol' ? { ...n, parts: undefined } : n)));
    return insts.length;
  }
  symbolPart: { instance: string; part: string } | null = null;
  activeSymbolPart(): { instance: string; part: string } | null {
    const p = this.current, sp = this.symbolPart;
    if (!p || !sp || p.selection.size !== 1 || !p.selection.has(sp.instance)) return null;
    const n = findNode(p.doc, sp.instance);
    return n?.kind === 'symbol' && isDynamic(p.doc.symbols.find((s) => s.id === n.symbol)) ? sp : null;
  }
  pickSymbolPart(id: string, at: Pt, tol: number): string | null {
    const p = this.current, n = p ? findNode(p.doc, id) : null;
    if (!p || n?.kind !== 'symbol' || !isDynamic(p.doc.symbols.find((s) => s.id === n.symbol))) return null;
    const part = symbolPartHit(p.doc, n, at, { tol, outline: this.view.outline });
    this.symbolPart = part ? { instance: id, part } : null;
    this.emit('overlay', null); this.emit('options', null);
    return part;
  }
  setSymbolPart(instance: string, part: string, patch: { fill?: Paint; stroke?: Paint; strokeWidth?: number; opacity?: number }): boolean {
    const p = this.current, n = p ? findNode(p.doc, instance) : null;
    if (!p || n?.kind !== 'symbol') return false;
    const art = partArt(p.doc, n);
    if (!art || !findPart(art, part)) return false;
    return this.edit('Symbol Override', (d) => updateNodes(d, [instance], (x) => (x.kind === 'symbol' ? withPartEdit(d, x, part, (c) => {
      let ap = c.ap;
      if (patch.fill) ap = withFirstFill(ap, patch.fill);
      if (patch.stroke || patch.strokeWidth !== undefined) ap = withFirstStroke(ap, { ...(patch.stroke ? { paint: patch.stroke } : {}), ...(patch.strokeWidth !== undefined ? { width: patch.strokeWidth } : {}) });
      return { ...c, ap, ...(patch.opacity !== undefined ? { opacity: patch.opacity } : {}) } as VNode;
    }) : x)));
  }
  get symbolSession(): SymbolSession | null { return this.current?.symbolEdit ?? null; }
  private syncSymbolEdit(p: Project, doc: Doc): Doc {
    const s = p.symbolEdit;
    if (!s) return doc;
    const g = findNode(doc, s.group);
    if (!g || g.kind !== 'group') return doc;
    const art = sessionArt(g, s), def = doc.symbols.find((x) => x.id === s.symbol);
    if (!def || def.art === art) return doc;
    return { ...doc, symbols: doc.symbols.map((x) => (x.id === s.symbol ? { ...x, art } : x)) };
  }
  enterSymbolEdit(key?: string | null, instanceId?: string | null): boolean {
    const p = this.current, def = this.symbolDef(key);
    if (!p || !def) { this.notice('Pick a symbol in the Symbols panel first.'); return false; }
    if (p.patternEdit) this.exitPatternEdit(true);
    if (p.symbolEdit) this.exitSymbolEdit(true);
    const inst = instanceId ? findNode(p.doc, instanceId) : null, onInst = inst?.kind === 'symbol' && inst.symbol === def.id ? inst : null;
    const v = p.viewport, origin = onInst ? { x: onInst.xf[4], y: onInst.xf[5] } : v.toDoc(v.centerX, v.height / 2);
    const { kids, shell, plain, ids } = sessionStart(def, origin);
    const g: GroupNode = { id: newId('g'), kind: 'group', name: vf('Symbol: {name}', { name: def.name }), clip: false, children: kids, opacity: 1, blend: 'normal', ap: emptyAppearance() };
    const mark = p.history.mark(), start = p.history.current, before = [...p.selection];
    const session: SymbolSession = { symbol: def.id, group: g.id, instance: onInst?.id ?? null, hidden: !!onInst?.hidden, origin, shell, plain, mark, start, before, ids };
    const ok = this.edit('Edit Symbol', (d) => {
      const ip = onInst ? pathOf(d, onInst.id) : null;
      const at = ip ? { parent: ip.slice(0, -1), index: ip[ip.length - 1] + 1 } : this.insertionPoint(d, p, { layer: p.activeLayer });
      let out = insertInto(d, at.parent, at.index, [g]);
      if (onInst) out = updateNodes(out, [onInst.id], (n) => ({ ...n, hidden: true }));
      return { doc: out, select: [] };
    });
    if (!ok) return false;
    p.symbolEdit = session;
    p.isolation = g.id;
    this.currentSymbol = def.id;
    this.emit('selection', null); this.emit('render', null); this.emit('overlay', null); this.emit('options', null);
    return true;
  }
  exitSymbolEdit(save = true): boolean {
    const p = this.current, s = p?.symbolEdit;
    if (!p || !s) return false;
    const g = findNode(p.doc, s.group);
    if (save && g?.kind === 'group' && !g.children.length) { this.notice('A symbol needs some art: undo the deletion or cancel the edit.', 'error'); return false; }
    p.symbolEdit = null;
    p.isolation = null;
    if (!save || g?.kind !== 'group') {
      const st = p.history.rewind(s.mark, s.start);
      if (st) this.restore(p, st.doc, s.before); else this.refresh();
      this.emit('history', null);
      return false;
    }
    const art = sessionArt(g, s);
    this.edit('Edit Symbol', (d) => {
      let out = removeNodes(d, [s.group]);
      out = { ...out, symbols: out.symbols.map((x) => (x.id === s.symbol ? { ...x, art } : x)) };
      if (s.instance) out = updateNodes(out, [s.instance], (n) => ({ ...n, hidden: s.hidden || undefined }));
      return { doc: out, select: s.instance && findNode(out, s.instance) ? [s.instance] : s.before };
    });
    if (p.history.squash(s.mark)) this.emit('history', null);
    return true;
  }
  setSymbolSlice(key: string, slice: SymbolDef['slice']): boolean {
    const s = this.symbolDef(key);
    return !!s && this.edit('9-Slice Scaling Guides', (d) => ({ ...d, symbols: d.symbols.map((x) => (x.id === s.id ? { ...x, slice } : x)) }));
  }
  symbolism(args: SymbolismArgs, ids?: string[]): number {
    const t = this.targetIds(ids);
    let touched = 0;
    this.edit(SYMBOLISM_NAMES[args.op], (d) => { const r = applySymbolism(d, t, args); touched = r.touched; return r.doc; });
    return touched;
  }
  traceTargets(ids?: string[]): string[] { const d = this.doc; return d ? this.targetIds(ids).filter((id) => { const n = findNode(d, id); return n?.kind === 'group' && !!n.trace; }) : []; }
  setTraceView(view: TraceView, ids?: string[]): boolean {
    const t = this.traceTargets(ids);
    return t.length > 0 && this.applyToSelection('Trace Image View', (n) => (n.kind === 'group' && n.trace ? { ...n, trace: { ...n.trace, view } } : n), t);
  }
  expandTrace(ids?: string[]): boolean {
    const t = this.traceTargets(ids);
    if (!t.length) return false;
    return this.applyToSelection('Expand Trace Image', (n) => (n.kind === 'group' && n.trace ? { ...n, trace: undefined, name: n.name === 'Image Tracing' ? 'Trace Image' : n.name } : n), t);
  }
  releaseTrace(ids?: string[]): boolean {
    const t = this.traceTargets(ids);
    if (!t.length) return false;
    return this.edit('Release Trace Image', (d) => {
      const out: string[] = [];
      let doc = d;
      for (const id of t) {
        const n = findNode(doc, id);
        if (n?.kind !== 'group' || !n.trace) continue;
        const src = findNode(doc, n.trace.src.id) ? { ...n.trace.src, id: newId('i') } : n.trace.src;
        out.push(src.id);
        doc = updateNodes(doc, [id], () => src);
      }
      return { doc, select: out };
    });
  }
  livePaintTargets(ids?: string[]): string[] { const d = this.doc; return d ? this.targetIds(ids).filter((id) => { const n = findNode(d, id); return n?.kind === 'group' && !!n.livePaint; }) : []; }
  makeLivePaint(ids?: string[]): string | null {
    const p = this.current; if (!p) return null;
    const nodes = topObjects(p.doc, this.targetIds(ids)).map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n && n.kind !== 'layer');
    const host = nodes.find((n): n is GroupNode => n.kind === 'group' && !!n.livePaint) ?? null;
    const adds = nodes.filter((n) => n !== host && (n.kind === 'path' || n.kind === 'compound' || n.kind === 'group') && edgePaths([n]).length > 0);
    if (!adds.length) { if (!host) this.notice('Select paths to make a Fill Regions group.'); return host?.id ?? null; }
    const strip = (n: VNode): VNode => { const base = { ...n, ap: { ...n.ap, items: n.ap.items.filter((i) => i.kind !== 'fill') } } as VNode; const ch = base.kind === 'compound' ? null : childrenOf(base); return ch ? ({ ...base, children: ch.map(strip) } as VNode) : base; };
    const fillAt = (at: Pt): Paint | null => {
      let out: Paint | null = null;
      const walk = (n: VNode): void => {
        if (n.hidden) return;
        const f = n.ap.items.find((i) => i.kind === 'fill' && i.visible)?.paint;
        const d = n.kind === 'path' ? n.d : n.kind === 'compound' ? n.children.flatMap((c) => c.d) : null;
        if (d && f && f.type !== 'none' && insideFill(d, at, n.kind === 'path' || n.kind === 'compound' ? n.rule : 'nonzero')) out = f;
        if (n.kind !== 'compound') childrenOf(n)?.forEach(walk);
      };
      adds.forEach(walk);
      return out;
    };
    const lp = host?.livePaint ?? { fills: [], gap: 0 };
    const g: GroupNode = { id: host?.id ?? newId('g'), kind: 'group', clip: false, name: host?.name ?? 'Fill Regions', children: [...(host?.children ?? []), ...adds.map(strip)], opacity: host?.opacity ?? 1, blend: host?.blend ?? 'normal', ap: host?.ap ?? emptyAppearance(), livePaint: lp };
    const fills = [...lp.fills];
    for (const f of liveFaces(g)) {
      if (lp.fills.some((s) => faceContains(f, s.at))) continue;
      const at = interiorOf(f);
      const paint = fillAt(at);
      if (paint) fills.push({ at, paint });
    }
    const made: GroupNode = { ...g, livePaint: { ...lp, fills } };
    const order = inDocOrder(p.doc, [...(host ? [host] : []), ...adds].map((n) => n.id)), last = order[order.length - 1];
    this.edit(host ? 'Merge Fill Regions' : 'Make Fill Regions', (d) => ({ doc: updateNodes(removeNodes(d, order.filter((id) => id !== last)), [last], () => made), select: [made.id] }));
    return made.id;
  }
  livePaintFill(groupId: string, at: Pt | Pt[], paint: Paint): boolean {
    const n = this.doc ? findNode(this.doc, groupId) : null;
    if (n?.kind !== 'group' || !n.livePaint) return false;
    const faces = liveFaces(n), pts = Array.isArray(at) ? at : [at];
    const hits = pts.map((q) => ({ q, f: faces.find((f) => faceContains(f, q)) })).filter((x): x is { q: Pt; f: LiveFace } => !!x.f);
    if (!hits.length) { this.notice('Click inside an area closed by the Fill Regions paths, or widen Gap Options.'); return false; }
    const fills = [...n.livePaint.fills.filter((s) => !hits.some((h) => faceContains(h.f, s.at))), ...hits.map((h) => ({ at: h.q, paint }))];
    return this.edit('Fill Regions', (d) => updateNodes(d, [groupId], (x) => (x.kind === 'group' && x.livePaint ? { ...x, livePaint: { ...x.livePaint, fills } } : x)));
  }
  private edgePieces(groupId: string, at: Pt, tol: number): { c: PathNode; sub: number; pieces: SubPath[]; near: number } | null {
    const n = this.doc ? findNode(this.doc, groupId) : null;
    if (n?.kind !== 'group' || !n.livePaint) return null;
    const leaves: PathNode[] = [];
    walk(n.children, (c) => { if (c.kind === 'path' && !c.guide) leaves.push(c); });
    let best: { c: PathNode; sub: number; d: number } | null = null;
    for (const c of leaves) { const r = nearestOnPath(c.d, at); if (r && r.d <= tol && (!best || r.d < best.d)) best = { c, sub: r.sub, d: r.d }; }
    if (!best) return null;
    const { c, sub } = best, sp = c.d[sub];
    const offsets: number[] = [];
    for (const o of leaves) o.d.forEach((other, k) => { if (o.id === c.id && k === sub) return; try { for (const x of intersections(sp, other)) offsets.push(x.offsetA); } catch { } });
    let pieces: SubPath[] = [sp];
    try { if (offsets.length) pieces = splitAtOffsets(sp, offsets); } catch { pieces = [sp]; }
    if (!pieces.length) pieces = [sp];
    const near = pieces.reduce((bi, p, i) => ((nearestOnPath([p], at)?.d ?? Infinity) < (nearestOnPath([pieces[bi]], at)?.d ?? Infinity) ? i : bi), 0);
    return { c, sub, pieces, near };
  }
  livePaintEdgePiece(groupId: string, at: Pt, tol: number): SubPath | null { const r = this.edgePieces(groupId, at, tol); return r ? r.pieces[r.near] : null; }
  livePaintEdge(groupId: string, at: Pt, patch: Partial<StrokeItem>, tol: number): boolean {
    const found = this.edgePieces(groupId, at, tol);
    if (!found) return false;
    const { c, sub, pieces, near } = found;
    const styled = (ap: Appearance): Appearance => (ap.items.some((i) => i.kind === 'stroke') ? withFirstStroke(ap, patch) : { ...ap, items: [...ap.items, { ...stroke(patch.paint ?? this.strokePaint, this.strokeWidth || 1), ...patch }] });
    const rest = c.d.filter((_, k) => k !== sub);
    const made: VNode[] = pieces.map((p, i) => ({ ...c, id: i === 0 && !rest.length ? c.id : newId('p'), live: undefined, d: [p], ap: i === near ? styled(c.ap) : c.ap }));
    if (rest.length) made.unshift({ ...c, live: undefined, d: rest });
    return this.edit('Fill Regions Edge', (d) => updateNodes(d, [c.id], () => made));
  }
  livePaintSelection: { group: string; faces: Pt[]; edges: Pt[] } | null = null;
  private livePaintSelected(): { group: string; faces: Pt[]; edges: Pt[] } | null {
    const s = this.livePaintSelection, n = s && this.doc ? findNode(this.doc, s.group) : null;
    return s && this.tool === 'livePaintSelect' && n?.kind === 'group' && n.livePaint && (s.faces.length || s.edges.length) ? s : null;
  }
  private livePaintEdges(s: { group: string; edges: Pt[] }, patch: Partial<StrokeItem>): void {
    this.beginStep();
    for (const q of s.edges) this.livePaintEdge(s.group, q, patch, 1);
    this.endStep();
  }
  setLivePaintGap(gap: number, ids?: string[]): boolean {
    const t = this.livePaintTargets(ids);
    return t.length > 0 && this.applyToSelection('Gap Options', (n) => (n.kind === 'group' && n.livePaint ? { ...n, livePaint: { ...n.livePaint, gap: Math.max(0, gap) } } : n), t);
  }
  private expandedLivePaint(n: GroupNode): GroupNode {
    const faces = liveFaceNodes(n).map((f) => ({ ...f, id: newId('p') }));
    const edges = n.children.map((c) => cloneNode(c)).filter((c) => c.ap.items.some((i) => i.kind === 'stroke' && i.paint.type !== 'none') || childrenOf(c));
    return { ...n, livePaint: undefined, children: [...(faces.length ? [{ id: newId('g'), kind: 'group', clip: false, name: 'Fills', children: faces, opacity: 1, blend: 'normal', ap: emptyAppearance() } as GroupNode] : []), ...(edges.length ? [{ id: newId('g'), kind: 'group', clip: false, name: 'Strokes', children: edges, opacity: 1, blend: 'normal', ap: emptyAppearance() } as GroupNode] : [])] };
  }
  expandLivePaint(ids?: string[]): boolean {
    const t = this.livePaintTargets(ids);
    return t.length > 0 && this.applyToSelection('Expand Fill Regions', (n) => (n.kind === 'group' && n.livePaint ? this.expandedLivePaint(n) : n), t);
  }
  releaseLivePaint(ids?: string[]): boolean {
    const t = this.livePaintTargets(ids);
    return t.length > 0 && this.applyToSelection('Release Fill Regions', (n) => (n.kind === 'group' && n.livePaint ? { ...n, livePaint: undefined, name: undefined } : n), t);
  }
  intertwineTargets(ids?: string[]): string[] { const d = this.doc; return d ? this.targetIds(ids).filter((id) => { const n = findNode(d, id); return n?.kind === 'group' && !!n.intertwine; }) : []; }
  makeIntertwine(ids?: string[]): string | null {
    const p = this.current; if (!p) return null;
    const nodes = topObjects(p.doc, this.targetIds(ids)).map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n && n.kind !== 'layer');
    if (nodes.some((n) => n.kind === 'repeat' || (n.kind === 'group' && (n.livePaint || n.intertwine || n.shaper || n.dim)))) { this.notice('Interlace does not work with Fill Regions, Repeat, Shaper, dimension or other Interlace objects.'); return null; }
    if (nodes.length < 2 || !intertwineOverlapping(p.doc, nodes)) { this.notice('Select two or more overlapping objects to intertwine.'); return null; }
    const order = inDocOrder(p.doc, nodes.map((n) => n.id)), last = order[order.length - 1];
    const g = intertwineNode(order.map((id) => findNode(p.doc, id) as VNode));
    try { g.intertwine = weaveZones(p.doc, g.children); } catch (err) { this.notice(message(err), 'error'); }
    this.edit('Make Interlace', (d) => ({ doc: updateNodes(removeNodes(d, order.filter((id) => id !== last)), [last], () => g), select: [g.id] }));
    return g.id;
  }
  private setIntertwine(name: string, groupId: string, make: (doc: Doc, g: GroupNode) => IntertwineSpec | null): boolean {
    const doc = this.doc, g = doc ? findNode(doc, groupId) : null;
    if (!doc || g?.kind !== 'group' || !g.intertwine) return false;
    let s: IntertwineSpec | null = null;
    try { s = make(doc, g); } catch (err) { this.notice(`${name}: ${message(err)}`, 'error'); return false; }
    if (!s) return false;
    const spec = s;
    return this.edit(name, (d) => updateNodes(d, [groupId], (x) => (x.kind === 'group' && x.intertwine ? { ...x, intertwine: spec } : x)));
  }
  intertwineFlip(groupId: string, at: Pt): boolean { return this.setIntertwine('Interlace', groupId, (d, g) => flipIntertwine(d, g, at)); }
  intertwineZone(groupId: string, loop: Pt[]): boolean { return this.setIntertwine('Interlace Area', groupId, (d, g) => intertwineLasso(d, g, loop)); }
  releaseIntertwine(ids?: string[]): boolean {
    const t = this.intertwineTargets(ids);
    if (!t.length) return false;
    return this.edit('Release Interlace', (d) => {
      let out = d;
      const sel: string[] = [];
      for (const id of t) { const n = findNode(out, id); if (n?.kind !== 'group') continue; sel.push(...n.children.map((c) => c.id)); out = updateNodes(out, [id], () => n.children); }
      return { doc: out, select: sel };
    });
  }
  shaperTargets(ids?: string[]): string[] { const d = this.doc; return d ? this.targetIds(ids).filter((id) => { const n = findNode(d, id); return n?.kind === 'group' && !!n.shaper; }) : []; }
  shaperSelection: { group: string; at: Pt } | null = null;
  private shaperFaceSelected(): { group: string; at: Pt } | null {
    const s = this.shaperSelection, n = s && this.doc ? findNode(this.doc, s.group) : null;
    return s && this.tool === 'shaper' && n?.kind === 'group' && n.shaper && shaperRegionAt(n, s.at) ? s : null;
  }
  addShaperShape(points: Pt[]): { id: string; kind: ShapeKind } | null {
    const r = recognizeShape(points);
    if (!r) return null;
    const line = r.live.kind === 'line';
    const node = this.makePath(r.d, { live: r.live, ...(line ? { ap: { items: [stroke(this.strokePaint.type === 'none' ? solid(BLACK) : this.strokePaint, this.strokeWidth)], effects: [] } } : {}) });
    const [id] = this.addNodes(`Shaper ${r.kind[0].toUpperCase()}${r.kind.slice(1)}`, [node]);
    return id ? { id, kind: r.kind } : null;
  }
  shaperScribble(points: Pt[], op: ShaperOp): { action: 'cut' | 'merge' | 'remove' | 'none'; id: string | null } | null {
    const p = this.current; if (!p || points.length < 2) return null;
    const doc = p.doc, probe = samplePolyline(points, 3);
    const usable = (n: VNode): boolean => !isLocked(doc, n.id) && isVisible(doc, n.id);
    let host: GroupNode | null = null;
    walk(doc.layers, (n) => { if (n.kind === 'group' && n.shaper) { if (usable(n) && probe.some((q) => shaperRegionAt(n, q))) host = n; return false; } if (n.kind === 'group' && (n.intertwine || n.livePaint || n.dim || n.trace)) return false; });
    const apply = (g: GroupNode, fresh: string[] | null): { action: 'cut' | 'merge' | 'remove' | 'none'; id: string | null } | null => {
      const res = shaperScribble(g, points, op);
      if (!res) return null;
      if (res.kind === 'none') return { action: 'none', id: null };
      const made: VNode[] = res.kind === 'remove' ? (() => { const kids = g.children.filter((_, i) => !res.indices.includes(i)); return kids.length >= 2 ? [{ ...g, children: kids }] : kids; })() : [{ ...g, shaper: res.spec }];
      const keepId = made.length === 1 ? made[0].id : null;
      const name = res.kind === 'cut' ? 'Shaper Punch' : res.kind === 'merge' ? 'Shaper Merge' : 'Shaper Delete';
      this.edit(name, (d) => {
        if (!fresh) return { doc: updateNodes(d, [g.id], () => made), select: made.map((m) => m.id) };
        const last = fresh[fresh.length - 1];
        return { doc: updateNodes(removeNodes(d, fresh.filter((id) => id !== last)), [last], () => made), select: made.map((m) => m.id) };
      });
      return { action: res.kind, id: keepId };
    };
    const found = host as GroupNode | null;
    if (found) return apply(found, null);
    const cands: VNode[] = [];
    walk(doc.layers, (n) => {
      if (n.kind === 'layer') return;
      if (n.kind === 'group') return n.clip || n.shaper || n.intertwine || n.livePaint || n.dim || n.trace ? false : undefined;
      if ((n.kind === 'path' && !n.guide) || n.kind === 'compound') { const g = geometryOf(n); if (g && usable(n) && g.d.some((sp) => sp.pts.length > 2) && probe.some((q) => inArea(g.d.map((sp) => ({ ...sp, closed: true })), q))) cands.push(n); }
      return n.kind === 'compound' ? false : undefined;
    });
    if (!cands.length) return null;
    const order = inDocOrder(doc, cands.map((n) => n.id));
    if (op === 'delete') {
      if (cands.length === 1) { this.edit('Shaper Delete', (d) => ({ doc: removeNodes(d, [cands[0].id]), select: [] })); return { action: 'remove', id: null }; }
      const temp = shaperNode(order.map((id) => findNode(doc, id) as VNode)), res = shaperScribble(temp, points, 'delete');
      if (!res) return null;
      if (res.kind !== 'remove') return { action: 'none', id: null };
      const gone = res.indices.map((i) => temp.children[i].id);
      this.edit('Shaper Delete', (d) => ({ doc: removeNodes(d, gone), select: [] }));
      return { action: 'remove', id: null };
    }
    if (cands.length === 1) return { action: 'none', id: null };
    return apply(shaperNode(order.map((id) => findNode(doc, id) as VNode)), order);
  }
  shaperFill(groupId: string, at: Pt, paint: Paint): boolean {
    const g = this.doc ? findNode(this.doc, groupId) : null;
    if (g?.kind !== 'group' || !g.shaper) return false;
    const s = shaperFill(g, at, paint);
    return !!s && this.edit('Shaper Face Fill', (d) => updateNodes(d, [groupId], (x) => (x.kind === 'group' && x.shaper ? { ...x, shaper: s } : x)));
  }
  expandShaper(ids?: string[]): boolean {
    const t = this.shaperTargets(ids);
    return t.length > 0 && this.applyToSelection('Expand Shaper Group', (n) => (n.kind === 'group' && n.shaper ? expandedShaper(n) : n), t);
  }
  breakSymbolLink(ids?: string[]): void {
    const p = this.current; if (!p) return;
    this.run('Break Link to Symbol', (d, t) => {
      const ids2: string[] = [];
      const out = updateNodes(d, t, (n) => {
        if (n.kind !== 'symbol') return n;
        const baked = bakedInstance(d, n);
        if (!baked) return n;
        const art = transformNode(cloneNode(baked), n.xf);
        ids2.push(art.id);
        return art;
      });
      return { doc: out, ids: ids2 };
    }, ids);
  }

  makeBlend(steps?: number, spacing: 'smooth' | 'steps' | 'distance' = 'steps', distance = 10, ids?: string[]): boolean {
    const t = this.targetIds(ids);
    if (t.length < 2) { this.notice('Select two or more objects to blend.'); return false; }
    return this.edit('Make Blend', (d) => {
      const nodes = t.map((id) => findNode(d, id) as VNode);
      const blend: VNode = { id: newId('b'), kind: 'blend', children: nodes, spec: { spacing, steps: steps ?? this.options.blendSteps, distance, alignToPath: false, spine: null }, opacity: 1, blend: 'normal', ap: emptyAppearance() };
      const last = t[t.length - 1];
      let out = removeNodes(d, t.filter((x) => x !== last));
      out = updateNodes(out, [last], () => blend);
      return { doc: out, select: [blend.id] };
    });
  }
  setBlendSpec(patch: Partial<import('./types').BlendSpec>, ids?: string[]): boolean { return this.applyToSelection('Blend Options', (n) => (n.kind === 'blend' ? { ...n, spec: { ...n.spec, ...patch } } : n), ids); }
  releaseLive(ids?: string[]): boolean {
    return this.run('Release', (d, t) => {
      let out = d;
      const res: string[] = [];
      for (const id of t) {
        const n = findNode(out, id);
        if (!n || (n.kind !== 'blend' && n.kind !== 'envelope' && n.kind !== 'repeat')) { res.push(id); continue; }
        const kids = n.children;
        out = updateNodes(out, [id], () => (n.kind === 'envelope' ? [...kids, { id: newId('p'), kind: 'path', d: envelopeOutline(out, n), rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [fill(NONE), stroke(NONE)], effects: [] } } as VNode] : kids));
        res.push(...kids.map((k) => k.id));
      }
      return { doc: out, ids: res };
    }, ids);
  }
  expand(what: 'appearance' | 'object' | 'all' = 'all', ids?: string[], baked?: ReadonlyMap<string, VNode>): boolean {
    const p = this.current; if (!p) return false;
    this.bakes = baked && baked.size ? baked : null;
    try {
      return this.run('Expand', (d, t) => {
        let out = d;
        const res: string[] = [];
        for (const v of this.bakes?.values() ?? []) if (v.kind === 'image') out = { ...out, images: { ...out.images, [v.src]: { mime: 'image/png', w: v.w, h: v.h } } };
        for (const id of t) {
          const n = findNode(out, id);
          if (!n) continue;
          const rep = this.expandNode(out, n, what);
          out = updateNodes(out, [id], () => rep);
          res.push(...rep.map((r) => r.id));
        }
        return { doc: out, ids: res };
      }, ids);
    } finally { this.bakes = null; }
  }
  private expandNode(doc: Doc, n: VNode, what: 'appearance' | 'object' | 'all'): VNode[] {
    const obj = what !== 'appearance', app = what !== 'object';
    if (obj && (n.kind === 'blend' || n.kind === 'envelope' || n.kind === 'repeat')) {
      const kids = liveChildren(doc, n).map((c) => ({ ...cloneNode(c) }));
      return [{ id: newId('g'), kind: 'group', clip: false, children: kids.flatMap((k) => this.expandNode(doc, k, what)), opacity: n.opacity, blend: n.blend, ap: emptyAppearance(), name: nodeLabel(n) }];
    }
    if (obj && n.kind === 'symbol') { const s = bakedInstance(doc, n); return s ? this.expandNode(doc, transformNode(cloneNode(s), n.xf), what) : [n]; }
    if (obj && n.kind === 'group' && n.trace) return this.expandNode(doc, { ...n, trace: undefined }, what);
    if (obj && n.kind === 'group' && n.livePaint) return this.expandNode(doc, this.expandedLivePaint(n), what);
    if (obj && n.kind === 'group' && n.dim) return this.expandNode(doc, { ...n, dim: undefined }, what);
    if (obj && n.kind === 'group' && n.graph) return this.expandNode(doc, { ...n, graph: undefined, graphKey: undefined }, what);
    if (obj && n.kind === 'group' && n.intertwine) return this.expandNode(doc, expandedIntertwine(n), what);
    if (obj && n.kind === 'group' && n.shaper) return this.expandNode(doc, expandedShaper(n), what);
    if (obj && n.kind === 'group' && isLive(n)) return liveExpanded(n).flatMap((c) => this.expandNode(doc, c, what));
    if (obj && n.kind === 'path' && n.live) return this.expandNode(doc, { ...n, live: undefined }, what);
    const baked = app ? this.bakes?.get(n.id) : undefined;
    if (baked) return [baked];
    if (app && n.kind !== 'layer' && has3d(n)) return expandAppearance(doc, n);
    if (app) { const fxd = expandFx(doc, n, (c) => this.expandNode(doc, c, what)); if (fxd) return fxd; }
    if (n.kind === 'group') return [{ ...n, children: n.children.flatMap((c) => this.expandNode(doc, c, what)) }];
    if (app && (n.kind === 'path' || n.kind === 'compound')) return expandAppearance(doc, n);
    return [n];
  }

  makeRepeat(kind: 'radial' | 'grid' | 'mirror', opts: { instances?: number; radius?: number; rows?: number; cols?: number; hs?: number; vs?: number; angle?: number } = {}, ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const t = this.targetIds(ids);
    if (!t.length) return false;
    return this.edit(`Repeat ${kind}`, (d) => {
      const nodes = t.map((id) => findNode(d, id) as VNode);
      const b = selectionBounds(d, nodes);
      const spec = kind === 'radial' ? { kind, instances: opts.instances ?? 8, radius: opts.radius ?? Math.max(b.w, b.h), cx: b.x + b.w / 2, cy: b.y + b.h / 2 + (opts.radius ?? Math.max(b.w, b.h)), start: 0, end: 360, reverse: false } as const
        : kind === 'grid' ? { kind, rows: opts.rows ?? 3, cols: opts.cols ?? 3, hs: opts.hs ?? 10, vs: opts.vs ?? 10, flipRows: false, flipCols: false } as const
        : { kind, angle: opts.angle ?? 90, cx: b.x + b.w + 10, cy: b.y + b.h / 2 } as const;
      const node: VNode = { id: newId('r'), kind: 'repeat', children: nodes, spec, opacity: 1, blend: 'normal', ap: emptyAppearance() };
      const last = t[t.length - 1];
      let out = removeNodes(d, t.filter((x) => x !== last));
      out = updateNodes(out, [last], () => node);
      return { doc: out, select: [node.id] };
    });
  }
  setRepeatSpec(patch: Record<string, number | boolean>, ids?: string[]): boolean { return this.applyToSelection('Repeat Options', (n) => (n.kind === 'repeat' ? { ...n, spec: { ...n.spec, ...patch } as typeof n.spec } : n), ids); }

  makeEnvelope(spec: import('./types').EnvelopeSpec | 'top', ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    const t = this.targetIds(ids);
    if (!t.length) return false;
    return this.edit('Envelope Distort', (d) => {
      let ts = t, s = spec;
      if (spec === 'top') {
        if (t.length < 2) return d;
        const topNode = findNode(d, t[t.length - 1]) as VNode;
        const g = geometryOf(topNode);
        if (!g) return d;
        s = { kind: 'top', shape: g.d };
        ts = t.slice(0, -1);
        d = removeNodes(d, [topNode.id]);
      }
      const nodes = ts.map((id) => findNode(d, id) as VNode);
      const frame = selectionBounds(d, nodes);
      const real = s as import('./types').EnvelopeSpec;
      const finalSpec = real.kind === 'mesh' && !real.points.length ? { ...real, points: meshGridLocal(frame, real.rows, real.cols) } : real;
      const node: VNode = { id: newId('e'), kind: 'envelope', children: nodes, spec: finalSpec, frame, opacity: 1, blend: 'normal', ap: emptyAppearance() };
      const last = ts[ts.length - 1];
      let out = removeNodes(d, ts.filter((x) => x !== last));
      out = updateNodes(out, [last], () => node);
      return { doc: out, select: [node.id] };
    });
  }
  setEnvelopeSpec(spec: import('./types').EnvelopeSpec, ids?: string[]): boolean { return this.applyToSelection('Envelope Options', (n) => (n.kind === 'envelope' ? { ...n, spec } : n), ids); }
  envelopeOf(id: string): EnvelopeNode | null {
    const d = this.doc; if (!d) return null;
    const n = findNode(d, id);
    if (n?.kind === 'envelope') return n;
    const up = ancestors(d, id).filter((a): a is EnvelopeNode => a.kind === 'envelope');
    return up[up.length - 1] ?? null;
  }
  selectedEnvelopes(): EnvelopeNode[] { const out = new Map<string, EnvelopeNode>(); for (const id of this.selectedIds()) { const e = this.envelopeOf(id); if (e) out.set(e.id, e); } return [...out.values()]; }
  setEnvelopeOptions(patch: Partial<EnvelopeOptions>, ids?: string[]): boolean {
    const t = ids && ids.length ? ids : this.selectedEnvelopes().map((e) => e.id);
    if (!t.length) return false;
    return this.edit('Envelope Options', (d) => updateNodes(d, t, (n) => (n.kind === 'envelope' ? { ...n, opts: { ...n.opts, ...patch } } : n)));
  }
  envelopeContents(on: boolean, ids?: string[]): boolean {
    const envs = (ids && ids.length ? ids.map((id) => this.envelopeOf(id)).filter((e): e is EnvelopeNode => !!e) : this.selectedEnvelopes()).map((e) => e.id);
    if (!envs.length) return false;
    return this.edit(on ? 'Edit Contents' : 'Edit Envelope', (d) => {
      const out = updateNodes(d, envs, (n) => (n.kind === 'envelope' ? { ...n, editContents: on ? true : undefined } : n));
      const sel = on ? envs.flatMap((id) => { const e = findNode(out, id); return e?.kind === 'envelope' ? e.children.filter((c) => !c.hidden && !c.locked).map((c) => c.id) : []; }) : envs;
      return { doc: out, select: sel };
    });
  }
  envelopeMesh(doc: Doc, n: EnvelopeNode): MeshSpec {
    if (n.spec.kind === 'mesh' && n.spec.points.length === (n.spec.rows + 1) * (n.spec.cols + 1)) return n.spec;
    const fr = envelopeFrame(doc, n);
    return meshFromMapper(fr, 4, 4, envelopeMapper(n, fr));
  }
  resetEnvelope(to: { kind: 'mesh'; rows: number; cols: number; keepShape?: boolean } | Extract<EnvelopeSpec, { kind: 'warp' }>, ids?: string[]): boolean {
    const t = (ids && ids.length ? ids : this.selectedEnvelopes().map((e) => e.id)).filter((id) => this.nodeById(id)?.kind === 'envelope');
    if (!t.length) return false;
    return this.edit(to.kind === 'mesh' ? 'Reset with Mesh' : 'Reset with Warp', (d) => updateNodes(d, t, (n) => {
      if (n.kind !== 'envelope') return n;
      const fr = envelopeFrame(d, n);
      if (to.kind === 'warp') return { ...n, frame: fr, spec: to };
      const rows = Math.max(1, Math.min(50, Math.round(to.rows))), cols = Math.max(1, Math.min(50, Math.round(to.cols)));
      return { ...n, frame: fr, spec: to.keepShape === false ? { kind: 'mesh', rows, cols, points: meshGridLocal(fr, rows, cols) } : meshFromMapper(fr, rows, cols, envelopeMapper(n, fr)) };
    }));
  }
  editEnvelopeMesh(id: string, name: string, fn: (s: MeshSpec) => MeshSpec | null): boolean {
    return this.edit(name, (d) => {
      const n = findNode(d, id);
      if (n?.kind !== 'envelope') return d;
      const next = fn(this.envelopeMesh(d, n));
      return next ? updateNodes(d, [id], () => ({ ...n, frame: envelopeFrame(d, n), spec: next })) : d;
    });
  }
  moveEnvelopePoint(id: string, index: number, at: Pt, handle = -1, mirror = false): boolean {
    return this.editEnvelopeMesh(id, handle >= 0 ? 'Move Envelope Handle' : 'Move Envelope Point', (s) => (index < 0 || index >= s.points.length ? null : handle >= 0 ? withMeshHandle(s, index, handle, at, mirror) : withMeshPoint(s, index, at)));
  }
  addEnvelopeMeshLine(id: string, at: Pt, tol = 8): number {
    let idx = -1;
    this.editEnvelopeMesh(id, 'Add Envelope Mesh Line', (s) => { const r = meshAddLine(s, at, tol); if (!r) return null; idx = r.index; return r.spec; });
    return idx;
  }
  removeEnvelopeMeshLines(id: string, index: number): boolean { return this.editEnvelopeMesh(id, 'Delete Envelope Mesh Point', (s) => { const r = meshRemoveLines(s, index); return r === s ? null : r; }); }

  private frameCache = new WeakMap<VNode, { a: number; r: Rect; s: Engine['shown'] }>();
  /** The box around the selection, turned with it: its rectangle in its own axes, `to` those axes from the document and `from` them. */
  selectionFrame(ids?: string[]): { angle: number; local: Rect; corners: Pt[]; to: Mat; from: Mat } | null {
    const p = this.current; if (!p) return null;
    const nodes = (ids ?? topObjects(p.doc, p.selection)).map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n);
    if (!nodes.length) return null;
    const a = nodes[0].bbox ?? 0;
    if (!a || !nodes.every((n) => Math.abs((n.bbox ?? 0) - a) < 0.01)) { const b = selectionBounds(p.doc, nodes, false); return isEmptyRect(b) ? null : { angle: 0, local: b, corners: rectCorners(b), to: translate(0, 0), from: translate(0, 0) }; }
    const s = this.shown, back = rotateAbout(-a, 0, 0), to = s ? mul(back, s.to) : back;
    let r = emptyRect();
    for (const n of nodes) {
      let c = this.frameCache.get(n);
      if (!c || c.a !== a || c.s !== s) { c = { a, r: geomBounds(p.doc, transformNode(n, to)), s }; this.frameCache.set(n, c); }
      r = unionRect(r, c.r);
    }
    if (isEmptyRect(r)) return null;
    const L = rotateAbout(a, 0, 0), from = s ? mul(s.from, L) : L;
    return { angle: a, local: r, corners: rectCorners(r).map((q) => apply(from, q.x, q.y)), to, from };
  }
  resetBoundingBox(ids?: string[]): boolean {
    const t = this.targetIds(ids).filter((id) => this.nodeById(id)?.bbox !== undefined);
    if (!t.length) return false;
    return this.edit('Reset Bounding Box', (d) => updateNodes(d, t, (n) => ({ ...n, bbox: undefined })));
  }
  distortTargets(doc: Doc, ids: string[], from: Pt[], to: Pt[], envIds: Map<string, string>): { doc: Doc; select: string[] } {
    const nodes = ids.map((id) => findNode(doc, id)).filter((n): n is VNode => !!n);
    const out = quadDistort(doc, nodes, from, to, (id) => { let e = envIds.get(id); if (!e) { e = newId('e'); envIds.set(id, e); } return e; });
    let d = doc;
    nodes.forEach((n, i) => { d = updateNodes(d, [n.id], () => out[i]); });
    return { doc: d, select: out.map((n) => n.id) };
  }
  distort(to: Pt[], ids?: string[], name = 'Free Distort'): boolean {
    const t = this.targetIds(ids), fr = this.selectionFrame(t);
    if (!t.length || !fr || to.length !== 4) return false;
    return this.edit(name, (d) => this.distortTargets(d, t, fr.corners, to, new Map()));
  }
  puppetWarp(pins: Array<{ from: Pt; to: Pt; rotate?: number }>, opts: { expand?: number } = {}, ids?: string[]): boolean {
    const t = this.targetIds(ids);
    if (!t.length || !pins.length) return false;
    return this.edit('Pin Warp', (d) => {
      const rest = t.map((id) => findNode(d, id)).filter((n): n is VNode => !!n && !n.locked);
      const mesh = rest.length ? puppetMesh(d, rest, opts.expand ?? 3) : null;
      if (!mesh) return d;
      const solver = new PuppetSolver(mesh, pins.map((p) => ({ at: p.from, rot: p.rotate !== undefined })));
      const def = solver.solve(pins.map((p) => ({ to: p.to, angle: (-(p.rotate ?? 0) * Math.PI) / 180 })));
      return puppetApply(d, rest, mesh, def, new Map());
    });
  }
  addDimension(spec: Partial<DimensionSpec> & Pick<DimensionSpec, 'type' | 'pts'>, select = true): string | null {
    const d = this.doc;
    if (!d) return null;
    const s = dimensionSpec({ ...(this.options.dim ?? {}), ...spec });
    return this.addNodes(s.type === 'linear' ? 'Linear Dimension' : s.type === 'angular' ? 'Angular Dimension' : 'Radial Dimension', [dimensionNode(s, d.units)], { select })[0] ?? null;
  }
  dimensionIds(ids?: string[]): string[] { return this.targetIds(ids).filter((id) => { const n = this.nodeById(id); return n?.kind === 'group' && !!n.dim; }); }
  setDimension(patch: Partial<DimensionSpec>, ids?: string[], name = 'Dimension Settings'): boolean {
    const t = this.dimensionIds(ids);
    if (!t.length) return false;
    return this.edit(name, (d) => updateNodes(d, t, (n) => (n.kind === 'group' && n.dim ? { ...n, dim: { ...n.dim, ...patch } } : n)));
  }

  perspGrid(): PerspGrid | null { const d = this.doc; return d ? gridOf(d) : null; }
  get perspView(): PerspView { return this.current?.persp ?? DEFAULT_PERSP_VIEW; }
  setPerspView(patch: Partial<PerspView>): void {
    const p = this.current;
    if (!p) return;
    const next = { ...p.persp, ...patch };
    if (next.show === p.persp.show && next.lock === p.persp.lock && next.snap === p.persp.snap && next.plane === p.persp.plane) return;
    p.persp = next;
    this.emit('options', null); this.emit('overlay', null);
  }
  get perspActive(): { grid: PerspGrid; plane: PerspPlane; off: number } | null {
    const d = this.doc, v = this.perspView;
    if (!d || !v.show || v.plane === 'none') return null;
    const g = gridOf(d);
    return { grid: g, plane: v.plane, off: g.off[v.plane] };
  }
  setPerspGrid(next: PerspGrid, name = 'Define Perspective Grid'): boolean { return this.edit(name, (d) => reprojectDoc(d, sanitizeGrid(next))); }
  perspPreset(type: 1 | 2 | 3 | PerspGrid): boolean {
    const d = this.doc;
    if (!d) return false;
    const g = typeof type === 'number' ? presetGrid(d, type) : type, cur = d.persp;
    const ok = this.setPerspGrid(cur && typeof type === 'number' ? { ...g, colors: cur.colors, opacity: cur.opacity } : g, typeof type === 'number' ? `${type} Point Perspective` : 'Perspective Grid Preset');
    this.setPerspView({ show: true });
    return ok;
  }
  attachToPlane(ids?: string[], plane?: PerspPlane): string[] {
    const t = this.targetIds(ids), pl = plane ?? (this.perspView.plane === 'none' ? null : this.perspView.plane);
    if (!t.length || !pl) return [];
    let out: string[] = [];
    this.edit('Attach to Active Plane', (d) => {
      const g = gridOf(d), to = { plane: pl, off: g.off[pl] }, map = new Map<string, VNode>();
      for (const id of t) { const n = findNode(d, id); if (n) map.set(id, attachKeep(d, n, g, to)); }
      out = t.map((id) => map.get(id)?.id ?? id);
      return { doc: updateNodes({ ...d, persp: g }, map.keys(), (n) => map.get(n.id) ?? n), select: out };
    });
    return out;
  }
  placeOnPlane(ids: string[] | undefined, plane: PerspPlane, opts: { x?: number; y?: number; scale?: number; off?: number; copy?: boolean } = {}): string[] {
    const t = this.targetIds(ids);
    if (!t.length) return [];
    let out: string[] = [];
    this.edit(opts.copy ? 'Duplicate into Perspective' : 'Bring into Perspective', (d0) => {
      let d = d0, src = t;
      if (opts.copy) { const r = duplicateNodes(d, t); d = r.doc; src = r.ids; }
      const g = gridOf(d), off = opts.off ?? g.off[plane], nodes = src.map((id) => findNode(d, id)).filter((n): n is VNode => !!n && n.kind !== 'layer');
      if (!nodes.length) return d;
      let b = emptyRect();
      for (const n of nodes) b = unionRect(b, geomBounds(d, n));
      const c = { x: b.x + b.w / 2, y: b.y + b.h / 2 }, here = planeAt(g, plane, off, c), r = planeLocalRect(g, plane);
      const at = { x: opts.x ?? here?.x ?? r.x + r.w / 2, y: opts.y ?? here?.y ?? r.y + r.h / 2 };
      const m = placeMatrix(d, nodes, at, opts.scale ?? 1), map = new Map<string, VNode>();
      for (const n of nodes) map.set(n.id, attachPlace(d, n, g, { plane, off }, m));
      out = nodes.map((n) => map.get(n.id)?.id ?? n.id);
      return { doc: updateNodes({ ...d, persp: g }, map.keys(), (n) => map.get(n.id) ?? n), select: out };
    });
    return out;
  }
  perspMoveDoc(doc: Doc, ids: string[], plane: PerspPlane, delta: PlaneDelta): Doc {
    const g = gridOf(doc), w = planeDeltaWorld(g, plane, delta);
    return updateNodes(doc, ids, (n) => mapLeaves(n, (leaf) => moveLeaf(doc, leaf, g, w)));
  }
  perspScaleDoc(doc: Doc, ids: string[], plane: PerspPlane, S: Mat): Doc {
    const g = gridOf(doc);
    return updateNodes(doc, ids, (n) => mapLeaves(n, (leaf) => scaleLeaf(doc, leaf, g, plane, S)));
  }
  perspTargets(ids?: string[]): string[] { const d = this.doc; return d ? this.targetIds(ids).filter((id) => { const n = findNode(d, id); return !!n && perspLeaves(n).length > 0; }) : []; }
  perspMove(delta: PlaneDelta, opts: { ids?: string[]; plane?: PerspPlane; copy?: boolean } = {}): string[] {
    const t = this.perspTargets(opts.ids);
    if (!t.length) return [];
    let out: string[] = [];
    this.edit(opts.copy ? 'Duplicate in Perspective' : 'Move in Perspective', (d0) => {
      let d = d0, src = t;
      if (opts.copy) { const r = duplicateNodes(d, t); d = r.doc; src = r.ids; }
      const first = perspLeaves(findNode(d, src[0]) as VNode)[0];
      out = src;
      return { doc: this.perspMoveDoc(d, src, opts.plane ?? first?.persp?.plane ?? 'right', delta), select: src };
    });
    return out;
  }
  perspScale(sx: number, sy: number, opts: { ids?: string[]; about?: Pt } = {}): boolean {
    const t = this.perspTargets(opts.ids), d = this.doc;
    if (!t.length || !d) return false;
    const leaves = t.flatMap((id) => perspLeaves(findNode(d, id) as VNode)), plane = leaves[0]?.persp?.plane;
    if (!plane) return false;
    let b = emptyRect();
    for (const l of leaves) if (l.persp?.plane === plane) b = unionRect(b, leafPlaneBounds(d, l));
    if (isEmptyRect(b)) return false;
    const c = opts.about ?? { x: b.x + b.w / 2, y: b.y + b.h / 2 };
    return this.edit('Scale in Perspective', (doc) => this.perspScaleDoc(doc, t, plane, scaleAbout(sx, sy, c.x, c.y)));
  }
  releasePerspective(ids?: string[]): boolean {
    const t = this.perspTargets(ids);
    if (!t.length) return false;
    return this.edit('Release with Perspective', (d) => updateNodes(d, t, (n) => releaseNode(n)));
  }
  movePlaneToObject(ids?: string[]): boolean {
    const d = this.doc, t = this.perspTargets(ids);
    const leaf = d && t.length ? perspLeaves(findNode(d, t[0]) as VNode)[0] : null, a = leaf?.persp;
    if (!d || !a) return false;
    const g = gridOf(d);
    const ok = this.edit('Move Plane to Match Object', (doc) => ({ ...doc, persp: { ...gridOf(doc), off: { ...g.off, [a.plane]: a.off } } }));
    this.setPerspView({ plane: a.plane, show: true });
    return ok;
  }
  perspTextOf(id?: string): { env: string; text: string } | null {
    const d = this.doc;
    if (!d) return null;
    const ids = id ? [id] : this.selectedIds();
    for (const x of ids) {
      const env = this.envelopeOf(x) ?? (() => { const n = findNode(d, x); return n?.kind === 'envelope' ? n : null; })();
      if (env?.persp) { const t = env.children.find((c) => c.kind === 'text'); if (t) return { env: env.id, text: t.id }; }
    }
    return null;
  }
  perspEditText(id?: string): string | null {
    const r = this.perspTextOf(id);
    if (!r) return null;
    this.select([r.text]);
    return r.text;
  }

  addGraph(type: GraphType, r: Rect, data?: GraphData, patch: Partial<GraphSpec> = {}, select = true): string | null {
    const d = this.doc;
    if (!d) return null;
    const s = graphSpec(type, r.w, r.h, [1, 0, 0, 1, r.x, r.y], data ? cleanData(data) : undefined, { ...(this.options.graph ?? {}), ...patch });
    return this.addNodes(`${GRAPH_TYPES.find((t) => t[0] === type)?.[1] ?? 'Column'} Graph`, [graphNode(d, s)], { select })[0] ?? null;
  }
  graphOf(id: string): string | null {
    const p = this.current;
    if (!p) return null;
    const n = findNode(p.doc, id);
    if (n?.kind === 'group' && n.graph) return n.id;
    for (const a of ancestors(p.doc, id).reverse()) if (a.kind === 'group' && a.graph) return a.id;
    return null;
  }
  graphTargets(ids?: string[]): string[] {
    const p = this.current;
    if (!p) return [];
    const src = ids && ids.length ? ids : [...p.selection];
    return [...new Set(src.map((id) => this.graphOf(id)).filter((x): x is string => !!x))];
  }
  graphSeriesSelected(): { graph: string; series: number[] } | null {
    const p = this.current;
    if (!p) return null;
    const g = this.graphTargets()[0];
    if (!g) return null;
    const out = new Set<number>();
    for (const id of p.selection) {
      if (id === g || this.graphOf(id) !== g) continue;
      const chain = [findNode(p.doc, id), ...ancestors(p.doc, id)].filter((n): n is VNode => !!n);
      for (const n of chain) { const k = seriesOfPart(n.part); if (k !== null) { out.add(k); break; } }
    }
    return { graph: g, series: [...out].sort((a, b) => a - b) };
  }
  setGraph(patch: Partial<GraphSpec>, ids?: string[], name = 'Graph Type'): boolean {
    const t = this.graphTargets(ids);
    if (!t.length) return false;
    const txt: { font?: string; style?: string; size?: number } = {};
    if (patch.font !== undefined) txt.font = patch.font;
    if (patch.style !== undefined) txt.style = patch.style;
    if (patch.size !== undefined) txt.size = patch.size;
    return this.edit(name, (d) => updateNodes(d, t, (n) => {
      if (n.kind !== 'group' || !n.graph) return n;
      const next: GraphSpec = { ...n.graph, ...patch, ...(patch.data ? { data: cleanData(patch.data) } : {}) };
      const kids = Object.keys(txt).length ? n.children.map((c) => restyleText(c, txt)) : n.children;
      return { ...n, graph: next, children: kids, ...(patch.type && patch.type !== n.graph.type && /^(Column|Stacked Column|Bar|Stacked Bar|Line|Area|Scatter|Pie|Radar) Graph$/.test(n.name ?? '') ? { name: `${GRAPH_TYPES.find((x) => x[0] === patch.type)?.[1]} Graph` } : {}) };
    }));
  }
  setGraphData(data: GraphData, ids?: string[]): boolean { return this.setGraph({ data }, ids, 'Graph Data'); }
  setGraphSeries(series: number[], patch: { type?: GraphSeriesType | null; column?: GraphColumnDesign | null; marker?: string | null }, ids?: string[]): boolean {
    const t = this.graphTargets(ids);
    if (!t.length || !series.length) return false;
    const put = <V,>(rec: Record<string, V> | undefined, v: V | null | undefined): Record<string, V> | undefined => { if (v === undefined) return rec; const o = { ...(rec ?? {}) }; for (const k of series) { if (v === null) delete o[k]; else o[k] = v; } return Object.keys(o).length ? o : undefined; };
    return this.edit(patch.type !== undefined ? 'Graph Type' : patch.column !== undefined ? 'Graph Column' : 'Graph Marker', (d) => updateNodes(d, t, (n) => (n.kind === 'group' && n.graph ? { ...n, graph: { ...n.graph, seriesTypes: put(n.graph.seriesTypes, patch.type), columns: put(n.graph.columns, patch.column), markers: put(n.graph.markers, patch.marker) } } : n)));
  }
  addGraphDesign(name: string, ids?: string[]): string | null {
    const p = this.current;
    if (!p) return null;
    const t = this.targetIds(ids).filter((id) => !this.graphOf(id));
    if (!t.length) return null;
    const nodes = inDocOrder(p.doc, new Set(t)).map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n);
    const art: VNode = nodes.length === 1 ? cloneNode(nodes[0]) : { id: newId('g'), kind: 'group', clip: false, children: nodes.map((n) => cloneNode(n)), opacity: 1, blend: 'normal', ap: emptyAppearance() };
    const id = newId('gd');
    return this.edit('New Design', (d) => ({ ...d, graphDesigns: [...(d.graphDesigns ?? []), { id, name: name || freeName((n) => vf('Design {n}', { n }), (d.graphDesigns?.length ?? 0) + 1, (d.graphDesigns ?? []).map((x) => x.name)), art }] })) ? id : null;
  }
  renameGraphDesign(id: string, name: string): boolean { return this.edit('Rename Design', (d) => ({ ...d, graphDesigns: (d.graphDesigns ?? []).map((x) => (x.id === id ? { ...x, name } : x)) })); }
  deleteGraphDesign(id: string): boolean {
    return this.edit('Delete Design', (d) => {
      let out: Doc = { ...d, graphDesigns: (d.graphDesigns ?? []).filter((x) => x.id !== id) };
      const fix: string[] = [];
      walk(out.layers, (n) => { if (n.kind === 'group' && n.graph) { if (Object.values(n.graph.columns ?? {}).some((c) => c.design === id) || Object.values(n.graph.markers ?? {}).includes(id)) fix.push(n.id); return false; } });
      const strip = <V,>(r: Record<string, V> | undefined, used: (v: V) => boolean): Record<string, V> | undefined => { const o = Object.fromEntries(Object.entries(r ?? {}).filter(([, v]) => !used(v))); return Object.keys(o).length ? o : undefined; };
      out = updateNodes(out, fix, (n) => (n.kind === 'group' && n.graph ? { ...n, graph: { ...n.graph, columns: strip(n.graph.columns, (c) => c.design === id), markers: strip(n.graph.markers, (m) => m === id) } } : n));
      return out;
    });
  }
  pasteGraphDesign(id: string): string[] {
    const des = this.doc?.graphDesigns?.find((x) => x.id === id), v = this.current?.viewport;
    if (!des || !v) return [];
    const n = cloneNode(des.art), b = this.boundsOf(n), c = v.toDoc(v.centerX, v.height / 2);
    return this.addNodes('Paste Design', [transformNode(n, translate(c.x - b.x - b.w / 2, c.y - b.y - b.h / 2))]);
  }

  setVariables(fn: (vars: Variable[], d: Doc) => Variable[], name = 'Variables'): boolean { return this.edit(name, (d) => { const next = fn(d.variables ?? [], d); return next === d.variables ? d : { ...d, variables: next }; }); }
  makeVariable(kind: VariableKind, nodeId?: string | null, name?: string): string | null {
    const p = this.current;
    if (!p) return null;
    const n = nodeId ? findNode(p.doc, nodeId) : null;
    if (nodeId && !kindFits(kind, n)) return null;
    const id = newId('var'), base = { text: 'Text', image: 'Image', visibility: 'Visibility', graph: 'Graph' }[kind];
    const ok = this.edit('New Variable', (d) => ({ ...d, variables: [...(d.variables ?? []).map((v) => (n && v.node === n.id && v.kind === kind ? { ...v, node: null } : v)), { id, name: name?.trim() || uniqueName(d, base), kind, node: n ? n.id : null }] }));
    return ok ? id : null;
  }
  bindVariable(varId: string, nodeId: string | null): boolean {
    const p = this.current, v = p?.doc.variables?.find((x) => x.id === varId);
    if (!p || !v) return false;
    const n = nodeId ? findNode(p.doc, nodeId) : null;
    if (nodeId && !kindFits(v.kind, n)) return false;
    return this.setVariables((vars) => vars.map((x) => (x.id === varId ? { ...x, node: n ? n.id : null } : n && x.node === n.id && x.kind === v.kind ? { ...x, node: null } : x)), nodeId ? 'Bind Variable' : 'Unbind Variable');
  }
  renameVariable(varId: string, name: string): boolean { const nm = name.trim(); return !!nm && this.setVariables((vars) => (vars.some((x) => x.name === nm && x.id !== varId) ? vars : vars.map((x) => (x.id === varId ? { ...x, name: nm } : x))), 'Rename Variable'); }
  deleteVariable(varId: string): boolean { return this.edit('Delete Variable', (d) => ({ ...d, variables: (d.variables ?? []).filter((x) => x.id !== varId), dataSets: (d.dataSets ?? []).map((s) => { const values = { ...s.values }; delete values[varId]; return { ...s, values }; }) })); }
  captureDataSet(name?: string): number {
    const p = this.current;
    if (!p || !(p.doc.variables ?? []).length) return -1;
    const n = (p.doc.dataSets ?? []).length;
    return this.edit('Capture Data Set', (d) => ({ ...d, dataSets: [...(d.dataSets ?? []), { id: newId('ds'), name: name?.trim() || freeName((k) => vf('Data Set {n}', { n: k }), n + 1, (d.dataSets ?? []).map((x) => x.name)), values: captureValues(d) }], dataSet: n })) ? n : -1;
  }
  updateDataSet(index?: number): boolean {
    const p = this.current, i = index ?? p?.doc.dataSet ?? -1;
    if (!p || !p.doc.dataSets?.[i]) return false;
    return this.edit('Update Data Set', (d) => ({ ...d, dataSets: (d.dataSets ?? []).map((s, k) => (k === i ? { ...s, values: { ...s.values, ...captureValues(d) } } : s)) }));
  }
  renameDataSet(index: number, name: string): boolean { return !!name.trim() && this.edit('Rename Data Set', (d) => ({ ...d, dataSets: (d.dataSets ?? []).map((s, k) => (k === index ? { ...s, name: name.trim() } : s)) })); }
  deleteDataSet(index: number): boolean {
    return this.edit('Delete Data Set', (d) => { const sets = (d.dataSets ?? []).filter((_, k) => k !== index); const cur = d.dataSet ?? -1; return { ...d, dataSets: sets, dataSet: !sets.length ? undefined : cur > index ? cur - 1 : Math.min(cur, sets.length - 1) }; });
  }
  addDataSets(vars: Variable[], sets: DataSet[], name = 'Import Data Sets'): boolean {
    if (!sets.length) return false;
    return this.edit(name, (d) => ({ ...d, variables: vars, dataSets: [...(d.dataSets ?? []), ...sets] }));
  }
  applyDataSet(index: number, images: Record<string, ResolvedImage> = {}): boolean {
    const p = this.current;
    if (!p || !p.doc.dataSets?.[index]) return false;
    return this.edit(`Data Set: ${p.doc.dataSets[index].name}`, (d) => applyDataSetDoc(d, index, images));
  }

  get historyLimit(): number { return History.limit; }
  setHistoryLimit(n: number): void {
    History.limit = Math.max(5, Math.min(1000, Math.round(n)));
    for (const p of this.projects) p.history.trim();
    this.emit('history', null);
  }
  newDocumentFromState(index?: number): Project | null {
    const p = this.current;
    if (!p) return null;
    const st = p.history.stateAt(index ?? p.history.steps().current);
    if (!st) return null;
    const q = this.addProject(st.doc, clip(`${p.name} ${st.name}`, 80));
    for (const [k, b] of p.assets) q.assets.set(k, b);
    q.history.markUnsaved();
    this.emit('projects', null);
    return q;
  }

  expandGradients(mode: 'objects' | 'mesh', count: number, ids?: string[]): boolean {
    return this.run('Expand Gradient', (d, t) => expandGradients(d, t, mode, count), ids);
  }
  createMesh(rows: number, cols: number, highlight: 'flat' | 'center' | 'edge' = 'flat', ids?: string[]): boolean {
    return this.run('Create Gradient Mesh', (d, t) => {
      const res: string[] = [];
      let out = d;
      for (const id of t) {
        const n = findNode(out, id);
        const g = n ? geometryOf(n) : null;
        if (!n || !g) continue;
        const f = firstFill(n.ap);
        const p0 = f ? resolvePaint(d, f.paint) : solid(WHITE);
        const color = p0.type === 'color' ? p0.color : WHITE;
        const m: VNode = { id: newId('m'), kind: 'mesh', ...buildMesh(g.d, rows, cols, color, highlight), opacity: n.opacity, blend: n.blend, ap: emptyAppearance() };
        out = updateNodes(out, [id], () => m);
        res.push(m.id);
      }
      return { doc: out, ids: res };
    }, ids);
  }

  makePattern(name: string, ids?: string[], type: 'grid' | 'brick_row' | 'brick_col' | 'hex_col' | 'hex_row' = 'grid', hs = 0, vs = 0): string {
    const p = this.current; if (!p) return '';
    const t = this.targetIds(ids);
    const nodes = t.map((id) => findNode(p.doc, id) as VNode).filter(Boolean);
    if (!nodes.length) return '';
    const b = selectionBounds(p.doc, nodes);
    const art: VNode = { id: newId('g'), kind: 'group', clip: false, children: nodes.map((n) => cloneNode(n)), opacity: 1, blend: 'normal', ap: emptyAppearance() };
    const id = newId('pt');
    this.edit('Make Pattern', (d) => ({ ...d, patterns: [...d.patterns, { id, name, tile: b, art, type, hs, vs }], swatches: [...d.swatches, { id: newId('s'), name, paint: { type: 'pattern', pattern: id, xf: [1, 0, 0, 1, 0, 0] }, global: false, spot: false }] }));
    return id;
  }

  addPatternSwatches(list: Array<{ name: string; tile: Rect; art: VNode; type?: PatternDef['type']; hs?: number; vs?: number }>, fillIds: string[] = [], step = 'AI Patterns'): string[] {
    if (!this.current || !list.length) return [];
    const defs: PatternDef[] = list.map((x) => ({ id: newId('pt'), name: x.name, tile: { ...x.tile }, art: cloneNode(x.art), type: x.type ?? 'grid', hs: x.hs ?? 0, vs: x.vs ?? 0 }));
    const sw = defs.map((def) => ({ id: newId('s'), name: def.name, paint: { type: 'pattern' as const, pattern: def.id, xf: [1, 0, 0, 1, 0, 0] as Mat }, global: false, spot: false }));
    const paint: Paint = sw[0].paint;
    const ok = this.edit(step, (d) => {
      const doc = { ...d, patterns: [...d.patterns, ...defs], swatches: [...d.swatches, ...sw] };
      return fillIds.length ? updateNodes(doc, fillIds, (n) => (n.kind === 'layer' ? n : { ...n, ap: withFirstFill(n.ap, paint) })) : doc;
    });
    return ok ? defs.map((x) => x.id) : [];
  }

  replaceWithClip(id: string, art: VNode[], name: string, step: string): string | null {
    const p = this.current, n = p ? findNode(p.doc, id) : null;
    if (!p || !n || n.kind === 'layer' || !art.length) return null;
    const g: VNode = { id: newId('g'), kind: 'group', name, clip: true, children: [...art.map((a) => cloneNode(a)), n], opacity: 1, blend: 'normal', ap: emptyAppearance() };
    return this.edit(step, (d) => (findNode(d, id) ? { doc: updateNodes(d, [id], () => g), select: [g.id] } : d)) ? g.id : null;
  }

  replaceWithText(ids: string[], node: TextNode, keep: boolean, step = 'Font Match'): string | null {
    const p = this.current;
    if (!p || !ids.length) return null;
    const order = inDocOrder(p.doc, ids), last = order[order.length - 1], at = last ? pathOf(p.doc, last) : null;
    if (!at) return null;
    const t = { ...node, id: newId('t') };
    return this.edit(step, (d) => {
      let out = insertInto(d, at.slice(0, -1), at[at.length - 1] + 1, [t]);
      if (!keep) out = removeNodes(out, order);
      return { doc: out, select: [t.id] };
    }) ? t.id : null;
  }

  get patternSession(): PatternSession | null { return this.current?.patternEdit ?? null; }
  patternGeometry(): PatternGeometry | null {
    const p = this.current, s = p?.patternEdit, g = s && p ? findNode(p.doc, s.group) : null;
    if (!p || !s || !g) return null;
    const b = selectionBounds(p.doc, [g]);
    return isEmptyRect(b) ? null : sessionGeometry(s, b);
  }
  enterPatternEdit(patternId?: string | null, ids?: string[]): boolean {
    const p = this.current; if (!p) return false;
    if (p.patternEdit) this.exitPatternEdit(true);
    const def = patternId ? p.doc.patterns.find((x) => x.id === patternId || x.name === patternId) ?? null : null;
    if (patternId && !def) { this.notice(vf('No pattern named {id}.', { id: patternId })); return false; }
    const kids = def ? artChildren(def.art).map((n) => cloneNode(n)) : this.targetIds(ids).map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n && n.kind !== 'layer').map((n) => cloneNode(n));
    if (!kids.length) { this.notice('Select the artwork for the pattern first.'); return false; }
    const g: VNode = { id: newId('g'), kind: 'group', name: 'Pattern Tile', clip: false, children: kids, opacity: 1, blend: 'normal', ap: emptyAppearance() };
    const mark = p.history.mark(), start = p.history.current, before = [...p.selection];
    const ok = this.edit(def ? 'Edit Pattern' : 'Make Pattern', (d) => { const at = this.insertionPoint(d, p, { layer: p.activeLayer }); return { doc: insertInto(d, at.parent, at.index, [g]), select: [] }; });
    if (!ok) return false;
    const b = selectionBounds(p.doc, [g]), fit = !def || (Math.abs(def.tile.w - b.w) < 0.01 && Math.abs(def.tile.h - b.h) < 0.01);
    p.patternEdit = {
      pattern: def?.id ?? null, group: g.id, name: def?.name ?? freeName((n) => vf('New Pattern {n}', { n }), p.doc.patterns.length + 1, p.doc.patterns.map((x) => x.name)), type: def?.type ?? 'grid',
      hs: fit ? def?.hs ?? 0 : 0, vs: fit ? def?.vs ?? 0 : 0, brick: def?.brick ?? 0.5, overlap: def?.overlap ?? ['left', 'top'],
      fit, w: def?.tile.w ?? b.w, h: def?.tile.h ?? b.h, copies: 3, dim: 0.7, edge: true, mark, start, before,
    };
    p.isolation = g.id;
    this.emit('selection', null); this.emit('render', null); this.emit('overlay', null); this.emit('options', null);
    return true;
  }
  setPatternSession(patch: Partial<Omit<PatternSession, 'pattern' | 'group' | 'mark' | 'start' | 'before'>>): void {
    const p = this.current; if (!p?.patternEdit) return;
    p.patternEdit = { ...p.patternEdit, ...patch };
    this.emit('render', null); this.emit('overlay', null); this.emit('options', null);
  }
  exitPatternEdit(save: boolean, copy = false): string | null {
    const p = this.current, s = p?.patternEdit;
    if (!p || !s) return null;
    const g = findNode(p.doc, s.group), geo = this.patternGeometry();
    p.patternEdit = null;
    p.isolation = null;
    if (!save || !g || !geo || g.kind !== 'group' || !g.children.length) {
      const st = p.history.rewind(s.mark, s.start);
      if (st) this.restore(p, st.doc, s.before); else this.refresh();
      this.emit('history', null);
      return null;
    }
    const id = s.pattern && !copy ? s.pattern : newId('pt'), name = copy && s.pattern ? vf('{name} copy', { name: s.name }) : s.name;
    const def: PatternDef = { id, name, art: { ...cloneNode(g), name: undefined }, tile: geo.tile, type: geo.type, hs: geo.hs, vs: geo.vs, brick: s.brick, overlap: s.overlap };
    this.edit(s.pattern && !copy ? 'Edit Pattern' : 'Make Pattern', (d) => {
      const out = removeNodes(d, [s.group]), exists = out.patterns.some((x) => x.id === id);
      const patterns = exists ? out.patterns.map((x) => (x.id === id ? def : x)) : [...out.patterns, def];
      const swatches = exists ? out.swatches.map((w) => (w.paint.type === 'pattern' && w.paint.pattern === id ? { ...w, name } : w)) : [...out.swatches, { id: newId('s'), name, paint: { type: 'pattern' as const, pattern: id, xf: [1, 0, 0, 1, 0, 0] as Mat }, global: false, spot: false }];
      return { doc: { ...out, patterns, swatches }, select: s.before };
    });
    if (p.history.squash(s.mark)) this.emit('history', null);
    return id;
  }
  get exportAssets(): ExportAsset[] { return this.doc?.exportAssets ?? []; }
  addExportAssets(single = false, ids?: string[]): string[] {
    const p = this.current; if (!p) return [];
    const t = topObjects(p.doc, this.targetIds(ids)).filter((id) => { const n = findNode(p.doc, id); return !!n && n.kind !== 'layer'; });
    if (!t.length) { this.notice('Select the art to collect as assets.'); return []; }
    const have = new Set((p.doc.exportAssets ?? []).map((a) => a.name));
    let k = 0;
    const next = (want?: string): string => { let name = want && !have.has(want) ? want : ''; while (!name) { k += 1; const c = vf('Asset {n}', { n: k }); if (!have.has(c)) name = c; } have.add(name); return name; };
    const made: ExportAsset[] = single ? [{ id: newId('ea'), name: next(), ids: t }] : t.map((id) => ({ id: newId('ea'), name: next(findNode(p.doc, id)?.name), ids: [id] }));
    this.edit('Add to Asset Export', (d) => ({ ...d, exportAssets: [...(d.exportAssets ?? []), ...made] }));
    return made.map((a) => a.id);
  }
  renameExportAsset(id: string, name: string): boolean {
    const v = name.trim();
    return !!v && this.edit('Rename Asset', (d) => ({ ...d, exportAssets: (d.exportAssets ?? []).map((a) => (a.id === id ? { ...a, name: v } : a)) }));
  }
  setExportAssetItems(ids: string[], items: ExportAssetItem[]): boolean {
    const set = new Set(ids);
    if (!set.size || !this.exportAssets.some((a) => set.has(a.id))) return false;
    return this.edit('Asset Export Settings', (d) => ({ ...d, exportAssets: (d.exportAssets ?? []).map((a) => (set.has(a.id) ? { ...a, items: items.map((i) => ({ ...i })) } : a)) }));
  }
  removeExportAssets(ids: string[]): boolean {
    const drop = new Set(ids);
    return this.edit('Remove from Asset Export', (d) => ({ ...d, exportAssets: (d.exportAssets ?? []).filter((a) => !drop.has(a.id)) }));
  }
  setPatternOptions(id: string, o: { name?: string; type?: PatternDef['type']; hs?: number; vs?: number; brick?: number; overlap?: PatternDef['overlap']; width?: number; height?: number }): boolean {
    const def = this.doc?.patterns.find((x) => x.id === id || x.name === id);
    if (!def) { this.notice(vf('No pattern named {id}.', { id })); return false; }
    const b = this.doc ? selectionBounds(this.doc, [def.art]) : def.tile, cx = b.x + b.w / 2, cy = b.y + b.h / 2;
    const w = o.width && o.width > 0 ? o.width : def.tile.w, h = o.height && o.height > 0 ? o.height : def.tile.h;
    const tile = o.width || o.height ? { x: cx - w / 2, y: cy - h / 2, w, h } : def.tile;
    const next: PatternDef = { ...def, name: o.name ?? def.name, type: o.type ?? def.type, hs: o.hs ?? def.hs, vs: o.vs ?? def.vs, brick: o.brick ?? def.brick, overlap: o.overlap ?? def.overlap, tile };
    return this.edit('Pattern Options', (d) => ({ ...d, patterns: d.patterns.map((x) => (x.id === def.id ? next : x)), swatches: o.name ? d.swatches.map((sw) => (sw.paint.type === 'pattern' && sw.paint.pattern === def.id ? { ...sw, name: o.name as string } : sw)) : d.swatches }));
  }

  /** The brush New Brush would make with these options, its artwork taken from the selection; null, with a notice, where the kind needs artwork and none is selected. */
  brushFrom(kind: BrushKind['type'], o: Record<string, number | string | boolean> = {}, ids?: string[]): BrushKind | null {
    const p = this.current; if (!p) return null;
    const num = (k: string, d: number): number => (typeof o[k] === 'number' && Number.isFinite(o[k]) ? o[k] as number : d);
    let brush: BrushKind;
    if (kind === 'calligraphic') brush = { type: 'calligraphic', angle: num('angle', 0), roundness: Math.max(1, Math.min(100, num('roundness', 100))), size: Math.max(0.1, num('size', 3)) };
    else if (kind === 'bristle') brush = bristleKind(o);
    else {
      const nodes = this.targetIds(ids).map((id) => findNode(p.doc, id)).filter((n): n is VNode => !!n);
      const bare = (n: VNode): VNode[] => (n.hidden ? [] : n.kind === 'group' ? n.children.flatMap(bare) : expandAppearance(p.doc, n).flatMap((x) => (x.kind === 'group' ? x.children.flatMap(bare) : [x])));
      // a brush stroke counts as the shape it draws
      const flat = (n: VNode): VNode[] => (n.hidden || ('guide' in n && n.guide) ? [] : n.kind === 'group' || n.kind === 'layer' ? n.children.flatMap(flat) : bare(lowerNode(n, p.doc)));
      const parts = nodes.flatMap(flat).filter((n) => n.kind === 'path' || n.kind === 'compound');
      if (!parts.length) { this.notice('Select the artwork for the brush first: filled or stroked paths.'); return null; }
      const b = selectionBounds(p.doc, parts);
      const art: VNode = { id: newId('b'), kind: 'group', clip: false, opacity: 1, blend: 'normal', ap: emptyAppearance(), children: parts.map((n) => transformNode(cloneNode(n), translate(-b.x, -b.y))) };
      brush = kind === 'scatter' ? { type: 'scatter', art, size: num('size', 100), spacing: num('spacing', 100), scatter: num('scatter', 0), rotation: num('rotation', 0), relative: o.relative === true }
        : kind === 'art' ? { type: 'art', art, stretch: o.stretch !== false, flip: o.flip === true, width: num('width', 100), ...artGuides(o) }
        : { type: 'pattern', art, spacing: num('spacing', 0), fit: (['stretch', 'space', 'approximate'].includes(String(o.fit)) ? o.fit : 'stretch') as 'stretch', flip: o.flip === true, flipAlong: o.flipAlong === true, ...this.patternTiles(o) };
    }
    return brush;
  }
  newBrush(name: string, kind: BrushKind['type'], o: Record<string, number | string | boolean> = {}, colorize: BrushDef['colorize'] = 'none', ids?: string[]): string {
    const brush = this.brushFrom(kind, o, ids);
    if (!brush) return '';
    const id = newId('br');
    this.edit('New Brush', (d) => ({ ...d, brushes: [...d.brushes, { id, name: name || freeName((n) => vf('Brush {n}', { n }), d.brushes.length + 1, d.brushes.map((x) => x.name)), brush, colorize }] }));
    this.currentBrush = id;
    this.emit('options', null);
    return id;
  }
  /** `cur` with the options `patch` on it, as the Brush Options form gives them. */
  brushWith(cur: BrushDef, patch: { name?: string; colorize?: BrushDef['colorize']; brush?: Partial<Record<string, number | string | boolean>> }): BrushDef {
    const raw = { ...(patch.brush ?? {}) } as Record<string, number | string | boolean>, extra: Record<string, unknown> = {};
    if (cur.brush.type === 'pattern') { Object.assign(extra, this.patternTiles(raw, cur.brush)); for (const k of TILE_KEYS) delete raw[k]; }
    if (cur.brush.type === 'art' && ('guide1' in raw || 'guide2' in raw || 'scaleMode' in raw)) { Object.assign(extra, artGuides({ ...raw, guide1: raw.guide1 ?? (cur.brush.guides?.[0] ?? 0) * 100, guide2: raw.guide2 ?? (cur.brush.guides?.[1] ?? 1) * 100 })); delete raw.guide1; delete raw.guide2; delete raw.scaleMode; }
    if (cur.brush.type === 'bristle') { Object.assign(extra, bristleKind({ ...cur.brush, ...raw })); }
    return { ...cur, ...(patch.name ? { name: patch.name } : {}), ...(patch.colorize ? { colorize: patch.colorize } : {}), brush: { ...cur.brush, ...raw, ...extra } as BrushKind };
  }
  editBrush(id: string, patch: Parameters<Engine['brushWith']>[1]): boolean {
    const cur = this.doc?.brushes.find((b) => b.id === id);
    if (!cur) return false;
    const next = this.brushWith(cur, patch);
    return this.edit('Brush Options', (d) => ({ ...d, brushes: d.brushes.map((b) => (b.id === id ? next : b)) }));
  }
  patternTiles(o: Record<string, unknown>, cur?: Extract<BrushKind, { type: 'pattern' }>): Partial<Record<(typeof TILE_KEYS)[number], VNode | null>> {
    const out: Partial<Record<(typeof TILE_KEYS)[number], VNode | null>> = {};
    for (const k of TILE_KEYS) {
      if (!(k in o)) continue;
      const v = String(o[k] ?? '');
      if (!v || v === 'none') { out[k] = null; continue; }
      if (v === 'side' && cur) { out[k] = cloneNode(cur.art); continue; }
      if (v === 'keep' && cur) { out[k] = cur[k] ?? null; continue; }
      const def = this.doc?.patterns.find((p) => p.id === v || p.name === v);
      if (def) out[k] = cloneNode(def.art);
    }
    return out;
  }
  addLibraryBrushes(defs: BrushDef[]): string[] {
    if (!this.current || !defs.length) return [];
    const ids: string[] = [];
    this.edit(defs.length > 1 ? 'Add Brushes' : `Add ${defs[0].name}`, (d) => {
      let brushes = [...d.brushes];
      for (const b of defs) {
        const had = brushes.find((x) => x.name === b.name && x.brush.type === b.brush.type);
        if (had) { ids.push(had.id); continue; }
        const id = newId('br');
        ids.push(id);
        brushes = [...brushes, JSON.parse(JSON.stringify({ ...b, id })) as BrushDef];
      }
      return { ...d, brushes };
    });
    return ids;
  }
  deleteBrush(id: string): boolean {
    const p = this.current; if (!p) return false;
    const used = allNodes(p.doc).filter((n) => n.ap.items.some((i) => i.kind === 'stroke' && i.brush === id)).map((n) => n.id);
    if (this.currentBrush === id) this.currentBrush = null;
    return this.edit('Delete Brush', (d) => ({ ...updateNodes(d, used, (n) => ({ ...n, ap: { ...n.ap, items: n.ap.items.map((i) => (i.kind === 'stroke' && i.brush === id ? { ...i, brush: null } : i)) } }) as VNode), brushes: d.brushes.filter((b) => b.id !== id) }));
  }
  applyBrush(brush: string | null, ids?: string[]): boolean {
    const def = brush ? this.doc?.brushes.find((b) => b.id === brush || b.name === brush) : null;
    if (brush && !def) { this.notice(vf('There is no brush called {brush}.', { brush }), 'error'); return false; }
    this.currentBrush = def?.id ?? null;
    return this.applyToSelection('Apply Brush', (n) => ({ ...n, ap: withFirstStroke(n.ap, { brush: def?.id ?? null, ...(def?.brush.type === 'calligraphic' ? {} : {}) }) }), ids);
  }
  setWidthProfile(name: string | null, ids?: string[]): boolean { const prof = name && name !== 'uniform' ? widthProfileNamed(name) : null; return this.applyToSelection('Width Profile', (n) => this.paintDeep(n, ['stroke'], (ap) => withFirstStroke(ap, { profile: prof ? prof.map((q) => ({ ...q })) : null })), ids ?? this.ownLayer('stroke')); }
  widthSel: { id: string; idx: number[] } = { id: '', idx: [] };
  setWidthPoints(pts: ReadonlyArray<{ t?: number; l?: number; r?: number }> | null, ids?: string[], label = 'Width Points'): boolean {
    const prof = pts && pts.length ? normalizeWidthPoints(pts) : null;
    return this.applyToSelection(label, (n) => ({ ...n, ap: withFirstStroke(n.ap, { profile: prof ? prof.map((q) => ({ ...q })) : null }) }), ids);
  }
  flipWidthProfile(along: boolean, across: boolean, ids?: string[]): boolean {
    return this.applyToSelection('Flip Width Profile', (n) => this.paintDeep(n, ['stroke'], (ap) => { const s = firstStroke(ap); return s?.profile?.length ? withFirstStroke(ap, { profile: flipProfile(s.profile, along, across) }) : ap; }), ids ?? this.ownLayer('stroke'));
  }

  cut(): void { this.copy(); this.deleteSelection(); }
  copy(): void {
    const p = this.current; if (!p) return;
    const t = topObjects(p.doc, p.selection);
    if (!t.length) return;
    const nodes = t.map((id) => findNode(p.doc, id) as VNode);
    const u = docUses(p.doc, nodes);
    const assets = new Map<string, Blob>();
    for (const k of u.images) { const b = p.assets.get(k); if (b) assets.set(k, b); }
    this.clipboard = {
      stamp: newId('cb'), nodes, symbols: p.doc.symbols.filter((s) => u.symbols.has(s.id)), swatches: p.doc.swatches.filter((s) => u.swatches.has(s.id)),
      patterns: p.doc.patterns.filter((x) => u.patterns.has(x.id)), brushes: p.doc.brushes.filter((b) => u.brushes.has(b.id)),
      images: Object.fromEntries([...u.images].map((k) => [k, p.doc.images[k]]).filter(([, v]) => v)), assets, bounds: selectionBounds(p.doc, nodes),
    };
    const designs = p.doc.graphDesigns?.filter((x) => u.designs.has(x.id));
    if (designs?.length) this.clipboard.designs = designs;
    const ext = collectClipboardExt(p.doc, u.art);
    if (ext) this.clipboard.ext = ext;
    this.emit('options', null);
  }
  paste(mode: 'center' | 'in_place' | 'front' | 'back' = 'center'): void {
    const p = this.current, c = this.clipboard;
    if (!p || !c) return;
    let nodes = cloneNodes(c.nodes);
    if (mode === 'center') {
      const v = p.viewport, ctr = v.toDoc(v.centerX, v.height / 2), b = c.bounds;
      nodes = nodes.map((n) => transformNode(n, translate(ctr.x - (b.x + b.w / 2), ctr.y - (b.y + b.h / 2))));
    }
    for (const [k, b] of c.assets) if (!p.assets.has(k)) p.assets.set(k, b);
    this.edit('Paste', (d) => {
      const designs = c.designs?.filter((x) => !d.graphDesigns?.some((y) => y.id === x.id));
      const merged: Doc = mergeClipboardExt({ ...d, ...(designs?.length ? { graphDesigns: [...(d.graphDesigns ?? []), ...designs] } : {}), symbols: [...d.symbols, ...c.symbols.filter((s) => !d.symbols.some((x) => x.id === s.id))], swatches: [...d.swatches, ...c.swatches.filter((s) => !d.swatches.some((x) => x.id === s.id))], patterns: [...d.patterns, ...c.patterns.filter((s) => !d.patterns.some((x) => x.id === s.id))], brushes: [...d.brushes, ...c.brushes.filter((s) => !d.brushes.some((x) => x.id === s.id))], images: { ...c.images, ...d.images } }, c.ext);
      const sel = topObjects(d, p.selection);
      if ((mode === 'front' || mode === 'back') && sel.length) {
        const ref = mode === 'front' ? sel[sel.length - 1] : sel[0];
        const rp = pathOf(merged, ref) as IndexPath;
        return { doc: insertInto(merged, rp.slice(0, -1), rp[rp.length - 1] + (mode === 'front' ? 1 : 0), nodes), select: nodes.map((n) => n.id) };
      }
      const at = this.insertionPoint(merged, p);
      return { doc: insertInto(merged, at.parent, mode === 'back' ? 0 : at.index, nodes), select: nodes.map((n) => n.id) };
    });
  }

  setImageSource(name: string, ids: string[], src: { key: string; mime: string; w: number; h: number } | null, linked: ImageLink | null | undefined): boolean {
    const p = this.current; if (!p) return false;
    const t = ids.filter((id) => findNode(p.doc, id)?.kind === 'image');
    if (!t.length) return false;
    return this.edit(name, (d) => {
      const out = updateNodes(d, t, (n) => {
        if (n.kind !== 'image') return n;
        let next: ImageNode = n;
        if (src) {
          const sx = n.w / src.w, sy = n.h / src.h;
          next = { ...next, src: src.key, w: src.w, h: src.h, xf: [n.xf[0] * sx, n.xf[1] * sx, n.xf[2] * sy, n.xf[3] * sy, n.xf[4], n.xf[5]] };
        }
        if (linked === null) { const { linked: _l, link: _n, ...rest } = next; void _n; next = { ...rest, name: rest.name ?? _l?.name } as ImageNode; }
        else if (linked) next = { ...next, linked, link: linked.name };
        return next;
      });
      return src ? { ...out, images: { ...out.images, [src.key]: { mime: src.mime, w: src.w, h: src.h } } } : out;
    });
  }
  setLinkPreviews(on: boolean): void { this.edit(on ? 'Keep Previews of Linked Images' : 'Drop Previews of Linked Images', (d) => ({ ...d, linkPreviews: on })); }
  addImage(key: string, blob: Blob, w: number, h: number, at: Pt, width?: number, link?: string, linked?: ImageLink): string {
    const p = this.current; if (!p) return '';
    p.assets.set(key, blob);
    const s = width ? width / w : 1;
    const node: VNode = { id: newId('im'), kind: 'image', src: key, w, h, xf: [s, 0, 0, s, at.x, at.y], opacity: 1, blend: 'normal', ap: emptyAppearance(), ...(link ? { link } : {}), ...(linked ? { linked, link: linked.name } : {}) };
    const own = !this.step;
    if (own) this.beginStep();
    this.edit('Place', (d) => ({ ...d, images: { ...d.images, [key]: { mime: blob.type || 'image/png', w, h } } }));
    const id = this.addNodes('Place', [node])[0] ?? '';
    if (own) this.endStep();
    return id;
  }

  addImageAsset(key: string, blob: Blob, w: number, h: number): boolean {
    const p = this.current; if (!p) return false;
    p.assets.set(key, blob);
    return this.edit('3D and Materials', (d) => ({ ...d, images: { ...d.images, [key]: { mime: blob.type || 'image/png', w, h } } }));
  }
  addModel(mesh: Mesh, blob: Blob, key: string, textures: Array<{ key: string; blob: Blob; w: number; h: number }>, name: string, center: Pt, size = 260): string {
    const p = this.current; if (!p) return '';
    registerMesh(key, mesh);
    p.assets.set(key, blob);
    for (const t of textures) p.assets.set(t.key, t.blob);
    const big = Math.max(mesh.ext[0], mesh.ext[1], 1e-6), w = Math.max(1, (size * mesh.ext[0]) / big), h = Math.max(1, (size * mesh.ext[1]) / big);
    const node: VNode = { ...this.makePath(rectPath(center.x - w / 2, center.y - h / 2, w, h, [0, 0, 0, 0])), name, ap: { items: [fill(solid(WHITE))], effects: [effect('3d.model', { ...effectDefaults('3d.model'), model: key })] } };
    this.beginStep();
    this.edit('Place', (d) => ({ ...d, images: { ...d.images, [key]: { mime: MESH_MIME, w: 0, h: 0 }, ...Object.fromEntries(textures.map((t) => [t.key, { mime: t.blob.type || 'image/png', w: t.w, h: t.h }])) } }));
    const id = this.addNodes('Place', [node])[0] ?? '';
    this.endStep();
    return id;
  }
  documentSetup(patch: Partial<Pick<Doc, 'units' | 'colorMode' | 'title' | 'rasterPpi'>>): void { this.edit('Document Setup', (d) => ({ ...d, ...patch })); }
  setGrid(spacing: number, subdivisions: number): void { this.edit('Grid', (d) => ({ ...d, grid: { spacing, subdivisions } })); }

  describe(depth = 8): Record<string, unknown> {
    const p = this.current;
    if (!p) return { open: false, documents: [] };
    const d = p.doc;
    const r = (v: number): number => Math.round(v * 100) / 100;
    const box = (b: Rect): Record<string, number> | null => (isEmptyRect(b) ? null : { x: r(b.x), y: r(b.y), width: r(b.w), height: r(b.h) });
    const paintDesc = (pp: Paint | undefined): string => (pp ? (pp.type === 'none' ? 'none' : pp.type === 'color' ? hex(pp.color) : pp.type === 'gradient' ? `${pp.gradient.kind} gradient` : 'pattern') : 'none');
    const node = (n: VNode, lvl: number): Record<string, unknown> => {
      const f = firstFill(n.ap), s = firstStroke(n.ap);
      const out: Record<string, unknown> = { id: n.id, kind: n.kind, name: nodeLabel(n), bounds: n.kind === 'layer' ? undefined : box(geomBounds(d, n)) };
      if (n.hidden) out.visible = false;
      if (n.locked) out.locked = true;
      if (n.opacity !== 1) out.opacity = r(n.opacity);
      if (n.blend !== 'normal') out.blend = n.blend;
      if (n.kind === 'path' || n.kind === 'compound' || n.kind === 'group' || n.kind === 'blend' || n.kind === 'repeat' || n.kind === 'envelope') {
        if (f) out.fill = paintDesc(f.paint);
        if (s) { out.stroke = paintDesc(s.paint); out.stroke_width = s.width; }
      }
      if (n.kind === 'path') { out.anchors = n.d.reduce((a, sp) => a + sp.pts.length, 0); out.closed = n.d.every((sp) => sp.closed); if (n.live) out.shape = n.live.kind; }
      if (n.kind === 'text') { out.text = plainText(n).slice(0, 400); out.mode = n.mode; const st = n.spans[0]?.style; if (st) { out.font = `${st.font} ${st.style}`; out.size = st.size; out.color = paintDesc(st.fill); } }
      if (n.kind === 'symbol') {
        const s = d.symbols.find((x) => x.id === n.symbol);
        out.symbol = s?.name;
        if (s?.type === 'dynamic') { const parts: string[] = []; walk([s.art], (x) => { if (!childrenOf(x) || x.kind === 'compound') parts.push(`${x.id} ${nodeLabel(x)}`); }); out.parts = parts.slice(0, 40); if (n.parts) out.overrides = Object.keys(n.parts); }
        if (s?.slice) out.nine_slice = true;
      }
      if (n.kind === 'image') { out.pixels = `${n.w}x${n.h}`; if (n.linked) out.link = n.linked.path ?? n.linked.name; }
      if (n.ap.effects.length) out.effects = n.ap.effects.map((e) => e.id);
      if (n.ap.items.length > 2) out.appearance_items = n.ap.items.length;
      if (n.kind === 'group' && n.clip) out.clipping = true;
      if (n.kind === 'group' && n.livePaint) out.live_paint = { faces: liveFaces(n).length, painted: liveFaceNodes(n).length, gap: n.livePaint.gap };
      if (n.kind === 'group' && n.intertwine) out.intertwine = { zones: n.intertwine.zones.map((z) => ({ top: z.top, bounds: (({ x, y, w, h }) => [r(x), r(y), r(w), r(h)])(pathBounds(z.d)) })) };
      if (n.kind === 'group' && n.compoundShape) out.compound_shape = { parts: n.children.map((c) => ({ id: c.id, mode: c.smode ?? 'add' })) };
      if (n.kind === 'group' && n.ap.effects.some((e) => e.id.startsWith('pathfinder.'))) out.pathfinder_effects = n.ap.effects.filter((e) => e.id.startsWith('pathfinder.')).map((e) => e.id);
      if (n.kind === 'group' && n.shaper) out.shaper = { faces: shaperRegions(n).length, removed: n.shaper.cuts.length, merges: n.shaper.merges.length };
      if (n.kind === 'group' && n.trace) out.tracing = { view: n.trace.view, mode: n.trace.opts.mode, colors: n.trace.opts.colors, threshold: n.trace.opts.threshold };
      if (n.kind === 'symbol' && n.tint) out.tint = { color: hex(n.tint.color), amount: r(n.tint.amount) };
      const ch = childrenOf(n);
      if (ch && n.kind !== 'compound') out.children = lvl < depth ? [...ch].reverse().map((c) => node(c, lvl + 1)) : `${ch.length} objects`;
      return out;
    };
    return {
      name: p.name, title: d.title, units: d.units, color_mode: d.colorMode, modified: p.modified,
      artboards: d.artboards.map((a, i) => ({ index: i, name: a.name, x: r(a.x), y: r(a.y), width: r(a.w), height: r(a.h), active: i === p.activeArtboard })),
      layers: [...d.layers].reverse().map((l) => node(l, 0)),
      active_layer: p.activeLayer,
      selection: topObjects(d, p.selection),
      selection_bounds: this.selectionBounds() ? box(this.selectionBounds() as Rect) : null,
      swatches: d.swatches.map((s) => ({ name: s.name, paint: paintDesc(s.paint), global: s.global || undefined, spot: s.spot || undefined, group: s.group, tint: s.paint.type === 'color' && s.paint.swatch ? s.paint.tint : undefined })),
      symbols: d.symbols.map((s) => s.name), graphic_styles: d.styles.map((s) => s.name), brushes: d.brushes.map((b) => b.name),
      documents: this.projects.map((x, i) => ({ index: i, name: x.name, active: x.id === p.id })),
    };
  }

  textLayout(id: string): ReturnType<typeof layoutText> | null { const n = this.doc ? findNode(this.doc, id) : null; return n?.kind === 'text' ? layoutText(n) : null; }
  nodeById(id: string): VNode | null { return this.doc ? findNode(this.doc, id) : null; }
  local(p: Pt, m: Mat): Pt { return apply(invert(m), p.x, p.y); }
  boundsOf(n: VNode): Rect { return this.doc ? (this.view.previewBounds ? visualBounds(this.doc, n) : geomBounds(this.doc, n)) : emptyRect(); }
}

function meshGridLocal(r: Rect, rows: number, cols: number): Pt[] {
  const out: Pt[] = [];
  for (let j = 0; j <= rows; j++) for (let i = 0; i <= cols; i++) out.push({ x: r.x + (r.w * i) / cols, y: r.y + (r.h * j) / rows });
  return out;
}

export { pathBounds, normRect };
