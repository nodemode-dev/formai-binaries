import { clip } from '../../engine/doc';
import { CUSTOM_WIDTH_PROFILES, normalizeWidthPoints, WIDTH_PROFILES } from '../../engine/effects';
import type { WidthPoint } from '../../engine/types';
import { readStore, writeStore } from './host';

const NAME = 'widthProfiles';
const listeners = new Set<() => void>();
let loaded = false;

const persist = (): void => { writeStore(NAME, JSON.stringify(CUSTOM_WIDTH_PROFILES)); };
const notify = (): void => listeners.forEach((f) => f());
const clash = (name: string): boolean => Object.keys(WIDTH_PROFILES).some((k) => k === name.toLowerCase().replace(/\s+/g, '_'));

/** The width profiles the person added, read once from the app's storage (`<prefix>widthProfiles`) on first use, since
 *  the kit's host is installed after this module loads. */
function load(): void {
  if (loaded) return;
  loaded = true;
  try {
    const v: unknown = JSON.parse(readStore(NAME) ?? '{}');
    if (!v || typeof v !== 'object') return;
    for (const [k, pts] of Object.entries(v)) if (Array.isArray(pts) && pts.length && !clash(k)) CUSTOM_WIDTH_PROFILES[k] = normalizeWidthPoints(pts as WidthPoint[]);
  } catch { /* none kept */ }
}

export const customProfileNames = (): string[] => { load(); return Object.keys(CUSTOM_WIDTH_PROFILES); };
export const isCustomProfile = (name: string): boolean => { load(); return Object.prototype.hasOwnProperty.call(CUSTOM_WIDTH_PROFILES, name); };
export const onWidthProfiles = (fn: () => void): (() => void) => { load(); listeners.add(fn); return () => { listeners.delete(fn); }; };

export function saveWidthProfile(name: string, pts: ReadonlyArray<Partial<WidthPoint>>): string | null {
  load();
  const key = clip(name.trim(), 60);
  if (!key || clash(key) || !pts.length) return null;
  CUSTOM_WIDTH_PROFILES[key] = normalizeWidthPoints(pts);
  persist();
  notify();
  return key;
}

export function deleteWidthProfile(name: string): boolean {
  if (!isCustomProfile(name)) return false;
  delete CUSTOM_WIDTH_PROFILES[name];
  persist();
  notify();
  return true;
}

export function resetWidthProfiles(): number {
  const n = customProfileNames();
  for (const k of n) delete CUSTOM_WIDTH_PROFILES[k];
  persist();
  notify();
  return n.length;
}
