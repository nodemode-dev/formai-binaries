# HASHOUT_LOG · form3d-anatomy

Living context log for `form3d-anatomy/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
form3d-anatomy/
├── anatomy.json         the version, the grid, the upstream archive with its SHA-256, the bones, the licence text's source
├── landmarks.json       our bony landmarks and soft-tissue depths
├── cables.json          our muscle path cables
├── convert.py           BodyParts3D bones to F3ANAT, standard library only
├── pack.py              fetch, check, convert, pack, record
├── records/             form3d-anatomy-<version>.json
├── licences/            CC-BY-4.0.txt, byte for byte the SPDX text
├── LICENSE, NOTICE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · why a data pack; which BodyParts3D release and which bones
- convert.py · the frame; the 3 mm grid; one file, not one per base
- landmarks.json · which points, the depths and where they come from
- cables.json · our paths, the depth fraction, the groups
- pack.py · the BodyParts3D address; the licence text

## the pack as a whole

### why a data pack
- refers-to: README.md; ../form3d/crates/frg-tissue/src/atlas.rs
- kind: decision
- logged: v0.1.0 · 2026-12-20

The plan (PLAN_full_scope.md section 4) puts the skull atlas and the muscle cables in their own pack, like the bodies: 577 KB of data that only facial tissue needs, under a licence (CC BY 4.0) that asks for attribution wherever it is shown, so an app fetches it when the user turns facial tissue on and shows the credit line in its About panel (the owner's decision 8). `frg-tissue` takes the bytes and does no I/O (form3d law 4). The tooth templates the plan's table also lists under this pack are the mouth lane's (`frg-mouth` builds its own crown shapes), so this version carries none.

### which BodyParts3D release and which bones
- refers-to: anatomy.json :: bodyparts3d
- kind: decision
- logged: v0.1.0 · 2026-12-20

BodyParts3D 4.0, the part_of build-up at 99 % reduction, is the release the provenance record cleared (CC BY 4.0 on the current licence page; older copies elsewhere are CC BY-SA 2.1 Japan and are not used). The part_of archive has each bone as one whole part (the is_a archive splits some), which is what a closest-point query wants. 22 bones make the skull the tissue cage needs: the vault (frontal, parietals, occipital, temporals), the base parts that face the cage (sphenoid, ethmoid, vomer, palatines, conchae), the face (nasals, lacrimals, zygomatics, maxillae) and the mandible. Teeth, cartilage and soft parts are left out: the nose and ear cartilage are tissue, not bone, in the cage.

## convert.py

### the frame
- refers-to: convert.py :: read_obj, FRAME
- kind: decision
- logged: v0.1.0 · 2026-12-20

BodyParts3D's OBJ is in millimetres with z up and the face towards minus y. The form3d bodies are y up with the face towards plus z and the subject's left at plus x (`frg-facesolve` names its markers that way), so the atlas is written as (x, z, -y), a proper rotation. It keeps the source's size and place; registration in `frg-tissue` maps it per head, so nothing here depends on a base.

### the 3 mm grid
- refers-to: convert.py :: cluster; anatomy.json :: cell_mm
- kind: decision
- logged: v0.1.0 · 2026-12-20

The 22 bones hold about 75,000 vertices; facial tissue only asks for the closest bone point under the skin, and soft-tissue depths are 5 to 15 mm. Vertex clustering on a 3 mm grid per bone (cells by floor of the coordinate, each cell's mean, collapsed and repeated triangles dropped) keeps 15,485 vertices, errors well under the depths, and is plain and deterministic: the same zip gives the same bytes (the conversion ran twice to the same SHA-256). Bones are clustered one at a time so a cell never merges two bones, and each bone stays one contiguous run, which `frg-tissue` uses to tell the vault from the face.

### one file, not one per base
- refers-to: ../form3d/crates/frg-tissue/src/register.rs
- kind: decision
- logged: v0.1.0 · 2026-12-20

The lane brief says the skull is registered to the MHR and MPFB2 heads. Registration is done in `frg-tissue` at load, against the head of the shape in use, so a shaped head gets a fitted skull and the pack carries one atlas and the landmark pairs rather than one frozen copy per default base. Measured: MPFB2 landmark misfit after the similarity 1 to 11 mm, after the warp 0.3 to 2.6 mm; MHR 2.8 to 15 mm, then 0.3 to 2.6 mm.

## landmarks.json

### which points, the depths and where they come from
- refers-to: landmarks.json
- kind: decision
- logged: v0.1.0 · 2026-12-20

13 landmarks sit under the face markers `frg-facesolve` finds on every base (vertex, glabella, nasion, anterior nasal spine, prosthion, infradentale, pogonion, the supraorbital points, the malar points, gonion), and three more under the back and sides of the head (opisthocranion, both euryons), which carry no marker and keep the warp from bending the vault. The points were found on the atlas by our own rules (frontmost or deepest points of the midline profile in height bands, frontmost or outermost points of each bone in boxes) and written down rounded to half a millimetre; nose tip, eyes, ears, nostrils and the mouth line have no bone under them and are left out. Depths are rounded adult means of the kind the craniofacial soft-tissue depth literature reports (Stephan and Simpson 2008 pool those tables), chosen by us per point: 5 to 6.5 mm over the vault and brow, 11 to 14 mm over the lips, chin, malar and jaw.

## cables.json

### our paths, the depth fraction, the groups
- refers-to: cables.json; ../form3d/crates/frg-tissue/src/face.rs :: FaceTissue::new
- kind: decision
- logged: v0.1.0 · 2026-12-20

27 cables for the muscles that move the face's skin: frontalis (medial and lateral strands each side), corrugator, procerus, upper orbicularis oculi, zygomaticus major, levator labii, levator labii alaeque nasi, risorius, buccinator, depressor anguli oris, depressor labii inferioris, mentalis and the upper and lower orbicularis oris. Paths follow textbook origins and insertions, drawn by us on the atlas. Points carry a depth fraction instead of an exact position: a registered point only picks the tissue column it lies in, and the fraction places it in that column, so a millimetre of registration error never puts a cable outside the cage. Jaw muscles (masseter, temporalis) run bone to bone and do not move skin, so they are not here. The `brow` group is the reduced brow model's; `mouth` goes through the full solve. Frontalis inserts at the brow over the supraorbital ridge (moved down from 8 mm above it after a render showed the forehead lifting without the brow).

## pack.py

### the BodyParts3D address
- refers-to: anatomy.json :: bodyparts3d.url
- kind: todo
- logged: v0.1.0 · 2026-12-20

The archive was supplied to the build from the DBCLS archive and is checked by its SHA-256 (`1fba9424...`); the address in `anatomy.json` is the DBCLS download path for the latest release and could not be fetched from the build sandbox (its network reaches package registries and GitHub only). If the workflow's `--check` cannot download it, the owner confirms the address on the DBCLS download page or seeds `dist/cache/bodyparts3d/` with the checked file; the hash is what binds the data either way.

### the licence text
- refers-to: anatomy.json :: cc_by_4_0; licences/CC-BY-4.0.txt
- kind: decision
- logged: v0.1.0 · 2026-12-20

BodyParts3D publishes its licence as a web page that points to Creative Commons; the pack ships the CC BY 4.0 legal text itself, taken byte for byte from the SPDX licence list at a pinned commit on GitHub, and `pack.py` refuses to pack if the committed copy differs from it.
