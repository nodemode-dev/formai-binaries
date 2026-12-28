import type { Doc } from './types';

export interface HistoryState { name: string; doc: Doc; selection: string[]; key?: string }

export class History {
  static limit = 200;
  private states: HistoryState[];
  private at = 0;
  private dropped = 0;
  private savedDoc: Doc | null;
  private dirty = false;
  merged = false;

  constructor(doc: Doc) {
    this.states = [{ name: 'Open', doc, selection: [] }];
    this.savedDoc = doc;
  }

  get current(): HistoryState { return this.states[this.at]; }
  get canUndo(): boolean { return this.at > 0; }
  get canRedo(): boolean { return this.at < this.states.length - 1; }
  get undoName(): string { return this.canUndo ? this.states[this.at].name : ''; }
  get redoName(): string { return this.canRedo ? this.states[this.at + 1].name : ''; }
  private rev = 0;
  get revision(): number { return this.rev; }
  get modified(): boolean { return this.dirty || this.current.doc !== this.savedDoc; }

  push(name: string, doc: Doc, selection: string[], merge = false, key?: string): boolean {
    this.merged = false;
    if (doc === this.current.doc) { this.states[this.at] = { ...this.current, selection }; return false; }
    if (merge && this.at > 0 && this.at === this.states.length - 1 && this.current.name === name && (key === undefined || key === this.current.key)) { this.states[this.at] = { ...this.current, doc, selection }; this.rev += 1; this.merged = true; return true; }
    this.states = this.states.slice(0, this.at + 1);
    this.states.push({ name, doc, selection, key });
    if (this.states.length > History.limit + 1) {
      const drop = this.states.length - History.limit - 1;
      this.states.splice(0, drop);
      this.dropped += drop;
    }
    this.at = this.states.length - 1;
    this.rev += 1;
    return true;
  }

  noteSelection(selection: string[]): void { this.states[this.at] = { ...this.current, selection }; }
  stateAt(i: number): HistoryState | null { return this.states[i] ?? null; }
  trim(): void {
    const drop = this.states.length - History.limit - 1;
    if (drop <= 0) return;
    const cut = Math.min(drop, this.at);
    if (cut <= 0) return;
    this.states.splice(0, cut);
    this.dropped += cut;
    this.at -= cut;
    this.rev += 1;
  }

  mark(): number { return this.at + this.dropped; }
  squash(mark: number): boolean {
    const from = mark - this.dropped;
    if (from < 0 || this.at <= from + 1 || this.at !== this.states.length - 1) return false;
    const first = this.states[from + 1], last = this.states[this.at];
    this.states = [...this.states.slice(0, from + 1), { ...last, name: first.name }];
    this.at = this.states.length - 1;
    this.rev += 1;
    return true;
  }

  rewind(mark: number, saved?: HistoryState): HistoryState | null {
    const to = mark - this.dropped;
    if (to < 0 && saved && mark >= 0) {
      this.states = [saved];
      this.at = 0;
      this.dropped = mark;
      this.rev += 1;
      return this.current;
    }
    if (to < 0 || to >= this.states.length || to > this.at) return null;
    this.states = this.states.slice(0, to + 1);
    this.at = to;
    this.rev += 1;
    return this.current;
  }

  undo(): HistoryState | null { if (!this.canUndo) return null; this.at -= 1; this.rev += 1; return this.current; }
  redo(): HistoryState | null { if (!this.canRedo) return null; this.at += 1; this.rev += 1; return this.current; }
  jump(i: number): HistoryState | null { if (i < 0 || i >= this.states.length || i === this.at) return null; this.at = i; this.rev += 1; return this.current; }

  steps(): { names: string[]; current: number } { return { names: this.states.map((s) => s.name), current: this.at }; }
  markSaved(): void { this.savedDoc = this.current.doc; this.dirty = false; }
  markUnsaved(): void { this.dirty = true; }
  stamp(): string { return `${this.at}:${this.states.length}:${this.states[this.at].name}`; }
}
