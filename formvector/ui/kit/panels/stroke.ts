import type { Engine, StrokeItem, VNode } from '../../../engine';
import { freeName } from '../../../engine/doc';
import { ARROWHEADS, CUSTOM_WIDTH_PROFILES, WIDTH_PROFILES } from '../../../engine/effects';
import { onlyType, strokeOf } from '../../../engine/own-paint';
import { stroke as makeStroke } from '../../../engine/paint';
import { el, q, setDisabled, setHidden } from '../dom';
import { askForm } from '../form-dialog';
import { icon, t, tf, whenDone } from '../host';
import { customProfileNames, deleteWidthProfile, isCustomProfile, onWidthProfiles, resetWidthProfiles, saveWidthProfile } from '../width-profiles';
import { check, numField, row, section, seg, selectCtl } from './kit';

function targets(e: Engine): VNode[] { const n = e.appearanceTarget(); return n?.kind === 'layer' ? [n] : e.selected(); }

function currentStroke(e: Engine): StrokeItem {
  for (const n of targets(e)) { const s = strokeOf(n); if (s) return s; }
  return makeStroke(e.strokePaint, e.strokeWidth);
}

const label = (s: string): string => s.replace(/_/g, ' ').replace(/^\w/, (c) => c.toUpperCase());

/** The Stroke panel: weight, miter limit, cap, corner, alignment, dashes, arrowheads and the width profile, for the
 *  selection (or the next path drawn when nothing is selected). */
export class StrokePanel {
  readonly body = el('<div class="cv-kit-page cv-strokep"></div>');
  private frame = 0;
  private readonly weight;
  private readonly cap;
  private readonly join;
  private readonly miter;
  private readonly align;
  private readonly dashed;
  private readonly dashes: Array<ReturnType<typeof numField>> = [];
  private readonly corners;
  private readonly startArrow;
  private readonly endArrow;
  private readonly startScale;
  private readonly endScale;
  private readonly arrowAlign;
  private readonly profile;
  private readonly profBtns: Record<'along' | 'across' | 'add' | 'del' | 'reset', HTMLButtonElement>;
  private readonly dashBox = el('<div class="cv-strokep-dash"></div>');

  constructor(private readonly engine: Engine) {
    const set = (patch: Partial<StrokeItem>): void => engine.setStroke(patch);
    this.weight = numField('Weight', 'pt', (v) => set({ width: v }), { min: 0, max: 1000, step: 0.5 });
    this.cap = seg([{ id: 'butt', label: 'Butt Cap', icon: 'capButt' }, { id: 'round', label: 'Round Cap', icon: 'capRound' }, { id: 'square', label: 'Projecting Cap', icon: 'capSquare' }], (id) => set({ cap: id as StrokeItem['cap'] }));
    this.join = seg([{ id: 'miter', label: 'Miter Join', icon: 'joinMiter' }, { id: 'round', label: 'Round Join', icon: 'joinRound' }, { id: 'bevel', label: 'Bevel Join', icon: 'joinBevel' }], (id) => set({ join: id as StrokeItem['join'] }));
    this.miter = numField('Limit', '×', (v) => set({ miter: v }), { min: 1, max: 500 });
    this.align = seg([{ id: 'center', label: 'Align Stroke to Center', icon: 'alignCenterStroke' }, { id: 'inside', label: 'Align Stroke to Inside', icon: 'alignInsideStroke' }, { id: 'outside', label: 'Align Stroke to Outside', icon: 'alignOutsideStroke' }], (id) => set({ align: id as StrokeItem['align'] }));
    this.dashed = check('Dashed Line', (on) => set({ dash: on ? [12, 6] : [] }));
    for (let i = 0; i < 6; i++) {
      const f = numField(i % 2 ? 'Gap' : 'Dash', '', (v) => this.applyDashes(i, v), { min: 0, max: 1000 });
      this.dashes.push(f);
      this.dashBox.appendChild(f.el);
    }
    this.corners = check('Align dashes to corners and path ends', (on) => set({ dashCorners: on }));
    const heads = ARROWHEADS.map((a) => [a, label(a)] as const);
    this.startArrow = selectCtl('Start', heads, (v) => set({ startArrow: v }));
    this.endArrow = selectCtl('End', heads, (v) => set({ endArrow: v }));
    this.startScale = numField('Scale', '%', (v) => set({ arrowScale: [v, currentStroke(engine).arrowScale[1]] }), { min: 1, max: 1000 });
    this.endScale = numField('Scale', '%', (v) => set({ arrowScale: [currentStroke(engine).arrowScale[0], v] }), { min: 1, max: 1000 });
    this.arrowAlign = seg([{ id: 'extend', label: 'Extend arrow tip beyond end of path' }, { id: 'tip', label: 'Place arrow tip at end of path' }], (id) => set({ arrowAlign: id as 'extend' | 'tip' }));
    this.profile = selectCtl('Profile', this.profileChoices(), (v) => { if (v !== '__custom') engine.setWidthProfile(v); });
    const pbtn = (name: string, title: string, run: () => void): HTMLButtonElement => { const b = el<HTMLButtonElement>(`<button class="cv-icon-btn" type="button">${icon(name, 16)}</button>`); b.title = t(title); b.setAttribute('aria-label', t(title)); b.addEventListener('click', run); return b; };
    this.profBtns = {
      along: pbtn('flipH', 'Flip Along', () => { engine.flipWidthProfile(true, false); }),
      across: pbtn('flipV', 'Flip Across', () => { engine.flipWidthProfile(false, true); }),
      add: pbtn('add', 'Add to Profiles', () => void this.saveProfile()),
      del: pbtn('delete', 'Delete Profile', () => this.removeProfile()),
      reset: pbtn('refresh', 'Reset Profiles', () => void this.resetProfiles()),
    };
    whenDone(onWidthProfiles(() => this.queue()));
    this.body.append(
      row(this.weight.el, this.miter.el),
      section('Cap'), this.cap.el,
      section('Corner'), this.join.el,
      section('Align Stroke'), this.align.el,
      this.dashed.el, this.dashBox, this.corners.el,
      section('Arrowheads'), row(this.startArrow.el, this.startScale.el), row(this.endArrow.el, this.endScale.el), this.arrowAlign.el,
      this.profile.el, row(...Object.values(this.profBtns)),
    );
    for (const k of ['selection', 'doc', 'colors', 'active'] as const) engine.on(k, () => this.queue());
    this.sync();
  }

  private profileChoices(): Array<readonly [string, string]> {
    return [...Object.keys(WIDTH_PROFILES).map((k) => [k, label(k)] as const), ...customProfileNames().map((k) => [k, k] as const), ['__custom', 'Custom width points'] as const];
  }

  private async saveProfile(): Promise<void> {
    const s = currentStroke(this.engine);
    if (!s.profile?.length) { this.engine.notice('Choose a profile or use the Width tool first: the stroke has no width points to save.'); return; }
    const v = await askForm('Add to Profiles', [{ kind: 'text', key: 'name', label: 'Name', value: freeName((n) => tf('Profile {n}', { n }), customProfileNames().length + 1, customProfileNames()) }], { ok: 'Add' });
    if (!v) return;
    const key = saveWidthProfile(String(v.name), s.profile);
    if (key) this.engine.notice(tf('Added {name} to the profiles.', { name: key }));
    else this.engine.notice('Choose a name that is not one of the built-in profiles.', 'error');
  }

  private removeProfile(): void {
    const s = currentStroke(this.engine), name = Object.entries(CUSTOM_WIDTH_PROFILES).find(([, v]) => JSON.stringify(v) === JSON.stringify(s.profile))?.[0];
    if (!name || !deleteWidthProfile(name)) this.engine.notice('Only profiles you added can be deleted. Select one in the Profile menu first.');
  }

  private async resetProfiles(): Promise<void> {
    if (!customProfileNames().length) { this.engine.notice('There are no added profiles to remove.'); return; }
    const v = await askForm('Reset Profiles', [{ kind: 'note', text: 'This removes every profile you added and keeps the built-in ones. Strokes keep their width points.' }], { ok: 'Reset' });
    if (v) resetWidthProfiles();
  }

  private applyDashes(at: number, value: number): void {
    const vals = this.dashes.map((f, i) => (i === at ? value : parseFloat(q<HTMLInputElement>(f.el, 'input').value))).map((v) => (Number.isFinite(v) ? v : NaN));
    const out: number[] = [];
    for (let i = 0; i < vals.length; i += 2) { if (!Number.isFinite(vals[i])) break; out.push(vals[i], Number.isFinite(vals[i + 1]) ? vals[i + 1] : vals[i]); }
    this.engine.setStroke({ dash: out.length ? out : [12, 6] });
  }

  private queue(): void { if (!this.frame) this.frame = requestAnimationFrame(() => { this.frame = 0; this.sync(); }); }

  private sync(): void {
    const s = currentStroke(this.engine);
    this.weight.set(s.width);
    this.cap.set(s.cap);
    this.join.set(s.join);
    this.miter.set(s.miter);
    this.align.set(s.align);
    this.dashed.set(s.dash.length > 0);
    setHidden(this.dashBox, !s.dash.length);
    setHidden(this.corners.el, !s.dash.length);
    this.dashes.forEach((f, i) => f.set(i < s.dash.length ? s.dash[i] : null));
    this.corners.set(s.dashCorners);
    this.startArrow.set(s.startArrow);
    this.endArrow.set(s.endArrow);
    this.startScale.set(s.arrowScale[0]);
    this.endScale.set(s.arrowScale[1]);
    this.arrowAlign.set(s.arrowAlign);
    this.profile.setChoices(this.profileChoices());
    const sig = JSON.stringify(s.profile);
    const prof = s.profile ? [...Object.entries(WIDTH_PROFILES), ...Object.entries(CUSTOM_WIDTH_PROFILES)].find(([, v]) => JSON.stringify(v) === sig)?.[0] ?? '__custom' : 'uniform';
    this.profile.set(prof);
    const picked = targets(this.engine), takes = !picked.length || !picked.every(onlyType);
    for (const c of [this.cap, this.join, this.miter, this.align, this.dashed, this.startArrow, this.endArrow, this.startScale, this.endScale, this.arrowAlign, this.profile]) c.enable(takes);
    const has = !!s.profile?.length;
    setDisabled(this.profBtns.along, !has);
    setDisabled(this.profBtns.across, !has);
    setDisabled(this.profBtns.add, !has);
    setDisabled(this.profBtns.del, !isCustomProfile(prof));
    setDisabled(this.profBtns.reset, !customProfileNames().length);
  }
}
