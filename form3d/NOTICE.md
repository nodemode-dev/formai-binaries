# form3d notice

form3d
Copyright 2026 NodeAgentc, Inc.

This product is licensed under the Apache License, Version 2.0 (see `LICENSE`).

## Where the code comes from

The `frg-*` crates in `crates/` are FormRig's (nodemode-dev/formrig, Apache-2.0, Copyright 2026 NodeAgentc, Inc., the same owner), copied unchanged from FormRig's `native/crates/` at commit ed87c64: `frg-core`, `frg-drive`, `frg-skin`, `frg-weights`, `frg-control`, `frg-face`, `frg-facefit`, `frg-morph`, and `frg-anim`, `frg-analyze` and `frg-rig`, which they need. `frg-body`, the parametric body, was written for form3d (0.3.0) by the same owner from a behaviour specification; it contains no third-party data: it reads the separate form3d-bodies data pack, whose Momentum Human Rig (Apache-2.0, Meta Platforms, Inc. and affiliates) and MPFB2 (CC0) bodies carry their own notice in that pack. `form3d-view`, the viewport, was written for form3d (0.2.0) by the same owner; its shading uses published methods only (GGX with height-correlated Smith visibility, the Schlick Fresnel term, Karis's analytic environment BRDF approximation and Narkowicz's fit of the ACES curve). FormRig is an independent work written from a behaviour specification and from published methods. Apart from the owner's own form-family code, it contains no source code, assets, text or trademarks taken from any other application, and neither does form3d. Products named in the documentation are named only to describe compatibility; form3d is not affiliated with or endorsed by their owners.

## Third-party material

| Item | Licence | Where | What it asks |
| --- | --- | --- | --- |
| ICT-FaceKit Light (neutral head, tongue, teeth and eyeball geometry, landmark indices, 53 expression shapes), Copyright (c) 2020 USC Institute for Creative Technologies, https://github.com/ICT-VGL/ICT-FaceKit | MIT | `crates/frg-facefit/assets/ict_face.bin`, compiled into every build that links `frg-facefit` | keep the copyright and permission notice and say what changed. Changes (made in FormRig): converted to metres and a compact binary, lacrimal, eye blend, occlusion and eyelash parts dropped, gums and tongue vertices reordered and split into parts, the expression shapes renamed to ARKit names (browInnerUp and cheekPuff are sums of the left and right shapes), and a tongueOut shape added. The full change list and the licence text are in `THIRD-PARTY-NOTICES.txt` and `crates/frg-facefit/assets/CREDITS.md`. The 100 identity PCA shapes and the full ICT Face Model (a different USC licence) are not used |
| glam, serde, serde_core, serde_json, itoa, memchr, zmij (compiled in); serde_derive, proc-macro2, quote, syn, unicode-ident (compiling only) | MIT OR Apache-2.0, Unlicense OR MIT (memchr), MIT (zmij), with Unicode-3.0 data in unicode-ident | downloaded from crates.io by cargo; not inside the archive | used under MIT; keep the notice. Versions and texts in `THIRD-PARTY-NOTICES.txt` |
| wgpu 30 (wgpu, wgpu-core, wgpu-hal, wgpu-types, naga) and the crates it needs for `form3d-view`: the Vulkan, Metal, Direct3D 12 and GL bindings (ash, objc2 and its Metal and Quartz crates, the windows crates, glow, khronos-egl, libloading, wayland-sys), raw-window-handle, and their helpers; 114 locked packages in all (111 new crates, a second hashbrown and jni-sys, and syn 2 beside FormRig's syn 3) | MIT OR Apache-2.0 for most; MIT only (block2, cfg_aliases, objc2 and others); Apache-2.0 only (codespan-reporting, gl_generator, glutin_wgl_sys, khronos_api, spirv); Zlib (foldhash, slotmap); ISC (libloading) | downloaded from crates.io by cargo; not inside the archive; each build compiles only its own platform's crates | keep each crate's notice. The full list with versions, the licence each is used under and the Zlib and ISC texts is in `THIRD-PARTY-NOTICES.txt` |

An app that links `frg-facefit` ships the face template and must carry the ICT-FaceKit notice and change list in its own `NOTICE.md` and `THIRD-PARTY-NOTICES.txt`. An app that links only the other crates ships no third-party data from form3d. An app that offers bodies through `frg-body` gets the body data from the form3d-bodies pack, not from form3d, and carries that pack's notice rows (MHR Apache-2.0 notice and change list, MPFB2 CC0 credit) for the bodies it offers.

## Not used

form3d holds no C code and no build script, and no crate other than `form3d-view` (which talks to the GPU through wgpu) does I/O: FormRig's `frg-io` (which builds the ufbx C library), `frg-ai`, `frg-commands`, `frg-py` and the other app crates stay in FormRig. FormRig's "not used, by policy" list (its `LICENSES.md`) applies here in full.
