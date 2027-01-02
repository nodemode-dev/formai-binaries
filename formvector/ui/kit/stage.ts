import { geomBounds } from '../../engine/bounds';
import { findNode, layerOf, topObjects } from '../../engine/doc';
import { apply, flatIndex, hasIn, hasOut, tracePath, transformPath } from '../../engine/geometry';
import { cachedPath, invalidateLayers, renderDocument, renderNode, type RenderContext } from '../../engine/render';
import { collectTargets, DEFAULT_SNAP_ANGLES, snapIntersect, snapLine, snapPath, snapPoint, snapRect, type SnapLine, type SnapTargets } from '../../engine/snap';
import { layoutText, lineBaseline, pathBrackets } from '../../engine/text';
import { framePort, threadChains } from '../../engine/flow';
import { editPath, nodeKind } from '../../engine/kinds';
import { envelopeFrame, envelopeGrid } from '../../engine/live';
import { cssColor } from '../../engine/paint';
import { activeProof, applyProof, setPreviewRender, type Lut } from '../../engine/color-management';
import { gridGeometry, gridOf, vanishing } from '../../engine/perspective';
import { latticeCopies, tileOutline } from '../../engine/pattern';
import { UNIT_PT, type Doc, type Engine, type Guide, type Mat, type PathData, type Pt, type Rect, type TextNode, type VNode } from '../../engine';
import type { Project } from '../../engine/project';
import { getTool, type SnapAt, type Tool, type ToolContext, type ToolPointer, type ViewInfo } from '../../tools/registry';
import { anchorUi, handleRound, nodeSize, unitLabel } from '../../tools/util';
import { el, escapeHtml, isMac, q, setClass, setHidden, setStyleVar } from './dom';
import { icon, listen, newCanvas, observeSize, t, whenDone, type KitStageHost } from './host';
import { paint, type StagePaint } from './palette';
import { SampleChip, sampleAt, sampleLayer, sampleThrough } from './color-sampler';
import { docAwareOverlay } from './overlay-space';

const RULER = 18;
const say = (english: string): string => escapeHtml(t(english));
const ownLines = new WeakMap<VNode, PathData | null>();
/** The line a Vector Brush stroke is edited by, kept while the stroke stays the same. */
function ownLine(n: VNode): PathData | null {
  let d = ownLines.get(n);
  if (d === undefined) { d = nodeKind(n.kind) ? editPath(n) : null; ownLines.set(n, d); }
  return d;
}

/** The document as the Stage shows it: zoom, the doc-to-Stage matrix and both directions of it. */
export interface ScreenView { zoom: number; m: Mat; toScreen(x: number | Pt, y?: number): Pt; toDoc(x: number | Pt, y?: number): Pt }

export interface TypeRequest { id?: string; x?: number; y?: number; box?: { w: number; h: number }; path?: string; caret?: number; vertical?: boolean }
interface GuideDraft { vertical: boolean; pos: number; id: string | null; press?: ToolPointer; moved?: boolean }

/** What a host view lends the Stage (FormMorpheus’s Stage); see `KitStageHost`. */
export type StageHost = KitStageHost;

export class Stage {
  readonly ctx: ToolContext;
  readonly painters = new Set<(g: CanvasRenderingContext2D, p: Project) => void>();
  private readonly scene: HTMLCanvasElement;
  private readonly overlay: HTMLCanvasElement;
  private readonly rulerH: HTMLCanvasElement;
  private readonly rulerV: HTMLCanvasElement;
  private readonly sctx: CanvasRenderingContext2D;
  private readonly octx: CanvasRenderingContext2D;
  private readonly welcome: HTMLElement;
  private cssW = 0;
  private cssH = 0;
  private dpr = 1;
  private rect: DOMRect | null = null;
  private frame = 0;
  private wantScene = false;
  private wantOverlay = false;
  private dragId: number | null = null;
  private panLast: Pt | null = null;
  private space = false;
  private cursor = '';
  private hover: ToolPointer | null = null;
  private checker: { key: string; pattern: CanvasPattern } | null = null;
  private targets: { doc: Doc; key: string; t: SnapTargets } | null = null;
  private draft: GuideDraft | null = null;
  private readonly chip = new SampleChip();
  private loading = new Set<string>();
  private typeHandler: ((r: TypeRequest) => void) | null = null;
  private lastTool: Tool | undefined;
  private readonly ftWidget: HTMLElement;
  private readonly ftButtons: Array<{ id: string; b: HTMLButtonElement }> = [];
  private readonly perspWidget: HTMLElement;
  private readonly perspFaces = new Map<string, Element>();
  onPointerDoc: ((p: Pt | null) => void) | null = null;

  static prefs: { zoomWheel: boolean; gridColor: string; guideColor: string; snapTol: number; gridInBack: boolean; cell: number; snapAngles?: number[] } = { zoomWheel: false, gridColor: '', guideColor: '', snapTol: 4, gridInBack: true, cell: 8, snapAngles: DEFAULT_SNAP_ANGLES };

  private setVp: { zoom: number; panX: number; panY: number; rotation: number } | null = null;
  private readonly fm: KitStageHost;
  /** True when the Stage is the app’s own canvas (no host view): it keeps its own viewport, turn, pasteboard and wheel. */
  readonly standalone: boolean;

  /** The Stage in `host`, which holds the canvases `.cv-scene`, `.cv-overlay-canvas`, `.cv-ruler-h`, `.cv-ruler-v` and
   *  a `.cv-welcome` (`stageMarkup()` gives them). With `view`, it is an overlay on the host’s view (any affine matrix);
   *  without, it is the app’s own canvas, as FormPath’s. */
  constructor(private readonly host: HTMLElement, private readonly engine: Engine, view?: KitStageHost | null) {
    this.standalone = !view;
    this.fm = view ?? this.ownView();
    if (!host.querySelector('.cv-scene')) host.insertAdjacentHTML('beforeend', stageMarkup());
    if (!this.standalone) host.classList.add('cv-kit-stage');
    this.scene = q<HTMLCanvasElement>(host, '.cv-scene');
    sampleLayer(this.scene);
    this.overlay = q<HTMLCanvasElement>(host, '.cv-overlay-canvas');
    sampleThrough(this.overlay);
    this.rulerH = q<HTMLCanvasElement>(host, '.cv-ruler-h');
    this.rulerV = q<HTMLCanvasElement>(host, '.cv-ruler-v');
    for (const [r, vertical] of [[this.rulerH, false], [this.rulerV, true]] as const) this.bindRuler(r, vertical);
    this.welcome = q(host, '.cv-welcome');
    this.ftWidget = el(`<div class="cv-ft-widget" role="toolbar" aria-label="${say('Free Transform')}" hidden></div>`);
    for (const [id, ic, label] of [['constrain', 'ftConstrain', 'Constrain'], ['transform', 'ftTransform', 'Free Transform'], ['perspective', 'ftPerspective', 'Perspective Distort'], ['free', 'ftFree', 'Free Distort']] as const) {
      const b = el<HTMLButtonElement>(`<button class="cv-ft-btn" type="button" title="${say(label)}" aria-label="${say(label)}" aria-pressed="false">${icon(ic, 16)}</button>`);
      b.addEventListener('pointerdown', (ev) => ev.stopPropagation());
      b.addEventListener('click', () => { if (id === 'constrain') engine.update({ ftConstrain: !engine.options.ftConstrain }); else engine.update({ ftMode: id }); });
      this.ftWidget.appendChild(b);
      if (id === 'constrain') this.ftWidget.appendChild(el('<span class="cv-ft-sep" aria-hidden="true"></span>'));
      this.ftButtons.push({ id, b });
    }
    host.appendChild(this.ftWidget);
    this.perspWidget = el(`<div class="cv-persp-widget" role="radiogroup" aria-label="${say('Active perspective plane')}" hidden><svg class="cv-persp-cube" viewBox="0 0 64 54">
      <path class="cv-persp-face is-left" data-plane="left" role="radio" aria-label="${say('Left plane (1)')}" aria-checked="false" d="M30 7v22L6 37V11z"/>
      <path class="cv-persp-face is-right" data-plane="right" role="radio" aria-label="${say('Right plane (3)')}" aria-checked="false" d="M34 7l24 4v26l-24-8z"/>
      <path class="cv-persp-face is-floor" data-plane="floor" role="radio" aria-label="${say('Horizontal plane (2)')}" aria-checked="false" d="M32 32l25 8-25 11-25-11z"/>
    </svg><button class="cv-persp-none" type="button" data-plane="none" role="radio" aria-checked="false" title="${say('No active plane (4)')}">${say('None')}</button></div>`);
    this.perspWidget.addEventListener('pointerdown', (ev) => ev.stopPropagation());
    this.perspWidget.addEventListener('click', (ev) => {
      const t = ev.target instanceof Element ? ev.target.closest('[data-plane]') : null, id = t?.getAttribute('data-plane');
      if (id === 'left' || id === 'right' || id === 'floor' || id === 'none') engine.setPerspView({ plane: id });
    });
    for (const f of this.perspWidget.querySelectorAll('[data-plane]')) this.perspFaces.set(f.getAttribute('data-plane') ?? '', f);
    host.appendChild(this.perspWidget);
    const s = this.scene.getContext('2d');
    const o = this.overlay.getContext('2d');
    if (!s || !o) throw new Error('2D canvas is unavailable');
    this.sctx = s;
    this.octx = o;
    if (!this.standalone) docAwareOverlay(o, () => this.sv, () => this.dpr);
    for (const c of [this.scene, this.overlay, this.rulerH, this.rulerV]) c.addEventListener('contextrestored', () => this.queue(true, true));
    this.ctx = {
      engine,
      view: () => this.viewInfo(),
      paint: () => paint(),
      antsPhase: () => 0,
      snap: (p, exclude, opts) => this.snap(p, exclude, opts),
      snapRect: (r, exclude, ref) => this.snapBox(r, exclude, ref),
      invalidateTargets: () => { this.targets = null; },
      redraw: () => this.queue(false, true),
      typeAt: (detail) => this.typeHandler?.(detail),
      sample: (s) => {
        const r = this.host.getBoundingClientRect();
        return sampleAt(r.left + s.x, r.top + s.y);
      },
    };
    observeSize(host, () => this.resize());
    listen(window, 'resize', () => this.resize());
    whenDone(() => { this.chip.enable(false); if (this.frame) cancelAnimationFrame(this.frame); });
    engine.on('render', () => this.queue(true, true));
    engine.on('viewport', () => this.forwardView());
    for (const k of ['viewport', 'active', 'projects'] as const) engine.on(k, () => { this.turn(); this.queue(true, true); });
    for (const k of ['overlay', 'options', 'selection'] as const) engine.on(k, () => this.queue(false, true));
    engine.on('doc', () => { this.targets = null; });
    engine.on('projects', () => { this.syncWelcome(); this.updateCursor(); });
    engine.on('tool', () => { this.switchTool(); this.queue(false, true); this.updateCursor(); this.chip.enable(engine.tool === 'eyedropper'); });
    this.bindTouch();
    this.bindPointer();
    if (this.standalone) this.bindWheel();
    this.syncWelcome();
    this.resize();
  }

  /** The Stage’s own view, when no host lends one: pointer points unturned by the view’s rotation, no block matrix,
   *  view gestures on the engine’s own viewport, undo on the engine. */
  private ownView(): KitStageHost {
    return {
      local: (e) => {
        const r = this.rect ?? this.host.getBoundingClientRect(), s = Stage.unturn(e.clientX - r.left, e.clientY - r.top, r.width, r.height, this.engine.current?.viewport.rotation ?? 0);
        return [s.x, s.y];
      },
      matrix: () => null,
      zoomAt: (k, sx, sy) => { const v = this.engine.current?.viewport; if (v) this.engine.zoomTo(v.zoom * k, { x: sx, y: sy }); },
      panBy: (dx, dy) => this.engine.pan(dx, dy),
      rotateBy: (rad) => { const v = this.engine.current?.viewport; if (v) this.engine.setViewRotation(v.rotation + (rad * 180) / Math.PI); },
      undo: () => this.engine.undo(),
      redo: () => this.engine.redo(),
    };
  }

  /** FormPath’s wheel and trackpad: scroll pans, Ctrl, Cmd or Alt with the wheel zooms (or the other way round with the
   *  zoom-wheel preference), Safari’s pinch zooms. Only on a Stage with its own view. */
  private bindWheel(): void {
    const o = this.overlay;
    o.addEventListener('wheel', (e) => {
      e.preventDefault();
      const v = this.engine.current?.viewport;
      if (!v) return;
      const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? this.cssH : 1;
      if ((e.ctrlKey || e.metaKey || e.altKey) !== Stage.prefs.zoomWheel) {
        this.engine.zoomTo(v.zoom * Math.exp(-e.deltaY * unit * 0.0025), this.pointer(e).screen);
        return;
      }
      const horizontal = e.shiftKey && !e.deltaX;
      const px = -(horizontal ? e.deltaY : e.deltaX) * unit, py = -(horizontal ? 0 : e.deltaY) * unit, ra = (-v.rotation * Math.PI) / 180;
      this.engine.pan(px * Math.cos(ra) - py * Math.sin(ra), px * Math.sin(ra) + py * Math.cos(ra));
    }, { passive: false });
    let pinch: { z0: number } | null = null;
    const gesture = (e: Event): { scale: number; clientX: number; clientY: number } => e as unknown as { scale: number; clientX: number; clientY: number };
    o.addEventListener('gesturestart', (e) => { e.preventDefault(); pinch = { z0: this.engine.current?.viewport.zoom ?? 1 }; });
    o.addEventListener('gesturechange', (e) => {
      e.preventDefault();
      const g = gesture(e);
      if (!pinch || !this.engine.current || !(g.scale > 0)) return;
      const r = o.getBoundingClientRect();
      this.engine.zoomTo(pinch.z0 * g.scale, { x: g.clientX - r.left, y: g.clientY - r.top });
    });
    o.addEventListener('gestureend', (e) => { e.preventDefault(); pinch = null; });
  }

  onType(fn: (r: TypeRequest) => void): void { this.typeHandler = fn; }

  private tool(): Tool | undefined { return getTool(this.engine.tool); }

  private switchTool(): void {
    const next = this.tool();
    if (next === this.lastTool) return;
    if (this.dragId !== null) { this.lastTool?.cancel?.(this.ctx); this.dragId = null; }
    this.lastTool?.deactivate?.(this.ctx);
    this.lastTool = next;
    next?.activate?.(this.ctx);
    this.engine.clearOverlay();
  }

  /**
   * The library’s view follows the open block on the FormMorpheus Stage, every frame, with its whole affine matrix M:
   * the library viewport takes M’s scale and place (zoom = sqrt|det|), and the two canvases carry the rest (turn,
   * stretch, skew) as one CSS matrix R, sized to cover the Stage in the space before R. So the document, the selection,
   * the handles and every tool overlay land exactly where the Stage draws the block.
   */
  syncView(force = false): void {
    const p = this.engine.current, m = this.fm.matrix();
    if (!p || !m) return;
    this.engine.setShown(m);
    const z = Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])) || 1;
    const a = m[0] / z, b = m[1] / z, c = m[2] / z, d = m[3] / z;
    const R: Mat = [a, b, c, d, m[4] - (a * m[4] + c * m[5]), m[5] - (b * m[4] + d * m[5])];
    const det = a * d - b * c;
    if (!Number.isFinite(det) || Math.abs(det) < 1e-9) return;
    const inv: Mat = [d / det, -b / det, -c / det, a / det, (c * R[5] - d * R[4]) / det, (b * R[4] - a * R[5]) / det];
    const W = this.hostW, H = this.hostH, cap = 3 * Math.max(W, H, 1);
    const xs: number[] = [], ys: number[] = [];
    for (const [x, y] of [[0, 0], [W, 0], [0, H], [W, H]]) { xs.push(inv[0] * x + inv[2] * y + inv[4]); ys.push(inv[1] * x + inv[3] * y + inv[5]); }
    const bx = Math.floor(Math.min(...xs)), by = Math.floor(Math.min(...ys));
    const bw = Math.max(1, Math.min(cap, Math.ceil(Math.max(...xs)) - bx)), bh = Math.max(1, Math.min(cap, Math.ceil(Math.max(...ys)) - by));
    this.inv = inv; this.boxX = bx; this.boxY = by;
    this.A = [a, b, c, d, a * bx + c * by + R[4], b * bx + d * by + R[5]];
    const css = `matrix(${a}, ${b}, ${c}, ${d}, ${this.A[4]}, ${this.A[5]})`;
    const sized = this.sizeCanvases(bw, bh);
    const next = { zoom: z, panX: m[4] - bx, panY: m[5] - by, rotation: 0 };
    const was = this.setVp;
    const v = p.viewport;
    if (!force && !sized && css === this.cssXf && v === this.vpOf && was && Math.abs(was.zoom - next.zoom) < 1e-9 && Math.abs(was.panX - next.panX) < 1e-6 && Math.abs(was.panY - next.panY) < 1e-6) return;
    this.vpOf = v;
    v.zoom = next.zoom; v.panX = next.panX; v.panY = next.panY; v.rotation = 0; v.fitted = false;
    this.setVp = next;
    this.cssXf = css;
    this.turn();
    this.queue(true, true);
  }

  private hostW = 0;
  private hostH = 0;
  private inv: Mat = [1, 0, 0, 1, 0, 0];
  private A: Mat = [1, 0, 0, 1, 0, 0];
  private boxX = 0;
  private boxY = 0;
  private cssXf = '';
  private vpOf: object | null = null;

  /** The canvases’ size in the space before the block’s CSS matrix; true when it changed. */
  private sizeCanvases(w: number, h: number): boolean {
    const dpr = this.dpr;
    if (w === this.cssW && h === this.cssH && this.scene.width === Math.round(w * dpr)) return false;
    this.cssW = w;
    this.cssH = h;
    const cv = this.scene;
    cv.width = Math.round(w * dpr); cv.height = Math.round(h * dpr);
    cv.style.width = `${w}px`; cv.style.height = `${h}px`;
    this.setVp = null;
    this.engine.setViewSize(w, h);
    return true;
  }

  /** A library tool or gesture moved the view (Hand, Zoom, Rotate View, a pinch): the Stage moves by as much. */
  private forwardView(): void {
    const v = this.engine.current?.viewport, was = this.setVp;
    if (!v || !was) return;
    if (v.zoom === was.zoom && v.panX === was.panX && v.panY === was.panY && v.rotation === was.rotation) return;
    const k = v.zoom / was.zoom, tx = v.panX - k * was.panX, ty = v.panY - k * was.panY;
    if (Math.abs(k - 1) > 1e-9) this.fm.zoomAt(k, tx / (1 - k), ty / (1 - k));
    else if (tx || ty) this.fm.panBy(tx, ty);
    if (v.rotation !== was.rotation) this.fm.rotateBy(((v.rotation - was.rotation) * Math.PI) / 180);
    v.zoom = was.zoom; v.panX = was.panX; v.panY = was.panY; v.rotation = was.rotation;
  }

  private viewInfo(): ViewInfo {
    const s = this.sv;
    return { zoom: s.zoom, dpr: this.dpr, width: this.hostW, height: this.hostH, toScreen: (p) => s.toScreen(p), toDoc: (p) => s.toDoc(p) };
  }

  /** Document to Stage pixels: the library viewport’s zoom and pan, then the block’s matrix A (identity with no block). */
  get sv(): ScreenView {
    const v = this.engine.current?.viewport, A = this.A, z = v?.zoom ?? 1, px = v?.panX ?? 0, py = v?.panY ?? 0;
    const m: Mat = [A[0] * z, A[1] * z, A[2] * z, A[3] * z, A[0] * px + A[2] * py + A[4], A[1] * px + A[3] * py + A[5]];
    const det = m[0] * m[3] - m[1] * m[2] || 1;
    const at = (x: number | Pt, y?: number): Pt => (typeof x === 'number' ? { x, y: y ?? 0 } : x);
    return {
      zoom: z, m,
      toScreen: (x, y) => { const p = at(x, y); return { x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] }; },
      toDoc: (x, y) => { const p = at(x, y), dx = p.x - m[4], dy = p.y - m[5]; return { x: (m[3] * dx - m[2] * dy) / det, y: (m[0] * dy - m[1] * dx) / det }; },
    };
  }

  /** The document rectangle the Stage shows, for lines that run across it. */
  private docExtent(): { x0: number; y0: number; x1: number; y1: number } {
    const s = this.sv, c = [s.toDoc(0, 0), s.toDoc(this.hostW, 0), s.toDoc(0, this.hostH), s.toDoc(this.hostW, this.hostH)];
    return { x0: Math.min(...c.map((q) => q.x)), y0: Math.min(...c.map((q) => q.y)), x1: Math.max(...c.map((q) => q.x)), y1: Math.max(...c.map((q) => q.y)) };
  }

  /** Window pixels to and from Stage pixels (the Stage space can be turned), the Stage’s visible box, and the turn that keeps a widget upright. */
  private clientMap(): { toLocal(x: number, y: number): Pt; toClient(x: number, y: number): Pt; view: DOMRect; angle: number } {
    const L = (x: number, y: number): Pt => { const [a, b] = this.fm.local({ clientX: x, clientY: y }); return { x: a, y: b }; };
    const o = L(0, 0), ex = L(100, 0), ey = L(0, 100);
    const m = [(ex.x - o.x) / 100, (ex.y - o.y) / 100, (ey.x - o.x) / 100, (ey.y - o.y) / 100], det = m[0] * m[3] - m[1] * m[2] || 1;
    const view = (this.host.parentElement?.parentElement ?? this.host).getBoundingClientRect();
    return {
      toLocal: (x, y) => ({ x: m[0] * x + m[2] * y + o.x, y: m[1] * x + m[3] * y + o.y }),
      toClient: (x, y) => { const dx = x - o.x, dy = y - o.y; return { x: (m[3] * dx - m[2] * dy) / det, y: (m[0] * dy - m[1] * dx) / det }; },
      view, angle: Math.atan2(m[1], m[0]),
    };
  }

  /** Puts a widget’s centre on Stage point `at`, turned back by the Stage’s turn so it reads upright. */
  private placeUpright(w: HTMLElement, kx: string, ky: string, at: Pt, W: number, H: number, angle: number): void {
    setStyleVar(w, kx, `${Math.round(at.x - W / 2)}px`);
    setStyleVar(w, ky, `${Math.round(at.y - H / 2)}px`);
    setStyleVar(w, '--kit-up', `${Math.round(angle * 1e4) / 1e4}rad`);
  }

  private snap(p: Pt, exclude: Set<string> = new Set(), opts: { from?: Pt } = {}): SnapAt {
    const out = this.snapRaw(p, exclude, opts);
    return this.engine.view.snapPixel ? { ...out, p: { x: Math.round(out.p.x), y: Math.round(out.p.y) } } : out;
  }

  private snapRaw(p: Pt, exclude: Set<string> = new Set(), opts: { from?: Pt } = {}): SnapAt {
    const pr = this.engine.current, v = this.engine.view;
    if (!pr || (!v.smartGuides && !v.snapGrid && !v.snapPoint)) { this.engine.clearOverlay(); return { p, lines: [], label: null }; }
    const base = this.engine.dragOrigin ?? pr.doc, key = [...exclude].sort().join(',');
    if (!this.targets || this.targets.doc !== base || this.targets.key !== key) this.targets = { doc: base, key, t: collectTargets(base, exclude) };
    const tol = Stage.prefs.snapTol / pr.viewport.zoom;
    const r = snapPoint(p, this.targets.t, { tol, smart: v.smartGuides, point: v.snapPoint, path: true, intersect: true, highlight: v.smartHighlight, grid: { on: v.snapGrid, spacing: pr.doc.grid.spacing, sub: pr.doc.grid.subdivisions } });
    let out: SnapAt = { p: r.p, lines: r.lines, label: r.label };
    if (opts.from && v.smartGuides && r.hit !== 'spot' && r.hit !== 'grid' && !(r.hit === 'axis' && r.lines.length > 1) && !(r.hit === 'curve' && r.label === 'intersect')) {
      const s = snapLine(p, opts.from, this.targets.t, tol, Stage.prefs.snapAngles);
      if (s && (r.hit !== 'curve' || Math.hypot(s.p.x - p.x, s.p.y - p.y) < Math.hypot(r.p.x - p.x, r.p.y - p.y))) out = { p: s.p, lines: s.lines, label: s.label };
    }
    if (!v.smartLabels) out = { ...out, label: null };
    if (out.lines.length || out.label) this.engine.setOverlay({ lines: out.lines, label: out.label, at: out.p, tags: [] });
    else this.engine.clearOverlay();
    return out;
  }

  private snapBox(r: Rect, exclude: Set<string>, ref?: Pt): { dx: number; dy: number } {
    const s = this.snapBoxRaw(r, exclude, ref);
    return this.engine.view.snapPixel ? { dx: Math.round(r.x + s.dx) - r.x, dy: Math.round(r.y + s.dy) - r.y } : s;
  }

  private snapBoxRaw(r: Rect, exclude: Set<string>, ref?: Pt): { dx: number; dy: number } {
    const pr = this.engine.current, v = this.engine.view;
    if (!pr || (!v.smartGuides && !v.snapGrid)) return { dx: 0, dy: 0 };
    const base = this.engine.dragOrigin ?? pr.doc, key = [...exclude].sort().join(',');
    if (!this.targets || this.targets.doc !== base || this.targets.key !== key) this.targets = { doc: base, key, t: collectTargets(base, exclude) };
    const tol = Stage.prefs.snapTol / pr.viewport.zoom;
    const s = snapRect(r, this.targets.t, { tol, smart: v.smartGuides, point: false, spacing: v.smartSpacing, grid: { on: v.snapGrid, spacing: pr.doc.grid.spacing, sub: pr.doc.grid.subdivisions } });
    const ix = ref && v.smartGuides && !v.snapGrid ? snapIntersect(ref, this.targets.t, tol * 1.5, v.smartHighlight) : null;
    if (ref && v.smartGuides && (ix || (!v.snapGrid && !s.lines.length && s.dx === 0 && s.dy === 0))) {
      const c = ix ?? snapPath(ref, this.targets.t, tol, v.smartHighlight);
      if (c) {
        this.engine.setOverlay({ lines: c.lines, label: v.smartLabels ? c.label : null, at: c.p, tags: [] });
        return { dx: c.p.x - ref.x, dy: c.p.y - ref.y };
      }
    }
    const tags = s.tags.map((g) => ({ x: g.x, y: g.y, v: g.v }));
    if (s.lines.length || this.engine.overlay.lines.length || this.engine.overlay.tags.length) this.engine.setOverlay({ lines: s.lines, label: null, at: null, tags: v.smartSpacing ? tags : [] });
    return { dx: s.dx, dy: s.dy };
  }

  private resize(): void {
    const r = this.host.getBoundingClientRect();
    this.rect = r;
    const dpr = Math.max(1, Math.min(3, window.devicePixelRatio || 1));
    const w = Math.max(1, Math.round(r.width)), h = Math.max(1, Math.round(r.height));
    if (w === this.hostW && h === this.hostH && dpr === this.dpr) return;
    this.hostW = w;
    this.hostH = h;
    if (dpr !== this.dpr) this.checker = null;
    this.dpr = dpr;
    this.rulerH.width = Math.round(w * dpr); this.rulerH.height = Math.round(RULER * dpr);
    this.rulerV.width = Math.round(RULER * dpr); this.rulerV.height = Math.round(h * dpr);
    this.overlay.width = Math.round(w * dpr); this.overlay.height = Math.round(h * dpr);
    this.overlay.style.width = `${w}px`; this.overlay.style.height = `${h}px`;
    if (this.fm.matrix()) this.syncView(true);
    else this.sizeCanvases(w, h);
    this.renderScene();
    this.renderOverlay();
  }

  restyle(): void { this.checker = null; this.queue(true, true); }

  private queue(scene: boolean, overlay: boolean): void {
    this.wantScene ||= scene;
    this.wantOverlay ||= overlay;
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      if (this.wantScene) this.renderScene();
      if (this.wantOverlay) this.renderOverlay();
    });
  }

  private syncWelcome(): void { setHidden(this.welcome, this.engine.projects.length > 0); }

  private checkerPattern(pal: StagePaint): CanvasPattern | null {
    const key = `${this.dpr}|${pal.checkerA}|${pal.checkerB}|${Stage.prefs.cell}`;
    if (this.checker?.key === key) return this.checker.pattern;
    const cell = Math.max(1, Math.round(Stage.prefs.cell * this.dpr));
    const tile = newCanvas(cell * 2, cell * 2);
    const c = tile.getContext('2d') as CanvasRenderingContext2D;
    c.fillStyle = pal.checkerA;
    c.fillRect(0, 0, cell * 2, cell * 2);
    c.fillStyle = pal.checkerB;
    c.fillRect(cell, 0, cell, cell);
    c.fillRect(0, cell, cell, cell);
    const pattern = this.sctx.createPattern(tile, 'repeat');
    if (!pattern) return null;
    this.checker = { key, pattern };
    return pattern;
  }

  private asset(p: Project, key: string): CanvasImageSource | null {
    const b = p.bitmaps.get(key);
    if (b) return b;
    const blob = p.assets.get(key);
    if (blob && !this.loading.has(key) && typeof createImageBitmap === 'function') {
      this.loading.add(key);
      createImageBitmap(blob).then((bmp) => { p.bitmaps.set(key, bmp); invalidateLayers(); this.queue(true, false); }).catch(() => undefined).finally(() => this.loading.delete(key));
    }
    return null;
  }

  renderContext(p: Project, scale: number): RenderContext {
    return { doc: p.doc, scale, outline: this.engine.view.outline, assets: (k) => this.asset(p, k), pixelRatio: this.dpr, outlineColor: paint().rulerText, overprint: this.engine.view.overprintPreview, separation: this.engine.view.separation, pen: this.engine.pen };
  }

  private renderScene(): void {
    this.wantScene = false;
    const g = this.sctx, W = this.scene.width, H = this.scene.height;
    g.setTransform(1, 0, 0, 1, 0, 0);
    const p = this.engine.current;
    if (!p) { g.clearRect(0, 0, W, H); return; }
    const pal = paint(), v = p.viewport, d = this.dpr, z = v.zoom * d, vw = this.engine.view;
    const view: Mat = [z, 0, 0, z, v.panX * d, v.panY * d];
    if (this.standalone) {
      g.fillStyle = pal.pasteboard;
      g.fillRect(0, 0, W, H);
      for (const a of p.doc.artboards) {
        const x = Math.round(a.x * z + view[4]), y = Math.round(a.y * z + view[5]), w = Math.round((a.x + a.w) * z + view[4]) - x, h = Math.round((a.y + a.h) * z + view[5]) - y;
        if (vw.transparencyGrid) { const pt = this.checkerPattern(pal); g.fillStyle = pt ?? pal.artboard; }
        else g.fillStyle = a.bg ? cssColor(a.bg) : pal.artboard;
        g.fillRect(x, y, w, h);
      }
    } else g.clearRect(0, 0, W, H);
    if (vw.grid && Stage.prefs.gridInBack) this.drawGrid(g, p, pal, view);
    g.save();
    g.setTransform(...view);
    try { this.fm.underlay?.(g, d); } catch (err) { console.error(err); }
    const proofing = activeProof();
    setPreviewRender(!!proofing);
    try { renderDocument(g, this.renderContext(p, v.zoom)); }
    catch (err) { console.error(err); }
    setPreviewRender(false);
    g.restore();
    if (proofing) this.proofPass(g, p, proofing, view);
    if (p.isolation) {
      const n = findNode(p.doc, p.isolation);
      g.fillStyle = pal.pasteboard;
      g.globalAlpha = 0.55;
      g.fillRect(0, 0, W, H);
      g.globalAlpha = 1;
      const pe = p.patternEdit, geo = n && pe ? this.engine.patternGeometry() : null;
      if (n && pe && geo && pe.copies) {
        const rc = this.renderContext(p, v.zoom);
        g.save(); g.setTransform(...view); g.globalAlpha = Math.max(0.05, pe.dim);
        for (const o of latticeCopies(geo, (pe.copies - 1) / 2, true)) { g.save(); g.translate(o.x, o.y); renderNode(g, n, rc); g.restore(); }
        g.restore();
      }
      if (n) { g.save(); g.setTransform(...view); renderNode(g, n, this.renderContext(p, v.zoom)); g.restore(); }
      const se = p.symbolEdit, sdef = se ? p.doc.symbols.find((x) => x.id === se.symbol) : null;
      if (se && sdef) {
        const ox = se.origin.x * z + view[4], oy = se.origin.y * z + view[5], d = this.dpr;
        g.save(); g.lineWidth = Math.max(1, d); g.strokeStyle = pal.accent;
        if (sdef.slice) {
          g.setLineDash([5 * d, 4 * d]);
          const sl = sdef.slice, xs = [sl.x1, sl.x2].map((x) => (x + se.origin.x) * z + view[4]), ys = [sl.y1, sl.y2].map((y) => (y + se.origin.y) * z + view[5]);
          g.beginPath(); for (const x of xs) { g.moveTo(Math.round(x) + 0.5, 0); g.lineTo(Math.round(x) + 0.5, H); } for (const y of ys) { g.moveTo(0, Math.round(y) + 0.5); g.lineTo(W, Math.round(y) + 0.5); } g.stroke();
          g.setLineDash([]);
        }
        g.beginPath(); g.moveTo(ox - 7 * d, oy); g.lineTo(ox + 7 * d, oy); g.moveTo(ox, oy - 7 * d); g.lineTo(ox, oy + 7 * d); g.stroke();
        g.beginPath(); g.arc(ox, oy, 3 * d, 0, Math.PI * 2); g.stroke();
        g.restore();
      }
      if (pe && geo && pe.edge) {
        g.save(); g.lineWidth = Math.max(1, this.dpr); g.strokeStyle = pal.accent; g.setLineDash([4 * this.dpr, 3 * this.dpr]);
        g.beginPath(); tileOutline(geo).forEach((q, i) => { const sx = q.x * z + view[4], sy = q.y * z + view[5]; if (i) g.lineTo(sx, sy); else g.moveTo(sx, sy); }); g.closePath(); g.stroke();
        g.restore();
      }
    }
    if (vw.grid && !Stage.prefs.gridInBack) this.drawGrid(g, p, pal, view);
    if (vw.artboards) {
      g.lineWidth = 1;
      p.doc.artboards.forEach((a, i) => {
        const x = Math.round(a.x * z + view[4]) - 0.5, y = Math.round(a.y * z + view[5]) - 0.5, x2 = Math.round((a.x + a.w) * z + view[4]) + 0.5, y2 = Math.round((a.y + a.h) * z + view[5]) + 0.5;
        g.strokeStyle = pal.artboardEdge;
        g.globalAlpha = i === p.activeArtboard ? 0.9 : 0.35;
        g.strokeRect(x, y, x2 - x, y2 - y);
      });
      g.globalAlpha = 1;
    }
  }

  private proofPass(g: CanvasRenderingContext2D, p: Project, lut: Lut, view: Mat): void {
    const W = this.scene.width, H = this.scene.height, z = view[0];
    for (const a of p.doc.artboards) {
      const x0 = Math.max(0, Math.round(a.x * z + view[4])), y0 = Math.max(0, Math.round(a.y * z + view[5]));
      const x1 = Math.min(W, Math.round((a.x + a.w) * z + view[4])), y1 = Math.min(H, Math.round((a.y + a.h) * z + view[5]));
      if (x1 <= x0 || y1 <= y0) continue;
      const img = g.getImageData(x0, y0, x1 - x0, y1 - y0);
      applyProof(img.data, x1 - x0, 0, 0, x1 - x0, y1 - y0, lut);
      g.putImageData(img, x0, y0);
    }
  }

  private drawGrid(g: CanvasRenderingContext2D, p: Project, pal: StagePaint, view: Mat): void {
    const major = Math.max(1, p.doc.grid.spacing), sub = major / Math.max(1, p.doc.grid.subdivisions), z = view[0];
    const W = this.scene.width, H = this.scene.height;
    const x0 = -view[4] / z, y0 = -view[5] / z, x1 = (W - view[4]) / z, y1 = (H - view[5]) / z;
    g.save();
    g.lineWidth = 1;
    g.strokeStyle = Stage.prefs.gridColor || pal.grid;
    for (const [step, alpha] of [[sub, 0.3], [major, 0.75]] as const) {
      if (step * z < 5 * this.dpr) continue;
      g.globalAlpha = alpha;
      g.beginPath();
      for (let x = Math.ceil(x0 / step) * step; x <= x1; x += step) { const sx = Math.round(x * z + view[4]) + 0.5; g.moveTo(sx, 0); g.lineTo(sx, H); }
      for (let y = Math.ceil(y0 / step) * step; y <= y1; y += step) { const sy = Math.round(y * z + view[5]) + 0.5; g.moveTo(0, sy); g.lineTo(W, sy); }
      g.stroke();
    }
    g.restore();
  }

  static unturn(x: number, y: number, w: number, h: number, deg: number): Pt {
    if (!deg) return { x, y };
    const a = (-deg * Math.PI) / 180, cx = w / 2, cy = h / 2, dx = x - cx, dy = y - cy;
    return { x: cx + dx * Math.cos(a) - dy * Math.sin(a), y: cy + dx * Math.sin(a) + dy * Math.cos(a) };
  }

  private turn(): void {
    if (this.standalone) {
      const deg = this.engine.current?.viewport.rotation ?? 0, tr = deg ? `rotate(${deg}deg)` : '';
      for (const c of [this.scene, this.overlay]) if (c.style.transform !== tr) c.style.transform = tr;
      setClass(this.host, 'is-turned', !!deg);
      return;
    }
    const tr = this.cssXf;
    if (this.scene.style.transform !== tr) this.scene.style.transform = tr;
  }

  static rulerStep(zoom: number): number {
    for (let k = -2; k < 8; k++) for (const m of [1, 2, 5]) { const s = m * 10 ** k; if (s * zoom >= 60) return s; }
    return 1e8;
  }

  private renderRulers(): void {
    const show = this.engine.view.rulers && !!this.engine.current;
    setHidden(this.rulerH, !show);
    setHidden(this.rulerV, !show);
    if (!show) return;
    const p = this.engine.current as Project, v = p.viewport, pal = paint(), d = this.dpr;
    const u = UNIT_PT[p.doc.units] ?? 1, ab = p.doc.artboards[p.activeArtboard] ?? { x: 0, y: 0 };
    const sel = this.engine.selectionBounds(false);
    for (const [c, horiz] of [[this.rulerH, true], [this.rulerV, false]] as const) {
      const zk = v.zoom * u, step = Stage.rulerStep(zk), minor = step * zk >= 150 ? step / 10 : step / 5;
      const g = c.getContext('2d');
      if (!g) continue;
      const len = horiz ? this.cssW : this.cssH, pan = (horiz ? v.panX : v.panY) + (horiz ? ab.x : ab.y) * v.zoom;
      g.setTransform(d, 0, 0, d, 0, 0);
      g.fillStyle = pal.rulerBg;
      g.fillRect(0, 0, horiz ? len : RULER, horiz ? RULER : len);
      if (sel) {
        const a = (horiz ? sel.x : sel.y) * v.zoom + (horiz ? v.panX : v.panY), b = a + (horiz ? sel.w : sel.h) * v.zoom;
        g.fillStyle = pal.accent;
        g.globalAlpha = 0.22;
        if (horiz) g.fillRect(a, 0, b - a, RULER); else g.fillRect(0, a, RULER, b - a);
        g.globalAlpha = 1;
      }
      g.strokeStyle = pal.rulerLine;
      g.fillStyle = pal.rulerText;
      g.font = '9px Inter, system-ui, sans-serif';
      g.lineWidth = 1;
      g.beginPath();
      if (horiz) { g.moveTo(0, RULER - 0.5); g.lineTo(len, RULER - 0.5); } else { g.moveTo(RULER - 0.5, 0); g.lineTo(RULER - 0.5, len); }
      const first = Math.floor(-pan / zk / minor) * minor;
      for (let t = first; t * zk + pan <= len; t += minor) {
        const s = Math.round(t * zk + pan) + 0.5, isMajor = Math.abs(t / step - Math.round(t / step)) < 1e-6, tick = isMajor ? RULER : RULER / 3;
        if (horiz) { g.moveTo(s, RULER - tick); g.lineTo(s, RULER); } else { g.moveTo(RULER - tick, s); g.lineTo(RULER, s); }
        if (isMajor) {
          const label = String(Math.round(t * 100) / 100);
          if (horiz) g.fillText(label, s + 2, 9);
          else { g.save(); g.translate(9, s + 2); g.rotate(-Math.PI / 2); g.textAlign = 'right'; g.fillText(label, 0, 0); g.restore(); }
        }
      }
      g.stroke();
      const hp = this.hover?.doc;
      if (hp) {
        const s = Math.round((horiz ? hp.x : hp.y) * v.zoom + (horiz ? v.panX : v.panY)) + 0.5;
        g.strokeStyle = pal.accent;
        g.beginPath();
        if (horiz) { g.moveTo(s, 0); g.lineTo(s, RULER); } else { g.moveTo(0, s); g.lineTo(RULER, s); }
        g.stroke();
      }
    }
  }

  private renderOverlay(): void {
    this.wantOverlay = false;
    const g = this.octx;
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.clearRect(0, 0, this.overlay.width, this.overlay.height);
    this.renderRulers();
    const p = this.engine.current;
    this.syncFtWidget(p);
    if (!p) { setHidden(this.perspWidget, true); return; }
    const pal = paint(), d = this.dpr;
    g.setTransform(d, 0, 0, d, 0, 0);
    this.drawGuides(g, p, pal);
    this.syncPerspWidget(p);
    try { this.drawPerspective(g, p, pal); } catch (err) { console.error(err); }
    this.drawArtboardNames(g, p, pal);
    try { this.drawSelection(g, p, pal); this.drawTextPorts(g, p, pal); this.drawPathBrackets(g, p, pal); } catch (err) { console.error(err); }
    this.drawSmart(g, p, pal);
    for (const fn of this.painters) { try { fn(g, p); } catch (err) { console.error(err); } }
    try { this.tool()?.overlay?.(this.ctx, g); } catch (err) { console.error(err); }
  }

  private syncPerspWidget(p: Project): void {
    const v = p.persp;
    if (!v.show) { setHidden(this.perspWidget, true); return; }
    const inset = this.engine.view.rulers ? RULER + 8 : 8;
    if (this.standalone) {
      setStyleVar(this.perspWidget, '--pw-x', `${inset}px`);
      setStyleVar(this.perspWidget, '--pw-y', `${inset}px`);
    } else {
      const c = this.clientMap(), r = c.view, W = 72, H = 86;
      this.placeUpright(this.perspWidget, '--pw-x', '--pw-y', c.toLocal(r.left + inset + W / 2, r.top + inset + H / 2), W, H, c.angle);
    }
    for (const [id, b] of this.perspFaces) { const on = id === v.plane; setClass(b, 'is-active', on); if (b.getAttribute('aria-checked') !== String(on)) b.setAttribute('aria-checked', String(on)); }
    setHidden(this.perspWidget, false);
  }

  private drawPerspective(g: CanvasRenderingContext2D, p: Project, pal: StagePaint): void {
    if (!p.persp.show) return;
    const grid = gridOf(p.doc), v = this.sv, active = p.persp.plane, sc = (q: Pt): Pt => v.toScreen(q.x, q.y);
    g.save();
    g.lineWidth = 1;
    for (const plane of ['floor', 'left', 'right'] as const) {
      const geo = gridGeometry(grid, plane), col = grid.colors[plane], on = plane === active, a = grid.opacity;
      if (geo.quad.length > 2) {
        g.fillStyle = cssColor(col, a * (on ? 0.3 : 0.14));
        g.beginPath(); geo.quad.forEach((q, i) => { const s = sc(q); if (i) g.lineTo(s.x, s.y); else g.moveTo(s.x, s.y); }); g.closePath(); g.fill();
      }
      g.strokeStyle = cssColor(col, Math.min(1, a * (on ? 1.4 : 0.8)));
      g.beginPath();
      for (const [s0, s1] of geo.lines) { const a0 = sc(s0), a1 = sc(s1); g.moveTo(a0.x, a0.y); g.lineTo(a1.x, a1.y); }
      g.stroke();
    }
    const vp = vanishing(grid), ex = this.docExtent();
    const across = (y: number): void => { const a = sc({ x: ex.x0, y }), b = sc({ x: ex.x1, y }); g.beginPath(); g.moveTo(a.x, a.y); g.lineTo(b.x, b.y); g.stroke(); };
    g.strokeStyle = pal.rulerText; g.globalAlpha = 0.85;
    across(vp.hy);
    g.globalAlpha = 0.45; g.setLineDash([6, 4]);
    across(grid.ground.y);
    g.setLineDash([]); g.globalAlpha = 1;
    g.fillStyle = pal.rulerText;
    for (const q of [vp.left, vp.right, vp.center, vp.third]) { if (!q) continue; const s = sc(q); g.beginPath(); g.arc(s.x, s.y, 3, 0, Math.PI * 2); g.fill(); }
    g.restore();
  }

  private syncFtWidget(p: Project | null): void {
    const f = p && this.engine.tool === 'freeTransform' && p.selection.size ? this.engine.selectionFrame() : null;
    if (!f) { setHidden(this.ftWidget, true); return; }
    const v = this.sv, W = 34, H = 126, inset = this.engine.view.rulers ? RULER + 8 : 8;
    if (this.standalone) {
      const pts = f.corners.map((q) => v.toScreen(q)), minX = Math.min(...pts.map((s) => s.x)), minY = Math.min(...pts.map((s) => s.y));
      const x = Math.max(inset, Math.min(this.cssW - W - 8, minX - W - 14)), y = Math.max(inset, Math.min(this.cssH - H - 8, minY));
      setStyleVar(this.ftWidget, '--ft-x', `${Math.round(x)}px`);
      setStyleVar(this.ftWidget, '--ft-y', `${Math.round(y)}px`);
    } else {
      const c = this.clientMap(), r = c.view;
      const pts = f.corners.map((q) => { const s = v.toScreen(q); return c.toClient(s.x, s.y); });
      const minX = Math.min(...pts.map((s) => s.x)), minY = Math.min(...pts.map((s) => s.y));
      const x = Math.max(r.left + inset, Math.min(r.right - W - 8, minX - W - 14)), y = Math.max(r.top + inset, Math.min(r.bottom - H - 8, minY));
      this.placeUpright(this.ftWidget, '--ft-x', '--ft-y', c.toLocal(x + W / 2, y + H / 2), W, H, c.angle);
    }
    const mode = this.engine.options.ftMode ?? 'transform';
    for (const { id, b } of this.ftButtons) { const on = id === 'constrain' ? !!this.engine.options.ftConstrain : id === mode; setClass(b, 'is-active', on); if (b.getAttribute('aria-pressed') !== String(on)) b.setAttribute('aria-pressed', String(on)); }
    setHidden(this.ftWidget, false);
  }

  private drawArtboardNames(g: CanvasRenderingContext2D, p: Project, pal: StagePaint): void {
    if (!this.engine.view.artboards || p.doc.artboards.length < 2 && this.engine.tool !== 'artboard') return;
    const v = this.sv;
    g.save();
    g.font = '11px Inter, system-ui, sans-serif';
    g.textBaseline = 'bottom';
    g.textAlign = 'left';
    p.doc.artboards.forEach((a, i) => {
      const s = v.toScreen(a.x, a.y);
      g.fillStyle = i === p.activeArtboard ? pal.rulerText : pal.rulerLine;
      g.fillText(`${i + 1} · ${a.name}`, s.x, s.y - 4);
    });
    g.restore();
  }

  private drawGuides(g: CanvasRenderingContext2D, p: Project, pal: StagePaint): void {
    const vw = this.engine.view, v = this.sv, draft = this.draft, ex = this.docExtent();
    if (!vw.guides && !draft) return;
    g.save();
    g.lineWidth = 1;
    g.strokeStyle = Stage.prefs.guideColor || pal.guide;
    g.beginPath();
    const list = vw.guides ? p.doc.guides.filter((x) => !draft || x.id !== draft.id) : [];
    for (const x of [...list, ...(draft ? [draft] : [])]) {
      const a = v.toScreen(x.vertical ? { x: x.pos, y: ex.y0 } : { x: ex.x0, y: x.pos }), b = v.toScreen(x.vertical ? { x: x.pos, y: ex.y1 } : { x: ex.x1, y: x.pos });
      g.moveTo(a.x, a.y); g.lineTo(b.x, b.y);
    }
    g.stroke();
    g.restore();
  }

  private drawSmart(g: CanvasRenderingContext2D, p: Project, pal: StagePaint): void {
    const o = this.engine.overlay, v = this.sv;
    if (!o.lines.length && !o.label && !o.tags.length) return;
    g.save();
    g.strokeStyle = pal.smart;
    g.lineWidth = 1;
    g.beginPath();
    for (const l of o.lines as SnapLine[]) {
      const a = v.toScreen(l.x1, l.y1), b = v.toScreen(l.x2, l.y2);
      g.moveTo(Math.round(a.x) + 0.5, Math.round(a.y) + 0.5); g.lineTo(Math.round(b.x) + 0.5, Math.round(b.y) + 0.5);
    }
    g.stroke();
    if (o.label && o.at) {
      const s = v.toScreen(o.at.x, o.at.y);
      g.font = '600 10px Inter, system-ui, sans-serif';
      const label = t(o.label), w = Math.ceil(g.measureText(label).width) + 10, x = Math.round(s.x) - w - 6, y = Math.round(s.y) - 21;
      g.fillStyle = pal.smart;
      g.beginPath();
      g.roundRect(x, y, w, 15, 7.5);
      g.fill();
      g.fillStyle = '#ffffff';
      g.textBaseline = 'middle';
      g.textAlign = 'left';
      g.fillText(label, x + 5, y + 8);
    }
    if (o.tags.length) {
      g.font = '600 10px Inter, system-ui, sans-serif';
      g.textBaseline = 'middle';
      g.textAlign = 'left';
      for (const tg of o.tags) {
        const s = v.toScreen(tg.x, tg.y), text = unitLabel(this.engine, tg.v), w = Math.ceil(g.measureText(text).width) + 8;
        g.fillStyle = pal.smart;
        g.beginPath();
        g.roundRect(Math.round(s.x - w / 2), Math.round(s.y - 7.5), w, 15, 7.5);
        g.fill();
        g.fillStyle = '#ffffff';
        g.fillText(text, Math.round(s.x - w / 2) + 4, Math.round(s.y));
      }
    }
    g.restore();
  }

  private drawPathBrackets(g: CanvasRenderingContext2D, p: Project, pal: StagePaint): void {
    if (!p.selection.size || !this.engine.view.edges) return;
    const doc = p.doc, v = this.sv;
    for (const id of topObjects(doc, p.selection)) {
      const n = findNode(doc, id);
      if (n?.kind !== 'text' || n.mode !== 'path') continue;
      const br = pathBrackets(n);
      if (!br) continue;
      const color = layerOf(doc, n.id)?.color || pal.layer, over = !n.next && layoutText(n).overflow >= 0;
      g.save();
      g.lineWidth = 1.5; g.strokeStyle = color; g.lineCap = 'round';
      const dir = (b: { p: Pt; t: Pt }): Pt => { const s = v.toScreen(b.p), u = v.toScreen(b.p.x + b.t.x, b.p.y + b.t.y), l = Math.hypot(u.x - s.x, u.y - s.y) || 1; return { x: (u.x - s.x) / l, y: (u.y - s.y) / l }; };
      const seg = (b0: { p: Pt; t: Pt }, a0: number, a1: number, foot: number): void => {
        const b = { p: b0.p, t: dir(b0) }, s = v.toScreen(b.p.x, b.p.y), nx = -b.t.y, ny = b.t.x;
        g.beginPath(); g.moveTo(s.x - nx * a0, s.y - ny * a0); g.lineTo(s.x - nx * a1, s.y - ny * a1);
        if (foot) g.lineTo(s.x - nx * a1 + b.t.x * foot, s.y - ny * a1 + b.t.y * foot);
        g.stroke();
      };
      seg(br.start, 0, 16, 5); seg(br.end, 0, 16, -5); seg(br.centre, -10, 10, 0);
      if (over) {
        const et = dir(br.end), s = v.toScreen(br.end.p.x, br.end.p.y), nx = -et.y, ny = et.x, c = { x: Math.round(s.x - nx * 24 + et.x * 8) + 0.5, y: Math.round(s.y - ny * 24 + et.y * 8) + 0.5 };
        g.lineWidth = 1; g.fillStyle = pal.handle; g.strokeStyle = pal.danger;
        g.fillRect(c.x - 4, c.y - 4, 8, 8); g.strokeRect(c.x - 4, c.y - 4, 8, 8);
        g.beginPath(); g.moveTo(c.x - 2.5, c.y); g.lineTo(c.x + 2.5, c.y); g.moveTo(c.x, c.y - 2.5); g.lineTo(c.x, c.y + 2.5); g.stroke();
      }
      g.restore();
    }
  }

  private drawTextPorts(g: CanvasRenderingContext2D, p: Project, pal: StagePaint): void {
    if (!p.selection.size || !this.engine.view.edges) return;
    const doc = p.doc, v = this.sv;
    const sel = topObjects(doc, p.selection).map((id) => findNode(doc, id)).filter((n): n is TextNode => n?.kind === 'text' && n.mode === 'area' && !!n.frame);
    if (!sel.length) return;
    const chains = threadChains(doc), shown = new Map<string, TextNode>();
    for (const t of sel) { const c = chains.find((ch) => ch.some((x) => x.id === t.id)); for (const x of c ?? [t]) shown.set(x.id, x); }
    const port = (n: TextNode, out: boolean): Pt => { const q = framePort(n, out), s = v.toScreen(q.x, q.y); return { x: Math.round(s.x) + 0.5, y: Math.round(s.y + (out ? -10 : 10)) + 0.5 }; };
    const pointed = new Set([...shown.values()].map((n) => n.next).filter((x): x is string => !!x));
    g.save();
    g.lineWidth = 1;
    if (this.engine.view.threads) {
      for (const n of shown.values()) {
        const nx = n.next ? shown.get(n.next) : null;
        if (!nx) continue;
        const a = port(n, true), b = port(nx, false);
        g.strokeStyle = layerOf(doc, n.id)?.color || pal.layer;
        g.beginPath(); g.moveTo(a.x, a.y); g.lineTo(b.x, b.y); g.stroke();
      }
    }
    for (const n of shown.values()) {
      const color = layerOf(doc, n.id)?.color || pal.layer, over = !n.next && layoutText(n).overflow >= 0;
      for (const out of [false, true]) {
        const c = port(n, out);
        g.fillStyle = pal.handle; g.strokeStyle = out && over ? pal.danger : color;
        g.fillRect(c.x - 4, c.y - 4, 8, 8); g.strokeRect(c.x - 4, c.y - 4, 8, 8);
        g.beginPath();
        if (out && over) { g.moveTo(c.x - 2.5, c.y); g.lineTo(c.x + 2.5, c.y); g.moveTo(c.x, c.y - 2.5); g.lineTo(c.x, c.y + 2.5); g.stroke(); }
        else if (out ? !!n.next : pointed.has(n.id)) { g.fillStyle = color; g.moveTo(c.x - 2, c.y - 2.5); g.lineTo(c.x + 2.5, c.y); g.lineTo(c.x - 2, c.y + 2.5); g.closePath(); g.fill(); }
      }
    }
    g.restore();
  }

  private drawSelection(g: CanvasRenderingContext2D, p: Project, pal: StagePaint): void {
    if (!p.selection.size) return;
    const doc = p.doc, v = this.sv, vw = this.engine.view;
    const ids = topObjects(doc, p.selection);
    if (vw.edges) {
      let anchorBudget = 6000;
      for (const id of ids) {
        const n = findNode(doc, id);
        if (!n) continue;
        const color = layerOf(doc, id)?.color || pal.layer;
        g.save();
        g.setTransform(v.zoom * this.dpr, 0, 0, v.zoom * this.dpr, v.m[4] * this.dpr, v.m[5] * this.dpr);
        g.lineWidth = 1 / v.zoom;
        g.strokeStyle = color;
        this.traceEdges(g, n);
        g.restore();
        anchorBudget = this.drawAnchors(g, p, n, color, pal, anchorBudget);
      }
    }
    const t = this.engine.tool;
    if (vw.boundingBox && (t === 'selection' || t === 'freeTransform' || t === 'scale') && !p.anchors.size) {
      const f = this.engine.selectionFrame();
      if (f) {
        const color = layerOf(doc, ids[ids.length - 1])?.color || pal.layer;
        if (!f.angle && !this.A[1] && !this.A[2]) drawBox(g, v.toScreen(f.local.x, f.local.y), v.toScreen(f.local.x + f.local.w, f.local.y + f.local.h), color, pal.handle);
        else drawFrame(g, f.corners.map((c) => v.toScreen(c.x, c.y)), color, pal.handle);
      }
    }
  }

  private traceEdges(g: CanvasRenderingContext2D, n: VNode): void {
    switch (n.kind) {
      case 'path': g.stroke(cachedPath(n.d)); break;
      case 'compound': for (const c of n.children) g.stroke(cachedPath(c.d)); break;
      case 'group': case 'layer': case 'blend': case 'repeat': for (const c of n.children) if (!c.hidden) this.traceEdges(g, c); break;
      case 'envelope': {
        const d = this.engine.doc as Doc;
        if (n.editContents) { const fr = envelopeFrame(d, n), z = Math.max(1e-6, g.getTransform().a / this.dpr); g.save(); g.setLineDash([4 / z, 3 / z]); g.strokeRect(fr.x, fr.y, fr.w, fr.h); g.restore(); for (const c of n.children) if (!c.hidden) this.traceEdges(g, c); }
        else g.stroke(cachedPath(envelopeGrid(d, n)));
        break;
      }
      case 'mesh': { const b = geomBounds(this.engine.doc as Doc, n); g.strokeRect(b.x, b.y, b.w, b.h); break; }
      case 'text': {
        if (n.mode === 'area' && n.framePath) g.stroke(cachedPath(transformPath(n.framePath, n.xf)));
        else if (n.mode === 'area' && n.frame) { const f = n.frame, c = [[f.x, f.y], [f.x + f.w, f.y], [f.x + f.w, f.y + f.h], [f.x, f.y + f.h]].map(([x, y]) => apply(n.xf, x, y)); g.beginPath(); c.forEach((q, i) => (i ? g.lineTo(q.x, q.y) : g.moveTo(q.x, q.y))); g.closePath(); g.stroke(); }
        else if (n.mode === 'path' && n.path) g.stroke(cachedPath(n.path));
        const lay = layoutText(n), m = n.xf;
        g.beginPath();
        for (const l of lay.lines) {
          if (n.mode === 'path') continue;
          const [p0, p1] = lineBaseline(lay, l), a = apply(m, p0.x, p0.y), b = apply(m, p1.x, p1.y);
          g.moveTo(a.x, a.y); g.lineTo(b.x, b.y);
        }
        g.stroke();
        break;
      }
      case 'image': case 'symbol': {
        const r = n.kind === 'image' ? { x: 0, y: 0, w: n.w, h: n.h } : null;
        if (r) { g.save(); g.transform(...n.xf); g.lineWidth /= Math.max(1e-6, Math.hypot(n.xf[0], n.xf[1])); g.strokeRect(r.x, r.y, r.w, r.h); g.moveTo(0, 0); g.lineTo(r.w, r.h); g.moveTo(r.w, 0); g.lineTo(0, r.h); g.stroke(); g.restore(); }
        else { const b = geomBounds(this.engine.doc as Doc, n); g.strokeRect(b.x, b.y, b.w, b.h); }
        break;
      }
      default: { const d = ownLine(n); if (d) g.stroke(cachedPath(d)); }
    }
  }

  private drawAnchors(g: CanvasRenderingContext2D, p: Project, n: VNode, color: string, pal: StagePaint, budget: number): number {
    const paths: Array<{ id: string; d: PathData }> = [];
    const collect = (x: VNode): void => {
      if (x.kind === 'path') paths.push({ id: x.id, d: x.d });
      else if (x.kind === 'compound') for (const c of x.children) paths.push({ id: c.id, d: c.d });
      else if (x.kind === 'group' || x.kind === 'blend') { for (const c of x.children) if (!c.hidden) collect(c); }
      else if (x.kind === 'text' && x.mode === 'path' && x.path) paths.push({ id: x.id, d: x.path });
      else if (p.anchors.has(x.id)) { const d = ownLine(x); if (d) paths.push({ id: x.id, d }); }
    };
    collect(n);
    const v = this.sv, arms: number[][] = [], nodes: number[][] = [];
    g.save();
    g.lineWidth = 1;
    for (const { id, d } of paths) {
      const set = p.anchors.get(id) ?? p.anchors.get(n.id) ?? null, direct = !!set;
      for (let s = 0; s < d.length; s++) {
        const pts = d[s].pts;
        for (let i = 0; i < pts.length; i++) {
          if (budget-- <= 0) { g.restore(); return 0; }
          const a = pts[i], idx = flatIndex(d, s, i), on = !direct || set.has(idx) || set.has(-1);
          const sa = v.toScreen(a.x, a.y), side = (q: PathData[number]['pts'][number] | undefined): number => { if (!q || q === a) return Infinity; const t = v.toScreen(q.x, q.y); return Math.hypot(t.x - sa.x, t.y - sa.y); };
          const gap = Math.min(side(pts[i - 1]), side(pts[i + 1])), r = direct ? (set.has(idx) ? anchorUi.node * anchorUi.scale : nodeSize(gap)) : 3 * anchorUi.scale;
          if (direct && on) {
            const hr = (r / anchorUi.node) * anchorUi.handle;
            if (hasIn(a)) { const h = v.toScreen(a.ix, a.iy); arms.push([sa.x, sa.y, h.x, h.y, hr]); }
            if (hasOut(a)) { const h = v.toScreen(a.ox, a.oy); arms.push([sa.x, sa.y, h.x, h.y, hr]); }
          }
          nodes.push([sa.x, sa.y, r, on ? 1 : 0]);
        }
      }
    }
    // the handles' lines under every point, the handles over them, so that a near point hides no handle
    g.strokeStyle = color;
    if (arms.length) { g.beginPath(); for (const [x, y, hx, hy] of arms) { g.moveTo(x, y); g.lineTo(hx, hy); } g.stroke(); }
    for (const [x, y, r, on] of nodes) {
      const w = Math.max(4, Math.round(r * 2)), l = Math.round(x - w / 2), t = Math.round(y - w / 2);
      g.fillStyle = on ? color : pal.handle;
      g.fillRect(l, t, w, w);
      g.strokeRect(l + 0.5, t + 0.5, w - 1, w - 1);
    }
    for (const [, , hx, hy, r] of arms) handleRound(g, hx, hy, r, color);
    g.restore();
    return budget;
  }

  private pointer(e: MouseEvent, clicks = 0): ToolPointer {
    const [lx, ly] = this.fm.local(e), screen = { x: lx, y: ly };
    const pen = 'pointerType' in e && (e as PointerEvent).pointerType === 'pen';
    const doc = this.engine.current ? this.sv.toDoc(screen) : screen;
    return { doc, raw: doc, screen, button: e.button, shift: e.shiftKey, alt: e.altKey, mod: isMac ? e.metaKey : e.ctrlKey, clicks, pressure: pen ? Math.min(1, Math.max(0, (e as PointerEvent).pressure)) : 1 };
  }

  private bindRuler(r: HTMLCanvasElement, vertical: boolean): void {
    let id: number | null = null;
    const at = (e: PointerEvent): { doc: Pt; inside: boolean } => {
      const b = this.rect ?? this.host.getBoundingClientRect(), sx = e.clientX - b.left, sy = e.clientY - b.top;
      const doc = this.engine.current ? this.sv.toDoc(sx, sy) : { x: sx, y: sy };
      return { doc, inside: sx >= 0 && sy >= 0 && sx <= b.width && sy <= b.height && (vertical ? sx > RULER : sy > RULER) };
    };
    r.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || !this.engine.current || this.engine.view.guidesLocked) return;
      e.preventDefault();
      r.setPointerCapture(e.pointerId);
      id = e.pointerId;
      const p = at(e).doc;
      this.draft = { vertical, pos: vertical ? p.x : p.y, id: null };
      this.queue(false, true);
    });
    r.addEventListener('pointermove', (e) => {
      if (id !== e.pointerId || !this.draft) return;
      const p = this.snapGuide(at(e).doc);
      this.draft.pos = vertical ? p.x : p.y;
      this.queue(false, true);
    });
    const end = (e: PointerEvent, cancel: boolean): void => {
      if (id !== e.pointerId) return;
      id = null;
      const d = this.draft, where = at(e);
      this.draft = null;
      if (!cancel && d && where.inside) { if (!this.engine.view.guides) this.engine.setView({ guides: true }); this.engine.addGuide(vertical, d.pos); }
      else this.queue(false, true);
    };
    r.addEventListener('pointerup', (e) => end(e, false));
    r.addEventListener('pointercancel', (e) => end(e, true));
  }

  private snapGuide(p: Pt): Pt {
    const pr = this.engine.current;
    if (!pr || !this.engine.view.snapPoint) return p;
    return this.snap(p).p;
  }

  private guideAt(screen: Pt): string | null {
    const p = this.engine.current;
    if (!p || !this.engine.view.guides || this.engine.view.guidesLocked) return null;
    const v = this.sv, q = v.toDoc(screen);
    for (let i = p.doc.guides.length - 1; i >= 0; i--) {
      const x = p.doc.guides[i];
      if (Math.abs((x.vertical ? q.x : q.y) - x.pos) * v.zoom <= 3) return x.id;
    }
    return null;
  }

  /** The ruler guide a press at `p` would drag: with a selection tool, over any object, but under the tool’s own handles. */
  private guideUnder(p: ToolPointer): Guide | null {
    const t = this.engine.tool, id = t === 'selection' || t === 'direct' ? this.guideAt(p.screen) : null;
    if (!id || this.tool()?.grips?.(this.ctx, p)) return null;
    return this.engine.current?.doc.guides.find((x) => x.id === id) ?? null;
  }

  docPoint(clientX: number, clientY: number): Pt | null {
    const r = this.rect ?? this.host.getBoundingClientRect();
    const v = this.engine.current?.viewport;
    if (!v || clientX < r.left || clientY < r.top || clientX > r.right || clientY > r.bottom) return null;
    if (this.standalone) { const [x, y] = this.fm.local({ clientX, clientY }); return this.sv.toDoc(x, y); }
    return this.sv.toDoc(clientX - r.left, clientY - r.top);
  }

  private setCursor(c: string): void {
    if (c === this.cursor) return;
    this.cursor = c;
    this.overlay.style.cursor = c;
  }

  private updateCursor(p: ToolPointer | null = this.hover): void {
    const guide = p && this.dragId === null && !this.space ? this.guideUnder(p) : null;
    if (!this.engine.current) this.setCursor('default');
    else if (this.panLast) this.setCursor('grabbing');
    else if (this.space) this.setCursor('grab');
    else if (guide) this.setCursor(guide.vertical ? 'ew-resize' : 'ns-resize');
    else this.setCursor(this.tool()?.cursor?.(this.ctx, p) ?? 'default');
  }

  setSpace(on: boolean): void {
    if (this.space === on) return;
    this.space = on;
    this.updateCursor();
  }

  get busy(): boolean { return this.dragId !== null; }

  toolKeydown(e: KeyboardEvent): boolean { return this.tool()?.keydown?.(this.ctx, e) ?? false; }

  cancelTool(): void { this.tool()?.cancel?.(this.ctx); this.engine.clearOverlay(); }

  private bindTouch(): void {
    const o = this.overlay, touches = new Map<number, { x: number; y: number; x0: number; y0: number; t: number }>();
    let g: { d0: number; a0: number; mx: number; my: number; z0: number; r0: number; turning: boolean; t0: number; moved: boolean; fingers: number } | null = null;
    const box = (): DOMRect => this.rect ?? this.host.getBoundingClientRect();
    const local = (e: PointerEvent): Pt => { const r = box(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
    const pair = (): { d: number; ang: number; mx: number; my: number } => {
      const [a, b] = [...touches.values()];
      return { d: Math.hypot(b.x - a.x, b.y - a.y), ang: Math.atan2(b.y - a.y, b.x - a.x), mx: (a.x + b.x) / 2, my: (a.y + b.y) / 2 };
    };
    const baseline = (): void => {
      if (!g || touches.size !== 2) return;
      const v = this.engine.current?.viewport, q2 = pair();
      Object.assign(g, { d0: q2.d, a0: q2.ang, mx: q2.mx, my: q2.my, z0: v?.zoom ?? 1, r0: v?.rotation ?? 0, turning: false });
    };
    o.addEventListener('pointerdown', (e) => {
      if (e.pointerType !== 'touch') return;
      const p = local(e);
      touches.set(e.pointerId, { ...p, x0: p.x, y0: p.y, t: performance.now() });
      if (touches.size < 2 && !g) return;
      e.stopImmediatePropagation(); e.preventDefault();
      if (!g) {
        if (this.dragId !== null) {
          const id = this.dragId;
          this.dragId = null; this.panLast = null; this.draft = null; this.tool()?.cancel?.(this.ctx);
          if (o.hasPointerCapture(id)) o.releasePointerCapture(id);
        }
        const all = [...touches.values()];
        g = { d0: 1, a0: 0, mx: 0, my: 0, z0: 1, r0: 0, turning: false, t0: Math.min(...all.map((f) => f.t)), moved: all.some((f) => Math.hypot(f.x - f.x0, f.y - f.y0) > 10), fingers: touches.size };
        baseline();
      } else { g.fingers = Math.max(g.fingers, touches.size); baseline(); }
      o.setPointerCapture(e.pointerId);
    }, true);
    const step = (e: PointerEvent): void => {
      const t = touches.get(e.pointerId);
      if (!t || !g) return;
      const p = local(e);
      t.x = p.x; t.y = p.y;
      if (Math.hypot(t.x - t.x0, t.y - t.y0) > 10) g.moved = true;
      const v = this.engine.current?.viewport;
      if (touches.size !== 2 || !v) return;
      const q2 = pair(), r = box();
      const dx = q2.mx - g.mx, dy = q2.my - g.my, ra = (-v.rotation * Math.PI) / 180;
      g.mx = q2.mx; g.my = q2.my;
      this.engine.pan(dx * Math.cos(ra) - dy * Math.sin(ra), dx * Math.sin(ra) + dy * Math.cos(ra));
      this.engine.zoomTo(g.z0 * (q2.d / Math.max(1, g.d0)), Stage.unturn(q2.mx, q2.my, r.width, r.height, this.engine.current?.viewport.rotation ?? 0));
      const turn = ((q2.ang - g.a0) * 180) / Math.PI, wrapped = ((turn + 540) % 360) - 180;
      if (!g.turning && Math.abs(wrapped) > 10) g.turning = true;
      if (g.turning) this.engine.setViewRotation(g.r0 + wrapped);
    };
    o.addEventListener('pointermove', (e) => {
      if (e.pointerType !== 'touch' || !touches.has(e.pointerId)) return;
      if (!g) { const t = touches.get(e.pointerId), p = local(e); if (t) { t.x = p.x; t.y = p.y; } return; }
      e.stopImmediatePropagation();
      step(e);
    }, true);
    const lift = (e: PointerEvent): void => {
      if (e.pointerType !== 'touch' || !touches.has(e.pointerId)) return;
      if (g && e.type === 'pointerup') step(e);
      touches.delete(e.pointerId);
      if (!g) return;
      e.stopImmediatePropagation();
      if (o.hasPointerCapture(e.pointerId)) o.releasePointerCapture(e.pointerId);
      if (touches.size === 0) {
        if (!g.moved && performance.now() - g.t0 < 350 && e.type === 'pointerup') { if (g.fingers === 2) this.fm.undo(); else if (g.fingers === 3) this.fm.redo(); }
        g = null;
      } else baseline();
    };
    o.addEventListener('pointerup', lift, true);
    o.addEventListener('pointercancel', lift, true);
  }

  private bindPointer(): void {
    const o = this.overlay;
    o.addEventListener('pointerdown', (e) => {
      if (this.dragId !== null || !this.engine.current) return;
      const active = document.activeElement;
      if (active instanceof HTMLElement && active !== document.body && !active.closest('.cv-text-editor')) active.blur();
      e.preventDefault();
      const p = this.pointer(e, e.detail);
      if (e.button === 1 || (e.button === 0 && this.space)) {
        o.setPointerCapture(e.pointerId);
        this.dragId = e.pointerId;
        this.panLast = p.screen;
        this.updateCursor(p);
        return;
      }
      if (e.button !== 0) return;
      const now = this.tool();
      if (now && this.fm.blocked?.(now, p)) return;
      o.setPointerCapture(e.pointerId);
      this.dragId = e.pointerId;
      const gd = this.guideUnder(p);
      if (gd) { this.draft = { vertical: gd.vertical, pos: gd.pos, id: gd.id, press: p }; this.queue(false, true); return; }
      try { this.tool()?.down?.(this.ctx, p); } catch (err) { console.error(err); this.engine.notice(String(err), 'error'); }
      this.updateCursor(p);
    });
    o.addEventListener('pointermove', (e) => {
      const p0 = this.pointer(e);
      this.onPointerDoc?.(this.engine.current ? p0.doc : null);
      if (this.dragId === e.pointerId) {
        if (this.panLast) {
          this.engine.pan(p0.screen.x - this.panLast.x, p0.screen.y - this.panLast.y);
          this.panLast = p0.screen;
          return;
        }
        const gd = this.draft, from = gd?.press;
        if (gd && gd.id) {
          if (!gd.moved && from && Math.hypot(p0.screen.x - from.screen.x, p0.screen.y - from.screen.y) < 3) return;
          gd.moved = true;
          const q2 = this.snapGuide(p0.doc);
          gd.pos = gd.vertical ? q2.x : q2.y;
          this.queue(false, true);
          return;
        }
        const t = this.tool();
        if (!t?.move) return;
        const events = typeof e.getCoalescedEvents === 'function' ? e.getCoalescedEvents() : [];
        try { for (const ev of events.length > 1 ? events : [e]) t.move(this.ctx, this.pointer(ev)); } catch (err) { console.error(err); }
        return;
      }
      if (this.dragId !== null) return;
      this.hover = p0;
      try { this.tool()?.hover?.(this.ctx, this.guideUnder(p0) ? null : p0); } catch (err) { console.error(err); }
      this.updateCursor(p0);
      if (this.engine.view.rulers) this.queue(false, true);
    });
    const finish = (e: PointerEvent, cancel: boolean): void => {
      if (this.dragId !== e.pointerId) return;
      this.dragId = null;
      if (o.hasPointerCapture(e.pointerId)) o.releasePointerCapture(e.pointerId);
      const p = this.pointer(e);
      if (this.panLast) { this.panLast = null; this.updateCursor(p); return; }
      const gd = this.draft;
      if (gd && gd.id) {
        this.draft = null;
        this.engine.clearOverlay();
        const off = p.screen.x < 0 || p.screen.y < 0 || p.screen.x > this.hostW || p.screen.y > this.hostH;
        const onRuler = this.engine.view.rulers && (gd.vertical ? p.screen.x < RULER : p.screen.y < RULER);
        if (cancel) this.queue(false, true);
        else if (!gd.moved && gd.press) {
          const t = this.tool();
          try { t?.down?.(this.ctx, gd.press); t?.up?.(this.ctx, p); } catch (err) { console.error(err); this.engine.notice(String(err), 'error'); }
          this.engine.clearOverlay();
          this.queue(false, true);
          this.updateCursor(p);
        } else if (off || onRuler) this.engine.removeGuide(gd.id);
        else this.engine.moveGuide(gd.id, gd.pos);
        return;
      }
      const t = this.tool();
      try { if (cancel) t?.cancel?.(this.ctx); else t?.up?.(this.ctx, p); } catch (err) { console.error(err); this.engine.notice(String(err), 'error'); }
      this.engine.clearOverlay();
      this.updateCursor(p);
    };
    o.addEventListener('pointerup', (e) => finish(e, false));
    o.addEventListener('pointercancel', (e) => finish(e, true));
    o.addEventListener('lostpointercapture', (e) => finish(e, true));
    o.addEventListener('dblclick', (e) => {
      if (!this.engine.current) return;
      try { this.tool()?.dblclick?.(this.ctx, this.pointer(e, 2)); } catch (err) { console.error(err); }
    });
    o.addEventListener('pointerleave', () => {
      if (this.dragId !== null) return;
      this.hover = null;
      this.onPointerDoc?.(null);
      this.tool()?.hover?.(this.ctx, null);
      this.queue(false, true);
    });
    o.addEventListener('contextmenu', (e) => e.preventDefault());
  }
}

export function drawBox(g: CanvasRenderingContext2D, a: Pt, b: Pt, color: string, fill: string): void {
  const x0 = Math.round(Math.min(a.x, b.x)) + 0.5, y0 = Math.round(Math.min(a.y, b.y)) + 0.5, x1 = Math.round(Math.max(a.x, b.x)) + 0.5, y1 = Math.round(Math.max(a.y, b.y)) + 0.5;
  g.save();
  g.lineWidth = 1;
  g.strokeStyle = color;
  g.strokeRect(x0, y0, x1 - x0, y1 - y0);
  g.fillStyle = fill;
  for (const [x, y] of boxHandles({ x: x0, y: y0, w: x1 - x0, h: y1 - y0 })) { g.fillRect(x - 3, y - 3, 6, 6); g.strokeRect(x - 3, y - 3, 6, 6); }
  g.restore();
}

export function drawFrame(g: CanvasRenderingContext2D, c: Pt[], color: string, fill: string): void {
  const m = (a: Pt, b: Pt): Pt => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
  g.save();
  g.lineWidth = 1;
  g.strokeStyle = color;
  g.beginPath(); c.forEach((q, i) => (i ? g.lineTo(q.x, q.y) : g.moveTo(q.x, q.y))); g.closePath(); g.stroke();
  g.fillStyle = fill;
  for (const h of [c[0], m(c[0], c[1]), c[1], m(c[1], c[2]), c[2], m(c[2], c[3]), c[3], m(c[3], c[0])]) { const x = Math.round(h.x) + 0.5, y = Math.round(h.y) + 0.5; g.fillRect(x - 3, y - 3, 6, 6); g.strokeRect(x - 3, y - 3, 6, 6); }
  g.restore();
}

/** The canvases and welcome slot a Stage host element holds. */
export function stageMarkup(): string {
  return '<canvas class="cv-scene"></canvas><canvas class="cv-overlay-canvas"></canvas><canvas class="cv-ruler-h" hidden></canvas><canvas class="cv-ruler-v" hidden></canvas><div class="cv-welcome" hidden></div>';
}

export function boxHandles(r: Rect): Array<[number, number]> {
  const cx = r.x + r.w / 2, cy = r.y + r.h / 2, x1 = r.x + r.w, y1 = r.y + r.h;
  return [[r.x, r.y], [cx, r.y], [x1, r.y], [x1, cy], [x1, y1], [cx, y1], [r.x, y1], [r.x, cy]];
}

export function traceDoc(g: CanvasRenderingContext2D, d: PathData): void { tracePath(g, d); }
