import { JOINTS, type Joint } from '../engine/joints';
import type { Engine } from '../engine';
import type { OptionSpec } from './registry';

/** The Handles row of the option bar: how the two handles of the picked points go together. Shown while points are picked. */
export function jointOptions(e: Engine): OptionSpec[] {
  return [{ kind: 'segment', label: 'Handles',choices: JOINTS, get: () => e.pickedJoint() ?? '', set: (v) => { if (e.setJoint(v as Joint)) e.emit('options', null); }, when: () => e.pickedJoint() !== null }];
}
