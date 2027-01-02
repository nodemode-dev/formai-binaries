export * from './engine';
export { registerTool, toolList, getTool, toolForShortcut, digitOf, dashed, toolHost, actsOf, kindsOf, canAct, toolsActingOn, registerPanel, panelList, getPanel } from './tools/registry';
export type { ActKind, Tool, ToolContext, ToolPointer, ToolVariant, ViewInfo, SnapAt, OptionSpec, PanelModule, Paint as ToolPaint } from './tools/registry';
export { TOOL_ACTS } from './tools/acts';
export { typing, setFontSource, families, stylesOf, aliasesOf, type TypingEditor, type TypeRequest, type FontSource } from './tools/host';
export { registerBuiltinTools } from './tools';
export { setDirectFalloff } from './tools/select';
export { CURSORS, cursorFor } from './ui/cursors';
export { VECTOR_ICONS } from './ui/icons-vector';
export { isMac } from './ui/platform';
export { VECTOR_LANGUAGES, LANGUAGE_ALIASES, isVectorLanguage, vectorLanguage, vectorStrings, type VectorLanguage } from './i18n';
export { vt, vtx, vf, vn, templateKey, setVectorText, useVectorLanguage, vectorTextLanguage, onVectorText, type TextVars } from './i18n/text';
export * as extras from './extras';
export { registerExtras } from './extras';
export * as kit from './ui/kit';
export { openVectorEditor, type VectorEditor, type VectorEditorOptions, type VectorEditorResult } from './ui/kit/embed';
export { exportRegion, exportSvg, importSvg, readSvg, type SvgImport, type SvgOptions } from './io/svg';

export const FORMVECTOR_VERSION = '0.10.0';
