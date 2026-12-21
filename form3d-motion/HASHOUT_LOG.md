# HASHOUT_LOG · form3d-motion

Living context log for `form3d-motion/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
form3d-motion/
├── motion.json          the version, the formats, the pinned intermediate and licence
├── convert.py           intermediate JSON to F3CLIP, F3MAP and F3MIDX, standard library only
├── pack.py              check, convert, pack, record; --check, --check --text-only, --verify
├── records/             form3d-motion-<version>.json
├── licences/            the upstream licence file, byte for byte
├── LICENSE, NOTICE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · why a separate data pack; why from the intermediate and not from FBX; why the release goes through a draft
- convert.py · the bind; which joints; the tracks and their precision; the map; the index; file names
- pack.py · what the record binds; the three checks
- motion.json · pinned intermediate and licence

## the pack as a whole

### why a separate data pack
- refers-to: README.md; ../form3d/crates/frg-motion
- kind: decision
- logged: v0.1.0 · 2026-12-20

The full-scope plan (section 4) puts the converted Rocketbox clips in their own pack, form3d-motion, built like form3d-bodies: 82 MB of clips must not ride inside the form3d source archive or any app's installer, and `frg-motion` takes bytes and does no I/O, so a browser build fetches the same files. The pack has its own folder, tag (`form3d-motion-<version>`, which form3d's own `form3d-[0-9]*` trigger and form3d-bodies' `form3d-bodies-*` trigger cannot match, nor this one theirs), record and workflow. The plan's stance library is not in this pack: frg-pose already compiles its 24 stances in as data (form3d 0.7.0), and duplicating them here would give two sources for one table.

### why from the intermediate and not from FBX
- refers-to: convert.py; motion.json :: intermediate
- kind: decision
- logged: v0.1.0 · 2026-12-20

Plan 4.2: the pack never ships FBX and form3d never links an FBX reader; a one-off conversion outside the repositories reads the clips. That step (ufbx through Python, one file per process) produced a neutral JSON restatement of every clip, sampled at its own 30 fps with no resampling, checked against ufbx's own evaluation to 5 micrometres. This pack's converter reads only that JSON, so nothing here parses FBX, and the converter in the repository is the step from a plain, documented format to ours, as form3d-bodies' converter is from MHR's and MPFB2's files.

### why the release goes through a draft
- refers-to: ../.github/workflows/form3d-motion.yml; pack.py :: verify
- kind: decision
- logged: v0.1.0 · 2026-12-20

form3d-bodies' workflow rebuilds its archive from upstream files it can download. The intermediate is not published anywhere (1.1 GB, made once), so a workflow cannot rebuild this archive. Rather than publish whatever is uploaded, the release is split: the archive is built where the intermediate is (`pack.py --clips`, which also writes the record that is committed), uploaded to a draft release named by the tag, and the tag's workflow then checks the draft's archive against the committed record file by file (`pack.py --verify`: the archive's SHA-256, every member's SHA-256 and the text files against the commit) before it adds the record, `SHA256SUMS` and the notes and publishes. A pull request runs `pack.py --check --text-only`, which checks everything the committed text decides. A published release is never replaced.

## convert.py

### the bind
- refers-to: convert.py :: clip_bytes, RIGS
- kind: decision
- logged: v0.1.0 · 2026-12-20

The intermediate's rest values are each clip's first frame (to 0.00002 degrees), not a bind, and spec 2.5 calibrates against the clip's actual bind. Each clip's bind is therefore its avatar's bind pose from the rig files (`Female_Adult_01` for `f_`, `Male_Adult_01` for `m_`; checked there against the skin cluster bind matrices to 0.0002 cm) for every rotation the rig has and for the root's height, with the clip's own bone lengths for every other translation, since the clips' skeletons differ slightly in length from the avatars' and the clip's frames are made with its own. End sites the rig lacks keep the clip's first-frame values.

### which joints
- refers-to: convert.py :: kept, HEAD_KEEP, DROP
- kind: decision
- logged: v0.1.0 · 2026-12-20

Kept: the body, both hands with all fingers, both feet with the toe, the head's end site, both eyes and the jaw, with their end sites (frg-motion uses end sites to find where a chain ends). Left out: the `Bip01 Footsteps` dummy (Max's footstep helper, not a bone) and the 25 facial bones with their 25 end sites, which neither MHR nor MPFB2 has a counterpart for (MHR's face is blend shapes, MPFB2's game rig has no face); 72 of the clip skeleton's 123 joints stay. A face rig lane can map the facial bones later from the intermediate. End sites carry no rotation track (a leaf's rotation moves nothing), and the six with a scale of -1 keep no scale, which the intermediate already dropped.

### the tracks and their precision
- refers-to: convert.py :: clip_bytes, pack_quat, STILL, MOVED
- kind: decision
- logged: v0.1.0 · 2026-12-20

A joint gets a rotation track when some frame is more than 2e-5 rad from its bind, a single value when every frame is within that of the first; a translation track for the root always and for any joint whose translation leaves its bind by more than 5 micrometres, the intermediate's own rule. Rotations are packed smallest-three in 48 bits (the largest component made positive, its index in two bits, the others in 15 bits over [-1/sqrt 2, 1/sqrt 2]): measured over 200,000 random rotations the worst error is 1.3e-4 rad; translations are 16-bit steps over each track's range written as f32 low and step, the values quantised against those f32 numbers so the reader gets them back exactly. `math.floor(x + 0.5)` and IEEE single precision through `struct` make the bytes the same on every machine. 1.1 GB of JSON becomes 82 MB; the fingers are most of it.

### the map
- refers-to: convert.py :: MAP, map_bytes
- kind: decision
- logged: v0.1.0 · 2026-12-20

The Rocketbox Biped skeleton by frg-motion's slots: `Bip01 Pelvis` for the pelvis (the root `Bip01` carries the travel and the same rotation), the three spine joints as one chain, neck, head, jaw, eyes; per side clavicle, upper arm, forearm, hand, `Finger0` to `Finger4` as thumb to little finger (three joints each, from the knuckle), thigh, calf, foot and toe. Biped's `L` side is the body's left (+X), checked on the bind poses. The thighs hang from the spine in Biped, which does not matter: frg-motion carries world rotations relative to the bind.

### the index
- refers-to: convert.py :: index_bytes
- kind: decision
- logged: v0.1.0 · 2026-12-20

The category is the intermediate's guess from the clip name (its README gives the rules), carried over unreviewed and said so in the README; the performer comes from the prefix. Seconds are first to last frame, as frg-motion's `Clip::duration` gives for a clip that does not loop.

### file names
- refers-to: convert.py :: file_name, convert
- kind: decision
- logged: v0.1.0 · 2026-12-20

Some Rocketbox names have a space (`f_social loafing_left`); files take an underscore for it so no path in the archive has a space, the clip keeps its own name inside, and the converter stops if two clips would share a file.

## pack.py

### what the record binds
- refers-to: pack.py :: CHECKED, main
- kind: decision
- logged: v0.1.0 · 2026-12-20

As form3d-bodies': `--check` compares the version, the asset name, the archive's SHA-256 and every file's hash, and the source commit is the last commit that changed the packed text or the tools. The record also lists the clip counts by variant and category and the formats, so an app can check what it reads without opening the archive.

### the three checks
- refers-to: pack.py :: text_problems, intermediate, verify
- kind: rationale
- logged: v0.1.0 · 2026-12-20

`--check` rebuilds from the intermediate and compares with the record. `--check --text-only` needs no intermediate: the formats in `motion.json` and `convert.py` agree, the licence copy is the pinned upstream file, and every committed text file has the hash the record lists. `--verify ARCHIVE` checks a built archive against the committed record and the commit's text, and writes the release's side files. Text always comes from git at a ref, never the working tree.

## motion.json

### pinned intermediate and licence
- refers-to: motion.json
- kind: decision
- logged: v0.1.0 · 2026-12-20

The intermediate is pinned by the SHA-256 of its own `SHA256SUMS` (which lists every clip, rig, the index and the licence copy), and `pack.py` checks every listed file before converting. The licence file is pinned by the SHA-256 of Microsoft-Rocketbox's `LICENSE.md`, fetched from the repository's `master` branch on 20 December 2026 (EST) and equal byte for byte to the intermediate's copy. The Rocketbox commit the FBX files came from is not recorded by the intermediate; the clip files' own hashes are what binds this pack.
