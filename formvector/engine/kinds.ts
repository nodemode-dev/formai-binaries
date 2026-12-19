import type { Doc, Mat, PathData, PathNode, Pt, Rect, VNode } from './types';

export type KindPart = 'fill' | 'stroke' | 'edge';

export interface NodeKindModule<N extends VNode = VNode> {
  readonly kind: string;
  label?(n: N): string;
  asPath(n: N, doc: Doc | null): PathNode;
  render?(n: N, doc: Doc | null): VNode;
  transform(n: N, m: Mat): N;
  mapPoints?(n: N, f: (p: Pt) => Pt): N;
  bounds?(n: N, doc: Doc | null): Rect;
  hit?(n: N, p: Pt, tol: number, doc: Doc | null): KindPart | null;
  drawn?(n: N, guides: boolean): number;
  editPath?(n: N): PathData | null;
  withEditPath?(n: N, d: PathData): N;
  points?(n: N): Pt[];
  withPoints?(n: N, pts: Pt[]): N;
  migrate?(n: VNode, doc: Doc): N | null;
  toPath?(n: N, doc: Doc | null): PathNode | null;
}

const kinds = new Map<string, NodeKindModule>();

export function registerNodeKind<N extends VNode>(m: NodeKindModule<N>): () => void {
  kinds.set(m.kind, m as unknown as NodeKindModule);
  return () => { if (kinds.get(m.kind) === (m as unknown as NodeKindModule)) kinds.delete(m.kind); };
}
export const nodeKind = (kind: string): NodeKindModule | undefined => kinds.get(kind);
export const nodeKinds = (): NodeKindModule[] => [...kinds.values()];
export const isKindNode = (n: VNode | null | undefined): boolean => !!n && kinds.has(n.kind);

export type Lowering = (n: VNode, doc: Doc | null) => VNode | null;
const lowerings: Lowering[] = [];

export function registerLowering(f: Lowering): () => void {
  lowerings.push(f);
  return () => { const i = lowerings.indexOf(f); if (i >= 0) lowerings.splice(i, 1); };
}

export function lowerOther(n: VNode, doc: Doc | null): VNode | null {
  for (const f of lowerings) { const r = f(n, doc); if (r) return r; }
  return null;
}
export const hasLowerings = (): boolean => lowerings.length > 0;

export function lowerNode(n: VNode, doc: Doc | null): VNode {
  const k = kinds.get(n.kind);
  if (k) return k.render ? k.render(n, doc) : k.asPath(n, doc);
  return lowerOther(n, doc) ?? n;
}

const kidsOf = (n: VNode): VNode[] | null => ('children' in n && Array.isArray(n.children) ? (n.children as VNode[]) : null);

function lowerTree(n: VNode, doc: Doc, keep: (n: VNode) => boolean): VNode | null {
  const k = kinds.get(n.kind);
  if (k) return keep(n) ? (k.render ? k.render(n, doc) : k.asPath(n, doc)) : null;
  const other = lowerOther(n, doc);
  if (other) return other;
  let out = n;
  const ch = kidsOf(n);
  if (ch) {
    const next = ch.map((c) => lowerTree(c, doc, keep)).filter((c): c is VNode => !!c);
    if (next.length !== ch.length || next.some((c, i) => c !== ch[i])) out = { ...out, children: next } as VNode;
  }
  if (n.mask) { const art = lowerTree(n.mask.art, doc, keep); if (art && art !== n.mask.art) out = { ...out, mask: { ...n.mask, art } }; }
  return out;
}

export function lowerDoc(doc: Doc, opts: { guides?: boolean } = {}): Doc {
  if (!kinds.size && !lowerings.length) return doc;
  const keep = (n: VNode): boolean => (kinds.get(n.kind)?.drawn?.(n, !!opts.guides) ?? 1) > 0;
  const layers = doc.layers.map((l) => lowerTree(l, doc, keep) as typeof l);
  const symbols = doc.symbols.map((s) => { const art = lowerTree(s.art, doc, keep); return art && art !== s.art ? { ...s, art } : s; });
  const same = layers.every((l, i) => l === doc.layers[i]) && symbols.every((s, i) => s === doc.symbols[i]);
  return same ? doc : { ...doc, layers, symbols };
}

export const canConvertToPath = (n: VNode | null | undefined): boolean => !!n && !!kinds.get(n.kind)?.toPath;
export function convertToPath(n: VNode, doc: Doc | null): PathNode | null {
  return kinds.get(n.kind)?.toPath?.(n, doc) ?? null;
}

export function editPath(n: VNode): PathData | null {
  if (n.kind === 'path') return n.d;
  if (n.kind === 'text') return n.mode === 'path' && n.path ? n.path : null;
  return kinds.get(n.kind)?.editPath?.(n) ?? null;
}

export function withEditPath(n: VNode, d: PathData): VNode {
  if (n.kind === 'path') return { ...n, d, live: undefined };
  if (n.kind === 'text') return n.mode === 'path' ? { ...n, path: d } : n;
  const k = kinds.get(n.kind);
  return k?.withEditPath ? k.withEditPath(n, d) : n;
}

function migrateTree(n: VNode, doc: Doc): VNode {
  for (const k of kinds.values()) { const m = k.migrate?.(n, doc); if (m) return m; }
  const ch = kidsOf(n);
  if (!ch) return n;
  const next = ch.map((c) => migrateTree(c, doc));
  return next.some((c, i) => c !== ch[i]) ? ({ ...n, children: next } as VNode) : n;
}

export function migrateDoc(doc: Doc): Doc {
  if (![...kinds.values()].some((k) => k.migrate)) return doc;
  const layers = doc.layers.map((l) => migrateTree(l, doc) as typeof l);
  const symbols = doc.symbols.map((s) => { const art = migrateTree(s.art, doc); return art !== s.art ? { ...s, art } : s; });
  const same = layers.every((l, i) => l === doc.layers[i]) && symbols.every((s, i) => s === doc.symbols[i]);
  return same ? doc : { ...doc, layers, symbols };
}
