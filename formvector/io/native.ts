import { newDoc } from '../engine/doc';
import type { Artboard, Doc } from '../engine';

const FORMAT = 'com.nodemode.formpath';
const FORMAT_VERSION = 1;

/** The document in a FormPath manifest, which an SVG FormPath wrote carries inside it. */
export function docFromManifest(manifest: Record<string, unknown>): Doc {
  if (manifest.format !== FORMAT) throw new Error('This is not a formpath project.');
  if (typeof manifest.version !== 'number' || manifest.version > FORMAT_VERSION) throw new Error(`This project was saved by a newer formpath (format ${String(manifest.version)}).`);
  const raw = manifest.document as Partial<Doc> & { artboards?: Array<Partial<Artboard> & { rect?: number[] }> };
  if (!raw || typeof raw !== 'object') throw new Error('The document is missing from the project.');
  const base = newDoc(612, 792);
  const artboards: Artboard[] = ((raw.artboards ?? []) as Array<Partial<Artboard> & { rect?: number[] }>).map((a, i) => {
    const r = Array.isArray(a.rect) && a.rect.length === 4 ? a.rect : [a.x ?? 0, a.y ?? 0, a.w ?? 612, a.h ?? 792];
    return { id: a.id ?? `ab${i}`, name: a.name ?? `Artboard ${i + 1}`, x: Number(r[0]), y: Number(r[1]), w: Math.max(1, Number(r[2])), h: Math.max(1, Number(r[3])), bg: a.bg ?? null };
  });
  return {
    ...base,
    ...raw,
    version: 1,
    artboards: artboards.length ? artboards : base.artboards,
    layers: Array.isArray(raw.layers) && raw.layers.length ? raw.layers : base.layers,
    swatches: raw.swatches ?? base.swatches,
    symbols: raw.symbols ?? [],
    styles: raw.styles ?? base.styles,
    brushes: raw.brushes ?? [],
    patterns: raw.patterns ?? [],
    charStyles: raw.charStyles ?? [],
    paraStyles: raw.paraStyles ?? [],
    guides: raw.guides ?? [],
    grid: raw.grid ?? base.grid,
    images: raw.images ?? {},
    rasterPpi: raw.rasterPpi ?? 300,
  };
}
