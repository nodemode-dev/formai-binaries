import { toolList, type Tool } from '../../tools/registry';
import { isMac } from '../platform';
import { t } from './host';

/** A key press as the library’s tool shortcuts write it: `Alt+Shift+P`, `Shift+C`, `\`, `=`. */
export function comboOfTool(e: KeyboardEvent): string {
  const k = /^[a-z]$/i.test(e.key) ? e.key.toUpperCase() : e.code.startsWith('Key') ? e.code.slice(3) : e.code === 'Backslash' ? '\\' : e.code === 'Equal' ? '=' : e.code === 'Minus' ? '-' : e.code === 'Backquote' ? '~' : e.key;
  return `${e.altKey ? 'Alt+' : ''}${e.shiftKey ? 'Shift+' : ''}${k}`;
}

/** The tool whose shortcut is `combo`, if any. */
export const toolForCombo = (combo: string): Tool | undefined => toolList().find((t) => t.shortcut === combo);

const MAC: Record<string, string> = { Mod: '⌘', Ctrl: '⌃', Alt: '⌥', Shift: '⇧' };
const MAC_ORDER = ['Ctrl', 'Alt', 'Shift', 'Mod'];

/** A shortcut as people read it, from the canonical form the library writes (`Mod+Z`, `Shift+Mod+G`, `Alt+Shift+P`):
 *  on macOS the symbols in Apple's order with no separator (⌥⇧⌘D), elsewhere the modifier names in the app's language
 *  (German Strg and Umschalt, French Maj) joined by `+`. The one formatter for every kit tooltip and menu shortcut;
 *  apps may use it for the `keys` of the kit's menu rows. */
export function keyLabel(combo: string, mac = isMac): string {
  if (!combo) return '';
  const parts = combo === '+' ? ['+'] : combo.split(/\+(?!$)/);
  const key = parts[parts.length - 1], mods = parts.slice(0, -1);
  if (mac) return `${MAC_ORDER.filter((m) => mods.includes(m)).map((m) => MAC[m]).join('')}${key}`;
  const name = (m: string): string => (m === 'Mod' || m === 'Ctrl' ? t('Ctrl') : m === 'Alt' ? t('Alt') : m === 'Shift' ? t('Shift') : m);
  const order = ['Mod', 'Ctrl', 'Alt', 'Shift'];
  return [...order.filter((m) => mods.includes(m)), ...mods.filter((m) => !order.includes(m))].map(name).concat(key).join('+');
}
