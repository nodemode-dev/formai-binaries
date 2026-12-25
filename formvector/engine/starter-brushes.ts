// The brushes a new document starts with. Apart from brushes.ts, which needs the path engine to draw them, so that an
// app can give them to documents of its own without loading it.
import { anchor, ellipsePath, rectPath, starPath } from './geometry';
import { BLACK, solid } from './paint';
import type { BrushDef, VNode } from './types';

export function defaultBrushes(newId: (p: string) => string): BrushDef[] {
  const leaf: VNode = { id: newId('b'), kind: 'path', d: [{ closed: true, pts: [anchor(0, 0, 0, 0, 10, -8), anchor(40, 0, 30, -8, 30, 8), ] }], rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [{ kind: 'fill', paint: solid(BLACK), opacity: 1, blend: 'normal', visible: true, effects: [] }], effects: [] } };
  const dot: VNode = { id: newId('b'), kind: 'path', d: ellipsePath(0, 0, 10, 10), rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [{ kind: 'fill', paint: solid(BLACK), opacity: 1, blend: 'normal', visible: true, effects: [] }], effects: [] } };
  const star: VNode = { id: newId('b'), kind: 'path', d: starPath(5, 5, 5, 2, 5), rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [{ kind: 'fill', paint: solid(BLACK), opacity: 1, blend: 'normal', visible: true, effects: [] }], effects: [] } };
  const taper: VNode = { id: newId('b'), kind: 'path', d: [{ closed: true, pts: [anchor(0, 5), anchor(10, 0, 4, 0, 60, 0), anchor(100, 5), anchor(10, 10, 60, 10, 4, 10)] }], rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [{ kind: 'fill', paint: solid(BLACK), opacity: 1, blend: 'normal', visible: true, effects: [] }], effects: [] } };
  const tile: VNode = { id: newId('b'), kind: 'group', clip: false, opacity: 1, blend: 'normal', ap: { items: [], effects: [] }, children: [
    { id: newId('b'), kind: 'path', d: rectPath(0, 0, 12, 4), rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [{ kind: 'fill', paint: solid(BLACK), opacity: 1, blend: 'normal', visible: true, effects: [] }], effects: [] } },
    { id: newId('b'), kind: 'path', d: rectPath(14, 0, 4, 4), rule: 'nonzero', opacity: 1, blend: 'normal', ap: { items: [{ kind: 'fill', paint: solid(BLACK), opacity: 1, blend: 'normal', visible: true, effects: [] }], effects: [] } },
  ] };
  return [
    { id: newId('br'), name: '3 pt. Round', brush: { type: 'calligraphic', angle: 0, roundness: 100, size: 3 }, colorize: 'none' },
    { id: newId('br'), name: '5 pt. Flat', brush: { type: 'calligraphic', angle: 30, roundness: 25, size: 5 }, colorize: 'none' },
    { id: newId('br'), name: 'Ink Taper', brush: { type: 'art', art: taper, stretch: true, flip: false, width: 100 }, colorize: 'tints' },
    { id: newId('br'), name: 'Leaf Art', brush: { type: 'art', art: leaf, stretch: true, flip: false, width: 100 }, colorize: 'tints' },
    { id: newId('br'), name: 'Dot Scatter', brush: { type: 'scatter', art: dot, size: 60, spacing: 160, scatter: 0, rotation: 0, relative: false }, colorize: 'tints' },
    { id: newId('br'), name: 'Star Scatter', brush: { type: 'scatter', art: star, size: 80, spacing: 140, scatter: 60, rotation: 0, relative: true }, colorize: 'tints' },
    { id: newId('br'), name: 'Dash Dot Pattern', brush: { type: 'pattern', art: tile, spacing: 10, fit: 'stretch' }, colorize: 'tints' },
    { id: newId('br'), name: 'Round Bristle', brush: { type: 'bristle', shape: 'round_point', size: 7, length: 100, density: 50, thickness: 50, opacity: 75, stiffness: 50 }, colorize: 'none' },
  ];
}
