import type { BrushDef, Engine, NodeKind, Pt, Rect, RGB, ToolId, VNode } from '../engine';
import type { SnapLine } from '../engine/snap';
import { TOOL_ACTS } from './acts';

export type ActKind = NodeKind | 'shape' | 'canvas' | 'view';

export interface ToolPointer { doc: Pt; raw: Pt; screen: Pt; button: number; shift: boolean; alt: boolean; mod: boolean; clicks: number; pressure: number }
export interface ViewInfo { zoom: number; dpr: number; width: number; height: number; toScreen(p: Pt): Pt; toDoc(p: Pt): Pt }
export interface Paint { accent: string; handle: string; antsA: string; antsB: string; layer: string; smart: string; danger?: string }
export interface SnapAt { p: Pt; lines: SnapLine[]; label: string | null }
export interface ToolContext {
  engine: Engine;
  view(): ViewInfo;
  paint(): Paint;
  antsPhase(): number;
  snap(p: Pt, exclude?: Set<string>, opts?: { from?: Pt }): SnapAt;
  snapRect(r: Rect, exclude: Set<string>, ref?: Pt): { dx: number; dy: number };
  invalidateTargets(): void;
  redraw(): void;
  typeAt(detail: { id?: string; x?: number; y?: number; box?: { w: number; h: number }; path?: string; caret?: number; vertical?: boolean }): void;
  sample?(screen: Pt): RGB | null;
}

export type OptionSpec = (
  | { kind: 'title'; text: string }
  | { kind: 'segment'; label?: string; choices: ReadonlyArray<{ id: string; label: string; icon?: string }>; get: () => string; set: (id: string) => void }
  | { kind: 'range'; label: string; min: number; max: number; step?: number; unit?: string; get: () => number; set: (v: number) => void }
  | { kind: 'toggle'; label: string; get: () => boolean; set: (v: boolean) => void }
  | { kind: 'select'; label: string; choices: ReadonlyArray<{ id: string; label: string }>; get: () => string; set: (id: string) => void; live?: () => ReadonlyArray<{ id: string; label: string }>; search?: string; terms?: (id: string) => string }
  | { kind: 'readout'; label: string; get: () => string }
  | { kind: 'color'; label: string; get: () => RGB; set: (c: RGB) => void }
  | { kind: 'number'; label: string; min?: number; max?: number; step?: number; unit?: string; get: () => number | null; set: (v: number) => void }
  | { kind: 'button'; label: string; icon?: string; run: () => void; compact?: boolean }
  | { kind: 'tiles'; label: string; items: () => ReadonlyArray<{ id: string; label: string; svg: string }>; get: () => string; set: (id: string) => void; empty?: string }
) & { when?: () => boolean };

export interface ToolVariant { id: string; label: string; icon: string; active(): boolean; pick(): void }

export interface Tool {
  id: ToolId;
  label: string;
  group: string;
  order: number;
  shortcut?: string;
  acts?: readonly ActKind[];
  variants?(engine: Engine): readonly ToolVariant[];
  icon(engine: Engine): string;
  hint(engine: Engine): string;
  cursor?(ctx: ToolContext, p: ToolPointer | null): string;
  /** Whether a press at `p` goes on with work that is there (a path being drawn, text under the pointer) and starts no new mark. */
  continues?(ctx: ToolContext, p: ToolPointer): boolean;
  /** Whether a press at `p` takes a handle of the tool’s own, which goes ahead of a ruler guide in the same place. */
  grips?(ctx: ToolContext, p: ToolPointer): boolean;
  down?(ctx: ToolContext, p: ToolPointer): void;
  move?(ctx: ToolContext, p: ToolPointer): void;
  up?(ctx: ToolContext, p: ToolPointer): void;
  hover?(ctx: ToolContext, p: ToolPointer | null): void;
  dblclick?(ctx: ToolContext, p: ToolPointer): void;
  keydown?(ctx: ToolContext, e: KeyboardEvent): boolean;
  cancel?(ctx: ToolContext): void;
  activate?(ctx: ToolContext): void;
  deactivate?(ctx: ToolContext): void;
  overlay?(ctx: ToolContext, g: CanvasRenderingContext2D): void;
  options?(engine: Engine): OptionSpec[];
}

const tools = new Map<ToolId, Tool>();

type Handler = 'down' | 'move' | 'up' | 'dblclick' | 'keydown' | 'activate' | 'deactivate';
const HANDLERS: readonly Handler[] = ['down', 'move', 'up', 'dblclick', 'keydown', 'activate', 'deactivate'];

function scoped<A extends unknown[], R>(fn: ((ctx: ToolContext, ...a: A) => R) | undefined): ((ctx: ToolContext, ...a: A) => R) | undefined {
  return fn && ((ctx: ToolContext, ...a: A): R => ctx.engine.asTool(() => fn(ctx, ...a)));
}

function scopedOptions(spec: OptionSpec, e: Engine): OptionSpec {
  if ('run' in spec) { const run = spec.run; return { ...spec, run: () => e.asTool(run) }; }
  if ('set' in spec) { const set = spec.set as (v: never) => void; return { ...spec, set: (v: never) => e.asTool(() => set(v)) } as OptionSpec; }
  return spec;
}

export function editsAsTool(fn: (engine: Engine) => OptionSpec[]): (engine: Engine) => OptionSpec[] {
  return (e) => fn(e).map((s) => scopedOptions(s, e));
}

export function registerTool(tool: Tool): void {
  if (tools.has(tool.id)) throw new Error(`duplicate tool: ${tool.id}`);
  const guarded: Tool = { ...tool };
  for (const h of HANDLERS) (guarded as unknown as Record<Handler, unknown>)[h] = scoped(tool[h] as ((ctx: ToolContext, ...a: unknown[]) => unknown) | undefined);
  if (tool.options) guarded.options = editsAsTool(tool.options.bind(tool));
  tools.set(tool.id, guarded);
}
export const toolList = (): Tool[] => [...tools.values()].sort((a, b) => a.order - b.order);
export const getTool = (id: ToolId): Tool | undefined => tools.get(id);
export const toolForShortcut = (combo: string): Tool | undefined => toolList().find((t) => t.shortcut === combo);

export const actsOf = (id: ToolId): readonly ActKind[] => tools.get(id)?.acts ?? TOOL_ACTS[id] ?? [];
export const kindsOf = (n: VNode): ActKind[] => (n.kind === 'path' && n.live ? ['path', 'shape'] : [n.kind]);
export function canAct(id: ToolId, nodes: readonly VNode[]): boolean {
  const acts = actsOf(id);
  if (acts.includes('view') || acts.includes('canvas')) return true;
  return nodes.some((n) => kindsOf(n).some((k) => acts.includes(k)));
}
export const toolsActingOn = (nodes: readonly VNode[]): Tool[] => toolList().filter((t) => canAct(t.id, nodes));

export interface PanelModule {
  id: string;
  label: string;
  icon: string;
  acts: readonly ActKind[];
  shortcut?: string;
  order?: number;
  options(engine: Engine): OptionSpec[];
}

const panels = new Map<string, PanelModule>();

export function registerPanel(panel: PanelModule): void {
  if (panels.has(panel.id)) throw new Error(`duplicate panel: ${panel.id}`);
  panels.set(panel.id, panel);
}
export const panelList = (): PanelModule[] => [...panels.values()].sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
export const getPanel = (id: string): PanelModule | undefined => panels.get(id);

export function digitOf(e: KeyboardEvent): number | null {
  return e.code.startsWith('Digit') ? Number(e.code.slice(5)) : null;
}

export function dashed(ctx: ToolContext, g: CanvasRenderingContext2D, trace: () => void): void {
  const pal = ctx.paint(), phase = ctx.antsPhase();
  g.save();
  g.lineWidth = 1;
  g.setLineDash([4, 4]);
  g.beginPath();
  trace();
  g.strokeStyle = pal.antsB;
  g.lineDashOffset = -phase;
  g.stroke();
  g.strokeStyle = pal.antsA;
  g.lineDashOffset = -phase + 4;
  g.stroke();
  g.restore();
}

/** What the tools ask of the interface around them: a command by id, and the brushes the person keeps for every document. */
export const toolHost: { run(id: string): void; myBrushes(): ReadonlyArray<Omit<BrushDef, 'id'>> } = { run: () => undefined, myBrushes: () => [] };
