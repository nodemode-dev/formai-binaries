# HASHOUT_LOG · frg-anim

Living context log for `crates/frg-anim/`. The crate came from FormRig unchanged (see form3d's own log); this file holds the reasons for what form3d changed in it. Newest entry first.

## src/bvh.rs

### positions that already hold the offset
- refers-to: src/bvh.rs :: parse, repeats_offsets, Block::positions
- kind: fix
- logged: v0.17.3 · 2026-12-25

The first description of BVH adds a joint's OFFSET to its position channels, and `parse` did so always. Blender writes the joint's position in its parent, offset included, into the channels: a file written with Blender 4.5.18 has `OFFSET 0 0.9 0` at the hips and `0 0.9 0` in the first frame, and with location channels on every joint each one repeats its own offset. Read by adding, the hips stood at 1.8 and every bone with position channels was twice as long, so a character hung in the air by the height of its hips in every plain transfer.

A file does not say which way it was written, so it is read off the numbers, once for the file: per joint with position channels, how near its values come to zero and how near to its offset at their closest frame. The difference is never more than the offset's length, so a long journey of the root cannot outvote the rest, and joints without an offset have no say. If the file leans to its offsets they are taken off again; on a tie the offsets are added as before. The closest frame is used, not the mean, because a root that starts at its offset and walks off would lean the wrong way by its mean.

Not told apart: a file written the second way whose hips stay below half their rest height in every frame (a clip that is only lying down). It is read as before, unless enough other joints have position channels and repeat their offsets to outvote the root. FormRig's own writer puts the root at offset 0 and the difference to rest in the other joints, which is the first way; the six bundled clips have the root at offset 0. All read the same to the bit as before.

## src/names.rs

### MHR's joint names (joins: frg-anim range of motion on MHR names)
- refers-to: src/names.rs :: Convention::Mhr, detect, canonical, mhr_slot; src/rom.rs :: range_of_motion
- kind: fix
- logged: v0.16.0 · 2026-12-21

`range_of_motion` on an MHR character answered "the skeleton has no recognisable humanoid joints": `detect` read `l_upleg` as Mixamo (any name ending in `upleg`), and no convention knew MHR's `c_` centre joints, `uparm`, `lowarm`, `lowleg` or `wrist` (on the 127-joint MHR skeleton 40 names had a slot, none of them a lower leg, lower arm, hand, spine or head, so no move could be built). MHR is now its own convention, detected first by `c_spine0`, or `l_uparm` with `l_lowleg`, and read from a table with the slots of frg-motion's built-in MHR map: `root` the hips, `c_spine0`, `c_spine2` and `c_spine3` the spine, chest and upper chest (four spine joints for three slots: the lowest, and the two under the neck, so the chest bend and the upper chest keep their usual places; `c_spine1` stays unmapped and follows its parent), `c_neck`, `c_head`, `c_jaw`, the sided `clavicle`, `uparm`, `lowarm`, `wrist` (MHR's hand joint), `upleg`, `lowleg`, `foot`, `ball`, `eye`, and fingers 1 to 3 (thumb 1 is the metacarpal, as in frg-motion's map; `*0`, `*_null` and the `_twist` and `_proc` helpers have no slot). After: 55 names have a slot and the clip has 12 tracks over 15 s (both thighs and knees, the spine, both upper arms, elbows and wrists, the neck); MPFB2 is unchanged (Generic, 18 slots, 11 tracks). Renders: shots5/engine/frg-anim-rom-mhr-before.png (refused, rest body) and -after.png (six keys of the clip).

Compatibility (law 7): `Convention` gains a variant; nothing is renamed or removed. Every caller in form3d and the apps compares it with `==` (frg-anim's retarget, FormRig's frg-convert, frg-io and frg-retarget), none matches it exhaustively. A skeleton that `detect` called Mixamo only because of MHR's `upleg` is now `Mhr`; a real Mixamo skeleton has neither `c_spine0` nor `l_uparm`, so its answer is unchanged.
