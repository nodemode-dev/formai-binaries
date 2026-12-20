import type { Mat } from '../../engine';

export interface DocMap { zoom: number; m: Mat }

/**
 * The overlay canvas is in Stage pixels, untransformed, so handles, anchor squares, rings and line widths keep their
 * screen size and shape on a turned, stretched or slanted block. Library tools that draw document geometry ask for
 * the axis-aligned view matrix (zoom, then the screen point of the document origin); that request is recognised and
 * replaced by the block’s whole matrix, and while it holds, strokes are drawn with the requested width in screen
 * pixels, so a highlighted segment is as wide as FormPath draws it.
 */
export function docAwareOverlay(g: CanvasRenderingContext2D, map: () => DocMap, dpr: () => number): void {
  const raw = {
    setTransform: g.setTransform.bind(g) as (a: number, b: number, c: number, d: number, e: number, f: number) => void,
    setAny: g.setTransform.bind(g) as (...a: unknown[]) => void,
    resetTransform: g.resetTransform.bind(g),
    save: g.save.bind(g),
    restore: g.restore.bind(g),
    stroke: g.stroke.bind(g) as (p?: Path2D) => void,
  };
  const stack: boolean[] = [];
  let doc = false;
  const near = (a: number, b: number, tol: number): boolean => Math.abs(a - b) <= tol;
  g.setTransform = ((...args: unknown[]): void => {
    if (args.length === 6 && args.every((x) => typeof x === 'number')) {
      const [a, b, c, d, e, f] = args as number[], D = dpr(), v = map(), k = v.zoom * D;
      if (b === 0 && c === 0 && near(a, k, 1e-6 * k) && near(d, k, 1e-6 * k) && near(e, v.m[4] * D, 0.01) && near(f, v.m[5] * D, 0.01)) {
        doc = true;
        raw.setTransform(v.m[0] * D, v.m[1] * D, v.m[2] * D, v.m[3] * D, e, f);
        return;
      }
    }
    doc = false;
    raw.setAny(...args);
  }) as CanvasRenderingContext2D['setTransform'];
  g.resetTransform = (): void => { doc = false; raw.resetTransform(); };
  g.save = (): void => { stack.push(doc); raw.save(); };
  g.restore = (): void => { doc = stack.pop() ?? false; raw.restore(); };
  const screenStroke = (path?: Path2D): void => {
    const T = g.getTransform(), s = Math.sqrt(Math.abs(T.a * T.d - T.b * T.c)), lw = g.lineWidth, dash = g.getLineDash(), off = g.lineDashOffset;
    let p = path;
    if (path) { p = new Path2D(); p.addPath(path, T); }
    raw.save();
    raw.setTransform(1, 0, 0, 1, 0, 0);
    g.lineWidth = lw * s;
    if (dash.length) { g.setLineDash(dash.map((x) => x * s)); g.lineDashOffset = off * s; }
    if (p) raw.stroke(p); else raw.stroke();
    raw.restore();
  };
  g.stroke = ((path?: Path2D): void => { if (doc) screenStroke(path); else if (path) raw.stroke(path); else raw.stroke(); }) as CanvasRenderingContext2D['stroke'];
  const strokeRect = g.strokeRect.bind(g);
  g.strokeRect = (x: number, y: number, w: number, h: number): void => {
    if (!doc) { strokeRect(x, y, w, h); return; }
    const r = new Path2D();
    r.rect(x, y, w, h);
    screenStroke(r);
  };
}
