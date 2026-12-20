# form3d notice

form3d
Copyright 2026 NodeAgentc, Inc.

This product is licensed under the Apache License, Version 2.0 (see `LICENSE`).

## Where the code comes from

Every crate in `crates/` is FormRig's (nodemode-dev/formrig, Apache-2.0, Copyright 2026 NodeAgentc, Inc., the same owner), copied unchanged from FormRig's `native/crates/` at commit ed87c64: `frg-core`, `frg-drive`, `frg-skin`, `frg-weights`, `frg-control`, `frg-face`, `frg-facefit`, `frg-morph`, and `frg-anim`, `frg-analyze` and `frg-rig`, which they need. FormRig is an independent work written from a behaviour specification and from published methods. Apart from the owner's own form-family code, it contains no source code, assets, text or trademarks taken from any other application, and neither does form3d. Products named in the documentation are named only to describe compatibility; form3d is not affiliated with or endorsed by their owners.

## Third-party material

| Item | Licence | Where | What it asks |
| --- | --- | --- | --- |
| ICT-FaceKit Light (neutral head, tongue, teeth and eyeball geometry, landmark indices, 53 expression shapes), Copyright (c) 2020 USC Institute for Creative Technologies, https://github.com/ICT-VGL/ICT-FaceKit | MIT | `crates/frg-facefit/assets/ict_face.bin`, compiled into every build that links `frg-facefit` | keep the copyright and permission notice and say what changed. Changes (made in FormRig): converted to metres and a compact binary, lacrimal, eye blend, occlusion and eyelash parts dropped, gums and tongue vertices reordered and split into parts, the expression shapes renamed to ARKit names (browInnerUp and cheekPuff are sums of the left and right shapes), and a tongueOut shape added. The full change list and the licence text are in `THIRD-PARTY-NOTICES.txt` and `crates/frg-facefit/assets/CREDITS.md`. The 100 identity PCA shapes and the full ICT Face Model (a different USC licence) are not used |
| glam, serde, serde_core, serde_json, itoa, memchr, zmij (compiled in); serde_derive, proc-macro2, quote, syn, unicode-ident (compiling only) | MIT OR Apache-2.0, Unlicense OR MIT (memchr), MIT (zmij), with Unicode-3.0 data in unicode-ident | downloaded from crates.io by cargo; not inside the archive | used under MIT; keep the notice. Versions and texts in `THIRD-PARTY-NOTICES.txt` |

An app that links `frg-facefit` ships the face template and must carry the ICT-FaceKit notice and change list in its own `NOTICE.md` and `THIRD-PARTY-NOTICES.txt`. An app that links only the other crates ships no third-party data from form3d.

## Not used

form3d holds no C code, no build script and no I/O crate: FormRig's `frg-io` (which builds the ufbx C library), `frg-ai`, `frg-commands`, `frg-py` and the other app crates stay in FormRig. FormRig's "not used, by policy" list (its `LICENSES.md`) applies here in full.
