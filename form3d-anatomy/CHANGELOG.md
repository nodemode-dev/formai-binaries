# form3d-anatomy changes

## v0.1.0 · 2026-12-20

- The first anatomy pack, for form3d's `frg-tissue` (form3d 0.12.0), F3ANAT format 1.
- `anatomy/skull.f3anat`: 22 skull bones of BodyParts3D 4.0 (CC BY 4.0, DBCLS) in the form3d body frame, simplified on a 3 mm grid (15,485 vertices, 31,790 triangles), with 16 bony landmarks and their soft-tissue depths (13 under `frg-facesolve` face markers, 3 for the back and sides of the head) and 27 muscle path cables (9 brow, 18 mouth), all ours.
- `convert.py` (standard-library Python), `pack.py` (fetches and checks the upstream archive and the CC BY 4.0 text against `anatomy.json`, converts, packs reproducibly, writes the record; `--check`, `--local-bp3d`), `NOTICE.md` with the attribution line and the change list, and the `form3d-anatomy` workflow that checks pull requests and publishes the tag.
