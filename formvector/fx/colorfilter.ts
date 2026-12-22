// Color filter: every pixel is multiplied by one color, so white leaves it as it is and a color tints it as a gel
// over a lamp would. Amount mixes the result with the original. Alpha is kept. Also what a layer folder's color filter draws.
import { colorParams, registerEffect, rgbOf, type Effect, type FxParams, type GpuStep } from './registry';

const ICON = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true"><circle cx="9" cy="12" r="6"/><circle cx="15" cy="12" r="6" fill="currentColor" fill-opacity=".35"/></svg>';

const FX = `
uniform vec3 uC;
uniform float uAmount;
vec4 fx(ivec2 p) {
  vec4 s = texelFetch(uSrc, p, 0);
  return vec4(mix(s.rgb, s.rgb * uC, uAmount), s.a);
}`;

const effect: Effect = {
  id: 'colorfilter',
  label: 'Color Filter',
  icon: ICON,
  params: [
    { id: 'amount', label: 'Amount', min: 0, max: 1, step: 0.01, unit: '%', display: 100, def: 1 },
    ...colorParams('tint', 'Color', [1, 0.55, 0.35]),
  ],
  active: (p) => p.amount > 0 && (p.tintR < 1 || p.tintG < 1 || p.tintB < 1),
  pad: () => 0,
  cpu(src, dst, w, _h, p, _o, _c, box) {
    const [r, g, b] = rgbOf(p, 'tint');
    const amt = p.amount;
    const kr = 1 + (r - 1) * amt, kg = 1 + (g - 1) * amt, kb = 1 + (b - 1) * amt;
    for (let y = box.y0; y < box.y1; y++) {
      let i = (y * w + box.x0) * 4;
      for (let x = box.x0; x < box.x1; x++, i += 4) {
        const a = src[i + 3];
        if (a === 0) continue;
        dst[i] = src[i] * kr + 0.5;
        dst[i + 1] = src[i + 1] * kg + 0.5;
        dst[i + 2] = src[i + 2] * kb + 0.5;
        dst[i + 3] = a;
      }
    }
  },
  gpu: (): GpuStep[] => [{
    kind: 'shader', glsl: FX,
    uniforms: (p: FxParams) => ({ uC: rgbOf(p, 'tint'), uAmount: p.amount }),
  }],
};

registerEffect(effect);
