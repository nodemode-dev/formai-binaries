// Every import the extras make from the library core goes through this file.
export type { Anchor, Appearance, Color, Doc, FillItem, Gradient, Mat, NodeBase, Paint, PathData, PathNode, PatternDef, Pt, Rect, RGB, StrokeItem, StrokeNode, SubPath, Swatch, VNode } from '../engine/types';
export { registerNodeKind, type NodeKindModule } from '../engine/kinds';
export type { Engine } from '../engine';
export { allNodes, childrenOf, findNode, isLocked, isVisible, newId, updateNodes } from '../engine/doc';
export { anchor } from '../engine/geometry';
export { fill, NONE, rgb, solid, toRgb, tinted, sameColor, hex } from '../engine/paint';
export { registerTool, registerPanel, type ActKind, type OptionSpec, type PanelModule, type Tool, type ToolContext, type ToolPointer } from '../tools/registry';

import type { ActKind, PanelModule, Tool } from '../tools/registry';

export type ExtraTool = Tool & { acts: readonly ActKind[] };
export type ExtraPanel = PanelModule & { hint: string };
