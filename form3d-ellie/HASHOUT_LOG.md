# HASHOUT_LOG · form3d-ellie

Living context log for `form3d-ellie/`. The reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Table of contents

- the pack as a whole · why owner uploaded; what the conversion was checked against; not made smaller
- dress.py · why a bodysuit, and where its shape comes from; its hems; weights and morphs; the corrective morphs and patents; clips that keep nothing; solid materials
- ellie.json · the bone map
- known limits

## the pack as a whole

### why owner uploaded
- refers-to: pack.py; ../.github/workflows/form3d-ellie.yml
- kind: decision
- logged: v0.1.0 · 2026-12-21

The source is a zip the owner supplied and the build needs bpy, so a workflow cannot rebuild the 164 MB archive. It goes the way of form3d-motion: built here, uploaded to a draft, checked against the committed record before it is published.

### what the conversion was checked against
- refers-to: ellie.json :: source
- kind: rationale
- logged: v0.1.0 · 2026-12-21

Against `ellie_animation.blend` opened with scripts off: 38 pose assets and one idle, and 39 clips; the idle's 330 frames at 24 fps; every mesh the .blend renders is a part, bar the hair's scalp cards, which the hair mesh stands for; scale 1. Twelve bones of the idle at frames 1, 100, 200 and 330 stay at one constant distance from the .blend's, 5.6 mm at most, so the motion is the same and one bone's origin sits differently. First and last idle frames are within 0.5 mm.

### not made smaller
- refers-to: build.py
- kind: decision
- logged: v0.1.0 · 2026-12-21

The files are 85 and 79 MB, 40 of them textures, and the conversion already stores morphs sparsely. Re-encoding the PNGs without loss saves 2 MB. Smaller needs a lossy or an extension format that not every app reads, so the input's buffer is carried byte for byte, with the bodysuit and the clips' added channels after it.

## dress.py

### why a bodysuit, and where its shape comes from
- refers-to: dress.py :: torso, field, surface
- kind: decision
- logged: v0.1.0 · 2026-12-21

The original masks out the body under the clothes: `Ellie_body` is two arms and two legs. With garments an app may hide or replace there was a hole, and nothing for a new garment to collide with. The bodysuit fills it, and is made not to be a body: its torso is the clear space inside the jacket and shorts, least radius over neighbouring heights and angles, the same left and right, then smoothed until only a plain column is left, joined to straight tubes for sleeves and legs. It reads as a grey T-shirt and shorts. One closed surface (surface nets on a 4 mm grid, checked: every edge has two faces), 14,008 points.

### its hems
- refers-to: dress.py :: LEG_HEM, SLEEVE_HEM, NECK
- kind: decision
- logged: v0.1.0 · 2026-12-21

Mid thigh was asked for, but her shorts end at 0.531 m, a third of the way down the thigh, and a longer leg would show below them and change her look. So each hem sits just inside the garment's: 0.548 m on the legs, 0.183 m along the arms, the neckline at 0.932 m under the neckerchief. The ends close, and the skin comes out through them with 12 mm tucked inside. A first pass with a fuller seat came through the shorts from behind; the lower torso is now narrowed.

### weights and morphs
- refers-to: dress.py :: suit
- kind: decision
- logged: v0.1.0 · 2026-12-21

Each point takes the weights of the nearest place on the jacket or shorts, blended at the waist and smoothed, so it moves as they do and stays under them; at the hems and neckline it takes the skin's, so no gap opens there. The body's twelve corrective morphs reach the suit only at the hems. A primitive needs as many targets as its mesh, so the rest are zero.

Checked by rendering her with all her clothes from the input and from this pack, both hair files, every clip from a reset: 42 views (default, two idle frames, the five full poses, one face and one hand pose). No pixel differs by more than 100 of 255, and at most two in one view by more than 40. Then with the jacket, the shorts and both hidden, default, Cheerful and Scared, front and back: closed, nothing through a garment, no fold.

### the corrective morphs and patents
- refers-to: dress.py; characters/*.glb :: morphs fix_01 to fix_12
- kind: rationale
- logged: v0.1.0 · 2026-12-21

Her body has twelve corrective morphs that her clips play ahead of the skinning. form3d turned MHR's pose correctives off over US 10,395,411 B2 and US 11,017,577 B2, whose first claims frg-gnm's log reads as covering a pose-dependent shape before blend skinning. Hers are shapes made by hand and played as part of an animation, not computed from a pose, which may well differ. That is a question for counsel and was not looked into here. A clip retargeted onto her plays none of them.

### clips that keep nothing
- refers-to: dress.py :: complete, category; build.py :: clip_note
- kind: fix
- logged: v0.1.0 · 2026-12-21

A review render of the first 0.1.0 archive (c2a25ed, never published) showed Waving with the head bent into the hand. The render played it after Scared and did not reset the bones; the conversion leaves out every channel that stays at the default pose, and Waving has none for 101 channels Scared moves (belly, shoulders, others). Alone, the clip was right in the input and in the archive. An app that switches clips without a reset would have shown the same, so the clips are completed here instead of asking that of every app: the idle and the full poses key everything any clip moves, the others only their own category's channels, or they could no longer be layered. 4,570 channels are added (4,569 with short hair), two keys each at the default; outputs are shared, times are one accessor a clip.

Checked by arithmetic: alone, each of the 39 clips gives the input's bones and morphs; one after another, in all 495 pairs where the second is the idle, a full pose or of the first's category, nothing is left over. Against the .blend, 237 bones in the 38 poses: 5.2 mm off at most, the largest always face bones, and the hand poses exact to a hundredth of a millimetre. All 39 were then looked at in both files, side by side, faces and both hands included.

### solid materials
- refers-to: dress.py :: write, SEE_THROUGH, CUT_OUT
- kind: fix
- logged: v0.1.0 · 2026-12-21

The conversion marks every material `BLEND`. A viewer then sorts her parts by distance instead of testing depth, and clothes and skin can draw in the wrong order. Sampled over each part's own triangles, every texture is fully opaque but three: the watch glass and the eye highlights stay blended, and a badge with a sliver of clear texture is masked. The eye highlights' texture is clear everywhere (alpha 0), so they do not show; that came with the conversion and is left as it is.

## ellie.json

### the bone map
- refers-to: ellie.json :: bone_map; build.py :: followers
- kind: decision
- logged: v0.1.0 · 2026-12-21

`DEF-Spine` is the pelvis slot: the thighs hang from it, and `DEF-Hip_Center` carries nothing. Upper arms, forearms, thighs and shins are two bones each; the map names the first, and the second is its child. The toes and the last joints of the thumb and middle finger are cut in two segments side by side, so `followers` says which bone goes along.

## known limits
- refers-to: characters/
- kind: todo
- logged: v0.1.0 · 2026-12-21

Retargeting onto her was not run. Retargeted motion has no corrective morphs, so joints bend harder than in her own clips. The watch and earrings groups leave nothing under them that needs covering; under the boots there are no feet, only shins that end inside, so an app that hides the boots shows legs without feet.
