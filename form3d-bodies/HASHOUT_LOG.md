# HASHOUT_LOG · form3d-bodies

Living context log for `form3d-bodies/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
form3d-bodies/
├── bodies.json          the version, the bodies to build, every upstream file with its SHA-256
├── convert.py           upstream files to F3BODY, standard library only
├── pack.py              fetch, check, convert, pack, record
├── records/             form3d-bodies-<version>.json
├── licences/            the upstream licence files, byte for byte
├── LICENSE, NOTICE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · why a separate data pack; which sources and which not
- convert.py · MPFB2's face targets; reading NumPy without pickle; the quantization; the joint regressor; the crown; MPFB2's corners; what MPFB2 keeps
- pack.py · text from git, data from checked upstream files; what the record binds
- bodies.json · pinned release and commits, not latest

## the pack as a whole

### why a separate data pack
- refers-to: README.md; ../form3d/crates/frg-body
- kind: decision
- logged: v0.1.0 · 2026-12-20

The lead's brief for form3d 0.3.0: body data does not go inside the form3d source archive. form3d's crates read bundled data with `include_bytes!` and the archive is source; a 23 MB body would make every app's build carry it whether or not it offers bodies. So the data is its own pack in the formvector and form3d style: its own folder, tag and record. `frg-body` takes bytes and does no I/O, so a browser build fetches the same file. The repository holds text only, as its README promises: the binaries are made from the pinned upstream files at pack time and published on the release page.

### which sources and which not
- refers-to: bodies.json; NOTICE.md :: Not used
- kind: decision
- logged: v0.1.0 · 2026-12-20

From the workspace provenance record (20 December 2026): MHR v1.2.2, whose release bundles carry their own Apache-2.0 `LICENSE.txt` (which settles the model-licence question the clean-room README left open), and the MPFB2 assets, CC0 1.0 per `LICENSE.ASSETS.md`. MPFB2's add-on code is GPL-3.0 and was not read; the converter reads only the data files, and its own reading of the formats (OBJ, the text target format, the rig and weight JSON) comes from the files themselves. Anny's SMPL-X topology, SMPL, FLAME, MetaHuman data and every item the provenance record or the clean-room pack excludes are not used. The MHR Python package (Apache-2.0) was read only to learn the layout of its own arrays (`_rig_schema.py`, the parameter order, the corrective network's shapes); no code was taken, and frg-body's evaluation is written from the clean-room spec's behaviour.

## convert.py

### MPFB2's face targets
- refers-to: convert.py :: MPFB_FACE, convert_mpfb2, mpfb2_files; bodies.json :: mpfb2.files
- kind: decision
- logged: v0.2.0 · 2026-12-20

form3d 0.4.0's face solver needs a face shape basis on each base. MHR's own identity components (Apache-2.0, already here) serve MHR's head. MPFB2 had only whole-body corners and regional body pairs, which give a marker sculpt almost nothing to work with on the face, so 0.2.0 adds MPFB2's own CC0 face targets: every target in the cheek, chin, ears, eyebrows, eyes, forehead, head, mouth and nose folders, 264 in all, except the four `head-trans-*` targets, which move the whole head off the neck rather than shape it. The list is explicit in `convert.py` (as the controls are), so `pack.py` can check `bodies.json` against it; each target is one component in the group `face`, with its folder as `region`, quantized like every other target. Both sides of a pair are kept as separate components, since the solver takes a signed coefficient per column and the decrease and increase targets are not mirror images. The data grows by about 1 MB. Chosen over mapping the ICT-FaceKit Light identity modes onto each head: the ICT modes would need a new derived data file and a fitted correspondence per base, while these are the base's own data on its own topology, localized by design, and CC0.

### reading NumPy without pickle
- refers-to: convert.py :: Npy, Npz
- kind: decision
- logged: v0.1.0 · 2026-12-20

Standard library only, so no NumPy. A `.npy` is a magic string, a header that is a Python literal (read with `ast.literal_eval`, which evaluates no code) and raw C-ordered data. The reader accepts the little-endian float, integer and boolean types and fixed-width Unicode strings, and refuses everything else, including object arrays: nothing is unpickled, the same guarantee `allow_pickle=False` gives. `lod1.npz` sits deflated inside the release zip, so it is copied to a temporary file and read member by member; the 664 MB corrective array is streamed one hidden unit at a time.

### the quantization
- refers-to: convert.py :: block, sparse_rows
- kind: rationale
- logged: v0.1.0 · 2026-12-20

Each shape (identity, expression, corrective unit, MPFB target) keeps only the vertices that move, a 16-bit integer per coordinate and one float scale (the largest magnitude over 32767). The step is below 0.001 mm for every MHR shape. 16 bits rather than 8 because correctives sum over up to 3000 active units. Indices are 16-bit when the body has at most 65,536 vertices (both bodies here). Result: MHR LOD 1 in 18.3 MB (the floats would be 690 MB), MPFB2 in 4.7 MB. `round()` and IEEE single precision through `struct` make the bytes the same on every machine, which `pack.py --check` relies on.

### the joint regressor
- refers-to: convert.py :: nearest, regressor, NEAREST
- kind: decision
- logged: v0.1.0 · 2026-12-20

MHR's published skeleton does not move with the identity shape. The brief asks for the skeleton from the shape, so each joint (except the world root) gets a regressor: the 24 rest vertices nearest it, weighted by inverse squared distance, normalized; frg-body moves the joint by the weighted displacement of those vertices. At zero identity the skeleton is exactly the published one. 24 was chosen on our own bodies so a joint inside a limb averages a ring of surface around it (a symmetric thickening leaves it in place, a lengthening moves it). MPFB2's rig places each joint at the mean of its joint cube's eight helper vertices, which every target moves too, so its regressor is that mean.

### the crown
- refers-to: convert.py :: crown, CROWN
- kind: decision
- logged: v0.1.0 · 2026-12-20

The height pin measures from the lowest rest vertex to the highest crown vertex. The crown is the rest vertices above 92 % of the base height, our constant: it holds the top of the head on both bodies and nothing of a raised arm, since both rest in an A pose.

### MPFB2's corners
- refers-to: convert.py :: convert_mpfb2, macro_axes, MPFB_CONTROLS
- kind: decision
- logged: v0.1.0 · 2026-12-20

The base mesh is the neutral body; gender and age live in the ancestry targets (african, asian, caucasian by gender and age) and muscle and weight in the universal corners. To keep one ancestry-neutral body the three ancestry targets of each corner are averaged with equal weights at conversion (24 files become 8 components). The breakpoints of each axis are read from MPFB2's own `macro.json` (CC0 data) and stored as points; frg-body interpolates between neighbouring points and multiplies across axes, which is plain multilinear interpolation. Height and proportion corners (another 252 files) are left out: the height pin sets height exactly. The 17 regional controls are the measurement and volume pairs an outfit fit needs; a slider table over them is the owner team's to author.

### what MPFB2 keeps
- refers-to: convert.py :: convert_mpfb2
- kind: rationale
- logged: v0.1.0 · 2026-12-20

The OBJ holds the body (13,380 vertices, the first in the file) and helper geometry (tights, joint cubes). The converter keeps the body and appends the helper vertices of the 53 joint cubes the game engine rig uses (they carry target deltas too), so `mesh_vertices` is the body and the rest only place joints. The game engine rig was picked over the 163-bone default because its names and 53 joints match what the presets and the apps need; its weights have at most 7 influences. Faces stay quads; frg-body triangulates them.

## pack.py

### text from git, data from checked upstream files
- refers-to: pack.py :: committed, sources, fetch, licences
- kind: rationale
- logged: v0.1.0 · 2026-12-20

As in form3d's pack, text comes from a commit, never the working tree. The data cannot: it is built from upstream files fetched by address and checked by SHA-256 (or taken from a local copy, checked the same way). A wrong byte stops the pack. The licence copies in `licences/` must equal the upstream files exactly, so the archive's licence is the one the data was published under.

### what the record binds
- refers-to: pack.py :: CHECKED
- kind: decision
- logged: v0.1.0 · 2026-12-20

`--check` compares the version, the asset name, the archive's SHA-256 and the per-file hashes. The per-file hashes let an app or a reviewer check one body without the archive. The source commit is the last commit that changed the packed text or the tools, not the record itself.

## bodies.json

### pinned release and commits, not latest
- refers-to: bodies.json :: mhr.files, mpfb2.raw
- kind: decision
- logged: v0.1.0 · 2026-12-20

MHR's README downloads from `releases/latest`, which moves. The pack names the `v1.2.2` release and commit eaa6b64 for the names file; MPFB2 files come from raw addresses at commit 2323214. LOD 0's bundle is listed with its hash for a later version but not fetched while no body needs it.
