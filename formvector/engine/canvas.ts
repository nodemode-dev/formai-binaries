export type AnyCanvas = HTMLCanvasElement | OffscreenCanvas;
export type CanvasFactory = (w: number, h: number) => AnyCanvas;
export type AnyContext2D = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

const offscreen: CanvasFactory = (w, h) => {
  if (typeof OffscreenCanvas === 'undefined') throw new Error('formvector needs a canvas: call setCanvasFactory at boot');
  return new OffscreenCanvas(w, h);
};

let factory: CanvasFactory = offscreen;

export function setCanvasFactory(make: CanvasFactory | null): void { factory = make ?? offscreen; }

export const makeCanvas = (w: number, h: number): AnyCanvas => factory(Math.max(1, w), Math.max(1, h));

export function context2d(w: number, h: number, settings?: CanvasRenderingContext2DSettings): AnyContext2D | null {
  return makeCanvas(w, h).getContext('2d', settings) as AnyContext2D | null;
}
