import { childrenOf } from './doc';
import { firstFill, firstStroke, NONE, stroke } from './paint';
import { isLive } from './pathfinder';
import { textEpoch, textOutlineRuns } from './text';
import type { Paint, PathData, StrokeItem, TextNode, VNode } from './types';

type Kind = 'fill' | 'stroke';

const holds = (n: VNode): boolean => n.kind === 'layer' || n.kind === 'group' || n.kind === 'blend' || n.kind === 'repeat' || n.kind === 'envelope';

/** Whether a group or a layer draws fills and strokes of its own over what is in it. */
export function drawsOwn(n: VNode): boolean {
  if (n.kind !== 'layer' && n.kind !== 'group') return false;
  return !(n.clip && n.children.length > 1) && !(n.kind === 'group' && (!!n.livePaint || !!n.shaper || !!n.intertwine || isLive(n)));
}

/** Whether a group or a layer has a fill or stroke of its own that is drawn. Setting a fill or a stroke changes that one; without one it changes the objects inside. */
export const hasOwn = (n: VNode, kind: Kind): boolean => drawsOwn(n) && n.ap.items.some((i) => i.kind === kind);

/** The stroke an object shows: its own, or for a group that has none that of the first object inside that has one. */
export function strokeOf(n: VNode): StrokeItem | null {
  if (n.kind === 'text') { const st = n.spans[0]?.style; return st ? stroke(st.stroke, st.strokeWidth) : null; }
  if (!holds(n) || hasOwn(n, 'stroke')) return firstStroke(n.ap);
  for (const c of childrenOf(n) ?? []) { const s = c.hidden ? null : strokeOf(c); if (s) return s; }
  return null;
}

/** The fill an object shows, found as `strokeOf` finds the stroke. */
export function fillOf(n: VNode): Paint | null {
  if (n.kind === 'text') return n.spans[0]?.style.fill ?? null;
  if (!holds(n) || hasOwn(n, 'fill')) return firstFill(n.ap)?.paint ?? null;
  for (const c of childrenOf(n) ?? []) { const f = c.hidden ? null : fillOf(c); if (f) return f; }
  return null;
}

/** Whether there is nothing but type to take a stroke: type has a stroke color and weight, and none of the other stroke options. */
export const onlyType = (n: VNode): boolean => n.kind === 'text' || (holds(n) && !hasOwn(n, 'stroke') && !!childrenOf(n)?.length && (childrenOf(n) ?? []).every(onlyType));

interface OwnArt { epoch: number; d: PathData; type: TextNode[] }
const arts = new WeakMap<VNode, OwnArt>();

/** What a group's or a layer's own fills and strokes run along: `d`, the paths inside and the outlines of the type, and
 *  `type`, type whose font gives no outlines, painted as each of those fills and strokes, to be drawn after `d`. */
export function ownArt(n: VNode): OwnArt {
  const epoch = textEpoch(), kept = arts.get(n);
  if (kept && kept.epoch === epoch) return kept;
  const d: PathData = [], bare: TextNode[] = [];
  const collect = (x: VNode): void => {
    if (x.kind === 'path') d.push(...x.d);
    else if (x.kind === 'compound') x.children.forEach((c) => d.push(...c.d));
    else if (x.kind === 'text') { const runs = textOutlineRuns(x); if (runs) runs.forEach((r) => d.push(...r.d)); else bare.push(x); }
    else childrenOf(x)?.forEach(collect);
  };
  collect(n);
  const type = n.ap.items.flatMap((it, k) => (!it.visible || it.paint.type === 'none' ? [] : bare.map((t): TextNode => ({
    ...t, id: `${t.id}~own${k}`, opacity: it.opacity, blend: it.blend, mask: undefined, ap: { items: [], effects: it.effects },
    spans: t.spans.map((sp) => ({ ...sp, style: { ...sp.style, underline: false, strike: false, fill: it.kind === 'fill' ? it.paint : NONE, stroke: it.kind === 'stroke' ? it.paint : NONE, strokeWidth: it.kind === 'stroke' ? it.width : 0 } })),
  }))));
  const art: OwnArt = { epoch, d, type };
  arts.set(n, art);
  return art;
}
