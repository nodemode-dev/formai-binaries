# HASHOUT_LOG · form3d-gnm

Living context log for `form3d-gnm/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
form3d-gnm/
├── gnm.json             the version, the two models, every upstream file with its SHA-256
├── convert.py           upstream files to F3GNM, standard library only
├── pack.py              fetch, check, convert, pack, record
├── records/             form3d-gnm-<version>.json
├── licences/            the GNM repository's licence file, byte for byte, and the tongue meshes' MIT licence
├── LICENSE, NOTICE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · the tongue's MIT licensor and adults (0.1.1); why a separate data pack; the sources and their licence; patents
- convert.py · no quantization; sparse runs and signed zeros; derived triangles; a regressor that is not zero stops it (0.1.1); what is refused
- pack.py · text from git, data from checked upstream files; Hugging Face and GitHub addresses
- gnm.json · pinned revision and commit, not latest

## the pack as a whole

### the tongue's MIT licensor; adults (0.1.1)
- refers-to: NOTICE.md; licences/Medina-tongue-MIT.txt; pack.py :: TONGUE, the record's licences
- kind: fix
- logged: v0.1.1 · 2026-12-21

An independent review read GNM's LICENSE file to its end: after the Apache-2.0 text, "Third-Party Component Licenses" says the tongue animation meshes were adapted from work by Salvador Medina under the MIT License. 0.1.0 carried that file whole, so the text did travel, but nothing we wrote named him. Now NOTICE names him beside Google, the MIT text is a file of its own (its words checked against the upstream file), the record's licences have a row for the tongue, the release notes say it, and `pack.py` refuses to pack without it. The same review asked about ages: the technical report gives no youngest age, and GNM's own evaluation cards (`gmr_head_v4_0.md`, `glr_head_v4_0.md`, `openxr_expression_mapper.md` at the pinned commit) group subjects as 13-19, 20-35, 36-55 and 56+, so the space includes teenagers' faces. The data stays whole (frg-gnm must evaluate GNM exactly); the limit is in frg-gnm, and NOTICE and README say so. 0.1.0 was never published; 0.1.1 is the first release.

### why a separate data pack
- refers-to: README.md; ../form3d/crates/frg-gnm
- kind: decision
- logged: v0.1.0 · 2026-12-21

The same reason as form3d-bodies: form3d's archive is source, and a 64 MB head would make every app's build carry it. The weights are their own pack, tag and record; `frg-gnm` takes bytes and does no I/O, so a browser build fetches the same file. Built in the form3d-bodies pattern (`pack.py`, `records/`, the workflow with the tag trigger `form3d-gnm-*`).

### the sources and their licence
- refers-to: gnm.json; NOTICE.md; licences/GNM-LICENSE.txt
- kind: decision
- logged: v0.1.0 · 2026-12-21

The provenance record (`/home/claude/data/PROVENANCE.md`, the GNM row): code and weights Apache-2.0 (the GNM repository's LICENSE; the model card: "This project and model weights are licensed under the Apache License, Version 2.0"; Hugging Face metadata `license: apache-2.0`, not gated). The weights revision's root has no LICENSE file (asked for, it answers "Entry not found"), so the licence copy is the GNM repository's, byte for byte, and `pack.py` checks it against the upstream file; the model card at that revision is pinned in `gnm.json` by its SHA-256 as the record of the weights' licence statement. Neither source has a NOTICE file; ours gives Google's copyright line, the report to cite and the change list (Apache-2.0 section 4). The landmarks and decoders come from the code repository at the same commit the frg-gnm port was read from (84f17b6).

### patents
- refers-to: convert.py :: LEFT_OUT; ../form3d/crates/frg-gnm/HASHOUT_LOG.md :: patents
- kind: decision
- logged: v0.1.0 · 2026-12-21

GNM's pose corrective regressor is not carried: applying learned pose-dependent offsets before skinning is claimed by US 10,395,411 B2 and US 11,017,577 B2 (both active to 2036), and every value of the published regressor is zero. The full check is in frg-gnm's log. The META section records that the published regressor has no non-zero value, so a later version that changes that is noticed.

## convert.py

### no quantization
- refers-to: convert.py :: sparse_basis, f32
- kind: decision
- logged: v0.1.0 · 2026-12-21

frg-gnm must evaluate GNM exactly (the brief's bar is 1e-5 m against GNM's NumPy backend). form3d-bodies' 16-bit quantization would cost about 2e-6 m typical and up to 1e-5 m over GNM's 636 components, so every float is copied bit for bit. Measured result: 3e-8 m, float rounding.

### sparse runs and signed zeros
- refers-to: convert.py :: sparse_basis
- kind: decision
- logged: v0.1.0 · 2026-12-21

Each component keeps the runs of vertices it moves. The first conversion kept every vertex whose bits were not all zero and came out at 101 MB: much of the published bases is negative zero. A vertex whose three deltas are zero of either sign is now left out (adding a signed zero to a sum changes nothing), and the full head is 64 MB (identity 41 MB, expression 18 MB), the OpenXR head 40 MB.

### derived triangles
- refers-to: convert.py :: convert
- kind: decision
- logged: v0.1.0 · 2026-12-21

GNM publishes both quads and triangles. Found on the data: the triangles are every quad's corners (0, 1, 2), then every quad's (2, 3, 0), and the triangle texture coordinates follow the same rule. The converter checks both equalities on every file and stops if a later file breaks them, so frg-gnm derives exactly GNM's triangles.

### a pose corrective regressor that is not zero stops the conversion (0.1.1)
- refers-to: convert.py :: convert
- kind: fix
- logged: v0.1.1 · 2026-12-21

The converter counted the regressor's non-zero values into META and went on. Both v4.0 files have none, but a later release with real values would have lost them silently. Dropping them changes the model and applying them is what the patents claim, so that is the owner's decision: the converter now stops and says so.

### what is refused
- refers-to: convert.py :: convert, Npy
- kind: decision
- logged: v0.1.0 · 2026-12-21

Object and pickled arrays (the reader accepts float32, int32, int64 and fixed-width strings only), arrays the converter does not know, and a rotation frame, deformation rig or skeletal mapping (GNM's code supports them; v4.0 has none, and carrying them needs a new format and frg-gnm code). The decoders must chain (each layer's input is the last one's output, the first takes latent plus condition) and end at the model's component count.

## pack.py

### text from git, data from checked upstream files
- refers-to: pack.py :: committed, fetch, sources
- kind: decision
- logged: v0.1.0 · 2026-12-21

As form3d-bodies: the text files come from git at the ref, the upstream files from the cache, a local copy or the network, each checked against `gnm.json` before use; the archive is an uncompressed tar with fixed metadata, so the same commit and files give the same SHA-256 anywhere and CI can rebuild and compare it. Hugging Face's `resolve` address redirects to its content network; `urllib` follows the redirect and the SHA-256 is what binds the file. The full pack takes about 15 s here (conversion 13 s) once the 87 MB of weights are cached.

## gnm.json

### pinned revision and commit, not latest
- refers-to: gnm.json
- kind: decision
- logged: v0.1.0 · 2026-12-21

The weights at Hugging Face revision e79c193 and the code files at GNM commit 84f17b6, the ones the provenance record cleared and frg-gnm was checked against; both npz digests equal the `checksums.sha256` the weights repository publishes. A newer GNM release is a new pack version.
