import { vectorLanguage, vectorStrings } from './index';

export type TextVars = Readonly<Record<string, string | number>>;

const NAMED = /\{([A-Za-z_]\w*)\}/g;

let code = 'en';
let table: Readonly<Record<string, string>> = {};
const keys = new Map<string, { key: string; names: string[] }>();
const listeners = new Set<(code: string) => void>();

function keyed(template: string): { key: string; names: string[] } {
  let hit = keys.get(template);
  if (!hit) {
    const names: string[] = [];
    const key = template.replace(NAMED, (_, name: string) => {
      if (!names.includes(name)) names.push(name);
      return `{${names.indexOf(name)}}`;
    });
    hit = { key, names };
    if (keys.size > 4000) keys.clear();
    keys.set(template, hit);
  }
  return hit;
}

export const templateKey = (template: string): string => keyed(template).key;

export const vectorTextLanguage = (): string => code;

export function onVectorText(fn: (code: string) => void): () => void {
  listeners.add(fn);
  return () => { listeners.delete(fn); };
}

export function setVectorText(lang: string, rows: Readonly<Record<string, string>>): void {
  code = lang === 'en' ? 'en' : vectorLanguage(lang) ?? lang;
  table = code === 'en' ? {} : rows;
  for (const fn of Array.from(listeners)) fn(code);
}

export async function useVectorLanguage(lang: string, more: Readonly<Record<string, string>> = {}): Promise<void> {
  const want = vectorLanguage(lang);
  if (!want) { setVectorText('en', {}); return; }
  const [core, extra] = await Promise.all([
    vectorStrings(want).catch(() => ({})),
    import('../extras/i18n').then((m) => m.extraStrings(want)).catch(() => ({})),
  ]);
  setVectorText(want, { ...core, ...extra, ...more });
}

export const vt = (en: string): string => table[en] ?? en;

/** Whether the current table has a row of its own for this string or template (named placeholders allowed). */
export const vhas = (template: string): boolean => table[keyed(template).key] !== undefined;

const lists = new Map<string, { format(items: Iterable<string>): string }>();

/** Joins words the way the current language lists them (`Intl.ListFormat`): "paths, groups and symbols", German
 *  "Pfade, Gruppen und Symbole", Japanese "パス、グループ、シンボル". `conjunction` joins with "and", `disjunction` with
 *  "or", `unit` with commas only. Never a separator written here. */
export function vlist(items: readonly string[], type: 'conjunction' | 'disjunction' | 'unit' = 'conjunction'): string {
  const lang = code === 'en' ? 'en' : code;
  let f = lists.get(`${lang}|${type}`);
  if (!f) {
    try { f = new Intl.ListFormat(lang, { type, style: type === 'unit' ? 'short' : 'long' }); } catch { f = new Intl.ListFormat('en', { type }); }
    lists.set(`${lang}|${type}`, f);
  }
  return f.format(items);
}

let patterns: { of: Readonly<Record<string, string>>; list: Array<{ re: RegExp; at: number[]; row: string }> } | null = null;
const escape = (s: string): string => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

export function vtx(en: string): string {
  const hit = table[en];
  if (hit !== undefined || code === 'en') return hit ?? en;
  if (patterns?.of !== table) {
    const list: Array<{ re: RegExp; at: number[]; row: string }> = [];
    for (const [key, row] of Object.entries(table)) {
      if (!/\{\d+\}/.test(key) || key.includes('#')) continue;
      const at: number[] = [];
      const src = escape(key).replace(/\\\{(\d+)\\\}/g, (_, i: string) => { at.push(Number(i)); return '([\\s\\S]+?)'; });
      list.push({ re: new RegExp(`^${src}$`), at, row });
    }
    list.sort((a, b) => b.re.source.length - a.re.source.length);
    patterns = { of: table, list };
  }
  for (const p of patterns.list) {
    const m = p.re.exec(en);
    if (!m) continue;
    const vals = new Map(p.at.map((i, k) => [i, m[k + 1]]));
    return p.row.replace(/\{(\d+)\}/g, (s, i: string) => { const v = vals.get(Number(i)); return v === undefined ? s : vt(v); });
  }
  return en;
}

function fill(row: string, names: readonly string[], vars: TextVars): string {
  return row.replace(/\{(\d+)\}/g, (m, i: string) => {
    const name = names[Number(i)];
    return name !== undefined && Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : m;
  });
}

export function vf(template: string, vars: TextVars = {}): string {
  const { key, names } = keyed(template);
  return fill(table[key] ?? key, names, vars);
}

const rules = new Map<string, Intl.PluralRules>();
function category(n: number): Intl.LDMLPluralRule {
  let r = rules.get(code);
  if (!r) {
    try { r = new Intl.PluralRules(code === 'en' ? 'en' : code); } catch { r = new Intl.PluralRules('en'); }
    rules.set(code, r);
  }
  return r.select(n);
}

function shown(n: number): string {
  try { return new Intl.NumberFormat(code === 'en' ? 'en' : code).format(n); } catch { return String(n); }
}

export function vn(n: number, one: string, other: string, vars: TextVars = {}): string {
  const cat = category(n), a = keyed(one), b = keyed(other), own = table[`${b.key}#${cat}`];
  const [row, names] = own !== undefined ? [own, b.names]
    : cat === 'one' && table[a.key] !== undefined ? [table[a.key], a.names]
      : cat !== 'one' && table[b.key] !== undefined ? [table[b.key], b.names]
        : cat === 'one' ? [a.key, a.names] : [b.key, b.names];
  return fill(row, names, { ...vars, n: shown(n) });
}
