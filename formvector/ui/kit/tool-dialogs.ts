import type { CornerSpec, Engine, Pt } from '../../engine';
import { CORNER_TYPES } from '../../engine/corners';
import { reflectAbout, rotateAbout, scaleAbout, shearAbout } from '../../engine/geometry';
import { firstCorner, setCornersOp } from '../../engine/ops/corner-ops';
import { transformNodes } from '../../engine/ops/objects';
import { UNIT_PT } from '../../engine';
import { toolHost } from '../../tools/registry';
import { pendingShape, shapeAt } from '../../tools/draw';
import { pendingGraph } from '../../tools/graph';
import { pivotIsSet, setPivot } from '../../tools/pivot';
import { toolOrigin } from '../../tools/transform';
import { askForm, type FieldValue } from './form-dialog';
import { kit } from './host';
import { GraphDataWindow } from './panels/graph-data';
import { GraphDesignDialog, graphColumnDialog, graphMarkerDialog, graphSizeDialog, graphTypeDialog } from './panels/graph-dialogs';
import { brushOptions, newBrush } from './panels/brushes';
import { defineGrid } from './panels/perspective-grid';
import { previewEdit } from './panels/preview-edit';
import { newLineStyle } from './style-dialog';
import { typing } from './text-editor';
import { editWidthPoint } from './width-point-dialog';

/**
 * What the library’s tools ask of the app through `toolHost.run`: FormPath’s exact-value dialogs (Rotate, Reflect,
 * Scale, Shear, Corners, a shape or graph of a typed size, a width point), the Graph Data window and Graph Type, New
 * Brush and Brush Options for the Paintbrush and New Style for the Vector Brush, and the Perspective Grid’s Define Grid, Attach, Release, Match Plane and Edit Text, so no tool button or gesture does nothing.
 */
export function hostToolCommands(engine: Engine, more: Record<string, () => void> = {}): Record<string, () => void> {
  const sel = (): boolean => !!engine.current?.selection.size;
  const xfo = (): Engine['xfOpts'] => engine.xfOpts;
  const centerOfSel = (): Pt => { const b = engine.selectionBounds(false); return b ? { x: b.x + b.w / 2, y: b.y + b.h / 2 } : { x: 0, y: 0 }; };
  let graphData: GraphDataWindow | null = null;
  const data = (id?: string): void => { graphData ??= new GraphDataWindow(engine); graphData.open(id); };

  async function transformDialog(kind: 'rotate' | 'scale' | 'reflect' | 'shear'): Promise<void> {
    if (!sel()) return;
    const ids = engine.targetIds(), o = toolOrigin(engine) ?? centerOfSel();
    const fields = {
      rotate: [{ kind: 'number', key: 'angle', label: 'Angle', value: 0, unit: '°', min: -360, max: 360 }],
      scale: [{ kind: 'number', key: 'h', label: 'Horizontal', value: 100, unit: '%' }, { kind: 'number', key: 'v', label: 'Vertical', value: 100, unit: '%' }, { kind: 'check', key: 'uniform', label: 'Uniform', value: true }],
      reflect: [{ kind: 'select', key: 'axis', label: 'Axis', value: 'vertical', choices: [['vertical', 'Vertical'], ['horizontal', 'Horizontal']] }],
      shear: [{ kind: 'number', key: 'angle', label: 'Shear Angle', value: 0, unit: '°', min: -89, max: 89 }, { kind: 'select', key: 'axis', label: 'Axis', value: 'horizontal', choices: [['horizontal', 'Horizontal'], ['vertical', 'Vertical']] }],
    }[kind] as Parameters<typeof askForm>[1];
    const matrix = (v: Record<string, FieldValue>) => {
      switch (kind) {
        case 'rotate': return engine.turned(rotateAbout(-Number(v.angle), 0, 0), o);
        case 'scale': { const h = Number(v.h) / 100, vv = v.uniform ? h : Number(v.v) / 100; return scaleAbout(h || 0.001, vv || 0.001, o.x, o.y); }
        case 'reflect': return v.axis === 'horizontal' ? reflectAbout('vertical', o.x, o.y) : reflectAbout('horizontal', o.x, o.y);
        default: return shearAbout(Number(v.angle), v.axis === 'vertical' ? 'vertical' : 'horizontal', o.x, o.y);
      }
    };
    let copied = false;
    const kept = pivotIsSet(engine);
    const r = await previewEdit(engine, kind[0].toUpperCase() + kind.slice(1), fields, (origin, v) => { const res = transformNodes(origin, ids, matrix(v), false, xfo()); return { doc: res.doc, select: res.ids }; }, { extra: { label: 'Copy', build: (origin, v) => { copied = true; const res = transformNodes(origin, ids, matrix(v), true, xfo()); return { doc: res.doc, select: res.ids }; } } });
    if (r) engine.lastTransform = { m: matrix(r), copy: copied };
    if (r && kept && !copied) setPivot(engine, o);
  }

  async function cornersDialog(): Promise<void> {
    const p = engine.current;
    if (!p || !sel()) return;
    const targets = engine.cornerTargets(), k = UNIT_PT[p.doc.units], cur = firstCorner(p.doc, targets);
    const make = (v: Record<string, unknown>): Partial<CornerSpec> => {
      const mode = v.mode === 'relative' ? 'relative' : v.mode === 'absolute' ? 'absolute' : undefined, r = Number(v.radius);
      const type = CORNER_TYPES.find((t) => t === v.type);
      const patch: Partial<CornerSpec> = {};
      if (type) patch.type = type;
      if (mode) patch.mode = mode;
      if (v.radius !== undefined && Number.isFinite(r)) patch.r = Math.max(0, (mode ?? cur?.mode) === 'relative' ? r / 100 : r * k);
      return patch;
    };
    const rel = cur?.mode === 'relative';
    await previewEdit(engine, 'Corners', [
      { kind: 'select', key: 'type', label: 'Type', value: cur?.type ?? 'round', choices: [['round', 'Round'], ['inverted', 'Inverted Round'], ['chamfer', 'Chamfer']] },
      { kind: 'number', key: 'radius', label: 'Radius', value: cur ? Math.round((rel ? cur.r * 100 : cur.r / k) * 1000) / 1000 : 0, min: 0, unit: rel ? '%' : p.doc.units },
      { kind: 'select', key: 'mode', label: 'Rounding', value: cur?.mode ?? 'absolute', choices: [['absolute', 'Absolute'], ['relative', 'Relative']] },
    ], (origin, v) => ({ doc: setCornersOp(origin, targets, make(v)) }));
  }

  async function shapeDialog(): Promise<void> {
    const k = pendingShape.kind;
    const v = await askForm(k.replace(/_/g, ' ').replace(/^\w/, (c) => c.toUpperCase()), [{ kind: 'number', key: 'w', label: 'Width', value: 100, min: 0.01, unit: 'pt' }, { kind: 'number', key: 'h', label: 'Height', value: 100, min: 0.01, unit: 'pt' }, { kind: 'check', key: 'center', label: 'From the center', value: false }]);
    if (v) shapeAt(engine, k, pendingShape.at, Number(v.w), Number(v.h), !!v.center);
  }

  const run: Record<string, () => void> = {
    'rotate-dialog': () => void transformDialog('rotate'),
    'reflect-dialog': () => void transformDialog('reflect'),
    'scale-dialog': () => void transformDialog('scale'),
    'shear-dialog': () => void transformDialog('shear'),
    'corners-dialog': () => void cornersDialog(),
    'shape-dialog': () => void shapeDialog(),
    'width-point-edit': () => void editWidthPoint(engine),
    'graph-data': () => { if (engine.graphTargets().length) data(); },
    'graph-type': () => void graphTypeDialog(engine),
    'graph-size': () => void graphSizeDialog(engine, pendingGraph.type, pendingGraph.at).then((id) => { if (id) data(id); }),
    'persp-define': () => void defineGrid(engine),
    'persp-attach': () => { if (sel() && engine.perspView.plane !== 'none') { engine.attachToPlane(); engine.setPerspView({ show: true }); } else engine.notice('Select objects and an active plane first.'); },
    'persp-release': () => { if (!engine.releasePerspective()) engine.notice('Select objects on a perspective plane first.'); },
    'persp-match-plane': () => { if (!engine.movePlaneToObject()) engine.notice('Select objects on a perspective plane first.'); },
    'persp-edit-text': () => { const id = engine.perspEditText(); if (id) { engine.setTool('type'); typing.editor?.begin({ id }); } },
    'graph-column': () => void graphColumnDialog(engine),
    'graph-marker': () => void graphMarkerDialog(engine),
    'graph-design': () => { design ??= new GraphDesignDialog(engine); design.show(); },
    'brush-new': () => void newBrush(engine),
    'brush-options': () => void brushOptions(engine),
    'brush-style-new': () => void newLineStyle(engine),
    ...more,
  };
  let design: GraphDesignDialog | null = null;
  toolHost.run = (id: string): void => { const own = kit().commands?.[id]; if (own) own(); else run[id]?.(); };
  return run;
}
