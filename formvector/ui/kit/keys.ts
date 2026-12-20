import { toolList, type Tool } from '../../tools/registry';

/** A key press as the library's tool shortcuts write it: `Alt+Shift+P`, `Shift+C`, `\`, `=`. */
export function comboOfTool(e: KeyboardEvent): string {
  const k = /^[a-z]$/i.test(e.key) ? e.key.toUpperCase() : e.code.startsWith('Key') ? e.code.slice(3) : e.code === 'Backslash' ? '\\' : e.code === 'Equal' ? '=' : e.code === 'Minus' ? '-' : e.code === 'Backquote' ? '~' : e.key;
  return `${e.altKey ? 'Alt+' : ''}${e.shiftKey ? 'Shift+' : ''}${k}`;
}

/** The tool whose shortcut is `combo`, if any. */
export const toolForCombo = (combo: string): Tool | undefined => toolList().find((t) => t.shortcut === combo);
