# HASHOUT_LOG · form3d-groom

Living context log for `form3d-groom/`. The reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
form3d-groom/
├── groom.json          the version, the .fgroom format, the reader, the minimum counts
├── hair.json           29 hairstyle recipes
├── brows.json          12 brow styles
├── lashes.json         8 lash styles
├── pack.py             check, write .fgroom files and library.json, pack, record
├── records/            form3d-groom-<version>.json
├── LICENSE, NOTICE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · why a separate data pack; recipes, not meshes; no licences folder
- hair.json · how the styles were authored and checked; the classes
- brows.json, lashes.json · how they were authored and checked
- pack.py · text from git; the checks; Python writes the files frg-groom reads

## the pack as a whole

### why a separate data pack
- refers-to: README.md; ../form3d/crates/frg-groom
- kind: decision
- logged: v0.1.0 · 2026-12-21

The full-scope plan (section 4) lists `form3d-groom` 0.1.0 among the round's packs: our hairstyle library, brow styles and lash styles, published from formai-binaries in the form3d-bodies style with its own folder, tag, record and workflow. The library is data an app offers, not code every build needs, so it stays out of the form3d source archive.

### recipes, not meshes
- refers-to: hair.json; ../form3d/crates/frg-groom/src/recipe.rs
- kind: decision
- logged: v0.1.0 · 2026-12-21

Plan 4.1: every style is an editable record rather than a frozen mesh. A recipe grows on whichever head the user has (both bases, any shape) in about 0.01 to 0.04 s, so solved guides are not shipped; the files stay a few kilobytes each and the archive 100 kB.

### no licences folder
- refers-to: NOTICE.md
- kind: decision
- logged: v0.1.0 · 2026-12-21

form3d-bodies carries `licences/` for its upstream data's licence files. This pack has no upstream data, so it has no such folder; `NOTICE.md` says so and names the published hair absorption coefficients the colours use (physical constants in frg-groom, not data here).

## hair.json

### the library redone for form3d 0.16.0
- refers-to: hair.json; groom.json :: version, reader
- kind: decision
- logged: v0.2.0 · 2026-12-21

Round 5's quality bar lists the styles a person must recognise: buzz, crew, short textured, side part, slick back, bob, lob, shoulder-length straight, shoulder-length waves, long straight, long layers, long curls, ponytail, high bun, low bun, braids (two), afro, coils, twists, locs, pixie, undercut, curtain bangs, mullet. 0.2.0 keeps the 0.1.0 ids the bar names (textured_crop, side_part_taper, slicked_back, bob_blunt, lob_wavy, shoulder_straight, shoulder_waves, long_straight, long_curls, ponytail_high, low_bun, afro, short_coils, locs, pixie, undercut, curtain_mid, mullet, buzz, crew), adds long_layers, bun_high, braids and twists, keeps bob_a_line, curly_top_fade, long_waves, shag and ponytail_low, and drops top_knot (the high bun replaces it). Every style now gives `per_cm2` (160 to 170 for most, 220 for short coils, 300 for the afro: the render target, in the range of 150 to 300 strands per square centimetre of real scalp hair; apps preview at a level of detail, which frg-groom widens to keep coverage), its clumps and their profile (straight and wavy hair clumps from mid-length to tapered tips, curls from near the root, locs and twists as ropes), sub-clumps for long hair, and for textured hair the curl's start and flatness; curly lengths were lengthened because curls now keep their length and draw up (long curls 0.6 to 0.68 m of hair hang to below the shoulders). Very short styles carry a wider fibre (radius scale 1.3 to 1.6) so the preview still covers the scalp. Slicked back has no whorl. Seeds 101 to 130.

### how they were checked in 0.2.0
- refers-to: hair.json
- kind: rationale
- logged: v0.2.0 · 2026-12-21

Each style was grown on the MHR and MPFB2 heads (1.72 m, relaxed stance), its fibres made with `frg_groom::fibres_on` at a preview factor of 0.3, and rendered front, side and back with form3d-view 0.16.0's hair pass in a scratch program (not committed); every image was looked at, and the styles were tuned in rounds until each read as its name (the round's notes list the renders and what is still weak).

### how the styles were authored and checked
- refers-to: hair.json
- kind: rationale
- logged: v0.1.0 · 2026-12-21

Written by hand as frg-groom recipes and tuned in rounds: each style was grown on the default MHR and MPFB2 heads (1.72 m), its fibres made and refit, and rendered from the front, three-quarter, side and back with form3d-view in a scratch program; the numbers checked were guide lengths, fibre points inside the head or body (at most 21 of 1.3 million on any style, none on most), root counts at the nape, and the views by eye. Short styles carry more followers with more spread and little clump, since short hair should not bunch; curly and coily styles give their curl radius room through the clearance. Lengths are metres; region lengths make fades, undercuts and layers; the hem height is metres from the chin. Seeds 101 to 126.

### the classes
- refers-to: hair.json :: length_class, texture_class
- kind: decision
- logged: v0.1.0 · 2026-12-21

`length_class` (very short, short, chin, medium, shoulder, long) and `texture_class` (straight, wavy, curly, coily, locs) are for an app's filters; frg-groom ignores them, and `pack.py` copies them into `library.json` and leaves them out of the `.fgroom` files.

## brows.json, lashes.json

### how they were authored and checked
- refers-to: brows.json; lashes.json
- kind: rationale
- logged: v0.1.0 · 2026-12-21

Brows in millimetres on frg-groom's brow chart (inner end, arch peak, tail, thickness, density, hair length and angle at three points, lift, bend, jitter), from 178 to 1,134 hairs for the pair; lashes as two profiles (length and curl at the inner corner, middle and outer corner), density per millimetre of lid, clump, thickness and lower-lash share. Every style was grown on both heads and rendered close up from the front and three-quarter; no brow hair point lies inside the skin on either head, and lash coverage maps cover 7 to 17 % of their area. Seeds 201 to 212 and 301 to 308.

## pack.py

### text from git
- refers-to: pack.py :: committed
- kind: rationale
- logged: v0.1.0 · 2026-12-21

As in form3d and form3d-bodies: every input comes from git at a ref, never the working tree, so a record names exactly what a commit packs.

### the checks
- refers-to: pack.py :: check, numbers
- kind: decision
- logged: v0.1.0 · 2026-12-21

The minimum counts from `groom.json` (24, 12, 8), unique lower-case ids, the fields frg-groom needs for each kind, every number finite and within a million, guide counts 1 to 480, lengths 0 to 1.5 m, and no em dash in any text. A style that fails stops the pack.

### Python writes the files frg-groom reads
- refers-to: pack.py :: fgroom; ../form3d/crates/frg-groom/src/file.rs
- kind: decision
- logged: v0.1.0 · 2026-12-21

The pack is standard-library Python like the others, so it writes the `.fgroom` container itself: the magic, format 1, one section entry, and the META JSON with sorted keys and no spaces (deterministic bytes). The archive was read back by frg-groom in the scratch program: every one of the 46 files parsed with `GroomFile::from_bytes`, and every hairstyle grew on both heads from the file.
