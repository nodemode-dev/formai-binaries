# HASHOUT_LOG · frg-transfer

Gives one body's sliders, parts, tapes, expressions and garments' moves to another body that keeps its own surface. Newest first.

- `fit.rs` · what counts as seen skin of the head takes a tenth of head and neck weight, not half of the head's: lining of the mouth that hangs on the neck was taken for skin, and showed as dark patches at the corners of a stylized mouth.
- `volume.rs` · a bent joint gets back what linear skinning loses: the closed form of a turn about an arc, minus the linear blend, both from the same rest point, pulled back to rest and stored as two or three shapes for each bend, raised by the joint's own angle. A shape ends at 125 degrees: past that the blend is so thin that a shape fit for one angle overreaches at the next, which made spikes on thin knees. A point that two thighs or two fingers share is pushed by neither. Nothing looks for a centre of rotation in the weights, and no smoothing runs while posing. The crease side and the shoulders and hips are held lower (0.3, 0.55), since full strength made the armpit swell (66.4 to 70.5 litres on the realistic man).
- `carry.rs` · a shape change is split in two: an affine move of each bone fitted over its skin, turned by how the bones lie at rest, and what is left, scaled by the local size. The joints move with their bones. The height is one factor over everything, so feet stay on the floor.
- `lips.rs`, `seen.rs` · the lips are told apart along the surface, not by height. Lining nobody sees follows the nearest skin of its own lip and is kept behind it, never pushed more than 8 mm.
- `fit.rs` · the source is first placed bone by bone, then pulled by the marks of the face, then wrapped in 14 rounds of closest points that agree in normal, limb and lip. Trunk bones are placed by their share of the trunk, because lengths taken bone by bone made a spike in the back.
- `hang.rs` · the moves of a garment are made even in cells of 12 mm of the room around it, not only along the cloth: on thick clothes the inner side came through the outer one.
- The crate reads no file, starts no thread and keeps no clock. It knows two `Form`s and nothing of the bodies they came from.
