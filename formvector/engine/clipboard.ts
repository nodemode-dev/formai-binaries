import type { Doc, VNode } from './types';

export interface ClipboardExt {
  readonly key: string;
  collect(doc: Doc, nodes: readonly VNode[]): unknown;
  merge(doc: Doc, data: unknown): Doc;
}

const exts = new Map<string, ClipboardExt>();

export function registerClipboardExt(x: ClipboardExt): () => void {
  exts.set(x.key, x);
  return () => { if (exts.get(x.key) === x) exts.delete(x.key); };
}

export function collectClipboardExt(doc: Doc, nodes: readonly VNode[]): Record<string, unknown> | undefined {
  let out: Record<string, unknown> | undefined;
  for (const x of exts.values()) {
    const v = x.collect(doc, nodes);
    if (v !== undefined) (out ??= {})[x.key] = v;
  }
  return out;
}

export function mergeClipboardExt(doc: Doc, data: Readonly<Record<string, unknown>> | undefined): Doc {
  if (!data) return doc;
  let out = doc;
  for (const [key, v] of Object.entries(data)) { const x = exts.get(key); if (x) out = x.merge(out, v); }
  return out;
}
