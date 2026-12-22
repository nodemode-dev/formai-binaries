/** A rectangle in whole pixels. */
export interface Rect { x: number; y: number; w: number; h: number }

export interface Raster {
  width: number;
  height: number;
  /** width * height * 4 bytes, straight alpha. */
  data: Uint8ClampedArray;
}
