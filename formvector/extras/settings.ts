export function loadSettings<T extends object>(key: string, defaults: T): T {
  const out = { ...defaults };
  try {
    const raw = JSON.parse(globalThis.localStorage?.getItem(key) ?? '{}') as Record<string, unknown>;
    for (const k of Object.keys(defaults) as Array<keyof T>) {
      const v = raw[k as string];
      if (typeof v === typeof defaults[k]) out[k] = v as T[keyof T];
    }
  } catch { /* defaults */ }
  return out;
}

export function saveSettings(key: string, value: object): void {
  try { globalThis.localStorage?.setItem(key, JSON.stringify(value)); } catch { /* not kept */ }
}
