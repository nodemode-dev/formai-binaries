import type { Engine, ToolId } from '../../engine';
import { toolList, type Tool } from '../../tools/registry';
import { readStore, writeStore } from './host';

export interface ToolGroup { key: string; tools: Tool[] }
const STORE = 'toolGroups.last';

export function toolGroups(): ToolGroup[] {
  const out: ToolGroup[] = [];
  for (const t of toolList()) {
    const k = t.group, g = out.find((x) => x.key === k);
    if (g) g.tools.push(t); else out.push({ key: k, tools: [t] });
  }
  return out;
}

let kept: Map<string, ToolId> | null = null;
function last(): Map<string, ToolId> {
  if (kept) return kept;
  kept = new Map();
  try {
    const raw = JSON.parse(readStore(STORE) ?? '{}') as Record<string, unknown>;
    for (const [k, v] of Object.entries(raw)) if (typeof v === 'string') kept.set(k, v as ToolId);
  } catch { /* nothing kept */ }
  return kept;
}

export function slotTool(g: ToolGroup, active: ToolId): Tool {
  return g.tools.find((t) => t.id === active) ?? g.tools.find((t) => t.id === last().get(g.key)) ?? g.tools[0];
}

export function rememberTool(engine: Engine): void {
  const t = toolList().find((x) => x.id === engine.tool), m = last();
  if (!t || m.get(t.group) === t.id) return;
  m.set(t.group, t.id);
  writeStore(STORE, JSON.stringify(Object.fromEntries(m)));
}
