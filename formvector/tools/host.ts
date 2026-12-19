import type { Pt } from '../engine';
import type { ToolContext } from './registry';

export interface TypeRequest { id?: string; x?: number; y?: number; box?: { w: number; h: number }; path?: string; caret?: number; vertical?: boolean }

export interface TypingEditor {
  readonly active: boolean;
  dragging: boolean;
  range(): [number, number] | null;
  begin(r: TypeRequest & { mode?: 'point' | 'area' | 'path' }): void;
  end(): void;
  contains(p: Pt, tol: number): boolean;
  caretTo(p: Pt, extend: boolean): void;
  selectWord(p: Pt): void;
  selectAll(): void;
  overlay(ctx: ToolContext, g: CanvasRenderingContext2D): void;
}

export const typing: { editor: TypingEditor | null } = { editor: null };

export interface FontSource {
  families(): string[];
  stylesOf(family: string): string[];
  aliasesOf(family: string): string;
}

let fontSource: FontSource = { families: () => [], stylesOf: () => [], aliasesOf: () => '' };

export function setFontSource(source: FontSource): void { fontSource = source; }
export const families = (): string[] => fontSource.families();
export const stylesOf = (family: string): string[] => fontSource.stylesOf(family);
export const aliasesOf = (family: string): string => fontSource.aliasesOf(family);
