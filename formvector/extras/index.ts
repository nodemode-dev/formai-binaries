import { registerPanel, registerTool, type ExtraPanel, type ExtraTool } from './core';
import { EXTRA_ICONS } from './icons';
import { linkedPalettePanel } from './palette/panel';
import { magnetTool } from './magnet/tool';
import { vectorBrushTool } from './vbrush/tool';
import { closeGapTool, fillTool } from './fill/tool';
import { strokeEraserTool } from './erase/tool';
import { strokeActionsPanel } from './strokes/panel';
import { stylesPanel } from './styles/panel';
import './styles/clipboard';

export { EXTRA_ICONS } from './icons';
export { VBRUSH, isVStroke, vstrokeOf, makeVStroke, makeStroke, restroke, plainPath, strokeToAnchors, vstrokeToPath, strokeOutline, strokePath, centreLine, withCentreLine, withSamples, legacyStroke, strokeFromLegacy, setStrokeKind, strokeMode, brushIn, brushOut, type BrushNode, type VStroke } from './vbrush/node';
import { setStrokeKind } from './vbrush/node';
export { convertSelected, vectorBrushTool, brushSettings } from './vbrush/tool';
export { strokeRings, finishStroke, BRUSH_PRESETS } from './vbrush/outline';
export { magnetTool, magnetSettings, setMagnetRadius } from './magnet/tool';
export { magnetWeight, magnetGrab, magnetNode, magnetTargets, MAGNET_HALF, MAGNET_MIN, MAGNET_MAX } from './magnet/magnet';
export { linkedPalettePanel, partsFromSelection, stampFromSelection } from './palette/panel';
export { stylesPanel } from './styles/panel';
export { styleThumb, kindThumb } from './styles/thumb';
export { LINE_STYLE, lineStyleOf, styledLine, isLineStyle, FILL_STYLE, fillStyleOf, isFillStyle } from './styles/line';
export * from './palette/ops';
export { STYLES_KEY, stylesOf, styleById, addStyle, patchStyle, deleteStyle, applyStyle, applyFillStyle, fillsWith, styleUse, nodesUsingStyle } from './styles/store';
export { setDrawStyles, drawStyles, drawStyleById, type DrawStyleOf, type StyleUse } from './styles/list';
export { styleKinds, styleKind, registerStyleKind, setBoilFrame, enableLineBoil, lineBoilEnabled, boilKey, type BrushStyle, type StyleKind, type StampPart, type StampLook } from './styles/kinds';
export type { ExtraTool, ExtraPanel } from './core';
export { EXTRA_LANGUAGES, extraStrings } from './i18n';

export { fillTool, closeGapTool, fillSettings } from './fill/tool';
export { fillAt, fillAllIn, wallNodes, FILL_GAPS, type FillResult } from './fill/fill';
export { strokeActionsPanel, weldSelected, splitSelected, mergeSelected, convertToStrokes } from './strokes/panel';
export { smoothStroke, widthScaled, weldStrokes, splitStroke, pathToStroke, gapLine, makeGap, lineEnds } from './strokes/ops';

export { strokeEraserTool, eraserSettings, eraseAlong } from './erase/tool';
export { cutStroke, strokeTouched, ERASE_MODES, type EraseMode } from './erase/erase';

export const EXTRA_TOOLS: readonly ExtraTool[] = [vectorBrushTool, magnetTool];
export const EXTRA_PANELS: readonly ExtraPanel[] = [linkedPalettePanel, stylesPanel];
export const ALL_EXTRA_TOOLS: readonly ExtraTool[] = [vectorBrushTool, strokeEraserTool, magnetTool, fillTool, closeGapTool];
export const ALL_EXTRA_PANELS: readonly ExtraPanel[] = [linkedPalettePanel, stylesPanel, strokeActionsPanel];

const registered = new Set<string>();

export function registerExtras(icons?: Record<string, string>, opts: { set?: '0.1' | 'all'; strokeKind?: boolean } = {}): void {
  if (icons) Object.assign(icons, EXTRA_ICONS);
  if (opts.strokeKind !== undefined) setStrokeKind(opts.strokeKind);
  const all = opts.set === 'all';
  for (const t of all ? ALL_EXTRA_TOOLS : EXTRA_TOOLS) if (!registered.has(t.id)) { registered.add(t.id); registerTool(t); }
  for (const p of all ? ALL_EXTRA_PANELS : EXTRA_PANELS) if (!registered.has(p.id)) { registered.add(p.id); registerPanel(p); }
}
