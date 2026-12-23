# form3d-basemeshes

The base meshes a character starts from in the Form apps: Blender Studio's Human Base Meshes 1.4.1 (CC0 1.0), converted into F3BASE files for form3d's `frg-basemesh`, and into standard GLB and OBJ files for any other tool. It is data, not code, and it does not go inside the form3d source archive: an app downloads it, checks it against the SHA-256 record it carries, and unpacks it. The realistic female body is the default a new character starts from.

Git holds only text: the converter, the joint table, the pack script, the pinned source (`basemeshes.json`), the licences and the notice. The archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `form3d-basemeshes-<version>`. A published tag is never replaced. Version 0.1.0 was replaced by 0.1.1 before release: its record stays in git as history, and it is not to be tagged.

| Tag | Assets |
| --- | --- |
| `form3d-basemeshes-<version>` | `form3d-basemeshes-<version>.tar`, `form3d-basemeshes-<version>.json` (the record), `SHA256SUMS` |

## What is inside

```
form3d-basemeshes-<version>/
  index.json               every entry: name, category, style, sex, authors, files, height, bounds, counts, shape keys, whom it depicts
  meshes/<id>.f3base       the entry for frg-basemesh: cage, finest level, texture coordinates, face sets, creases, shape keys, joints, skin weights
  export/<id>.glb          the cage as glTF binary: triangles, normals, texture coordinates, a node per part, shape keys as morph targets
  export/<id>.obj          the cage as OBJ: the authored quads with texture coordinates, an object per part, a group per face set
  export/<id>.mtl          the two materials of a body with a base layer
  thumbnails/<id>.png      256 by 256
  NOTICE.md                the credits, the CC0 dedication and every change made
  LICENSE                  Apache-2.0, for the pack's own text
  licences/CC0-1.0.md
  basemeshes.json          the version, the pinned source and the entries
  README.md
```

| Entry | Parts | Cage faces | Finest level faces (levels) |
| --- | --- | --- | --- |
| `body-female-realistic` | 3 | 11,678 | 678,528 (3) |
| `body-male-realistic` | 3 | 11,678 | 678,528 (3) |
| `body-female-stylized` | 3 | 14,164 | the cage |
| `body-male-stylized` | 3 | 14,164 | the cage |
| `body-female-primitive-realistic` | 50 | 4,604 | 73,408 (2) |
| `body-male-primitive-realistic` | 49 | 4,504 | 71,808 (2) |
| `body-female-primitive-stylized` | 51 | 4,344 | 69,232 (2) |
| `body-male-primitive-stylized` | 49 | 4,010 | 63,896 (2) |
| `head-sculpting-realistic` | 5 | 5,188 | 15,098 (1) |
| `head-animation-realistic` | 5 | 5,122 | 14,836 (1) |
| `head-stylized` | 3 | 5,798 | the cage |
| `head-planar` | 1 | 316 | 323,584 (5) |
| `head-primitive` | 11 | 1,552 | 24,576 (2) |
| `head-generic` | 1 | 316 | 1,264 (1) |
| `skull-realistic` | 1 | 11,634 | 744,576 (3) |
| `skull-planar` | 1 | 898 | 3,592 (1) |
| `skeleton-realistic` | 135 | 42,694 | 542,032 (2) |
| `jaw-realistic` | 1 | 5,058 | the cage |
| `jaw-stylized` | 1 | 6,308 | the cage |
| `eye-realistic` | 1 | 944 | the cage |
| `eye-stylized` | 1 | 832 | the cage |
| `hand-realistic` | 1 | 820 | 3,298 (1) |
| `hand-stylized` | 1 | 880 | the cage |
| `foot-realistic` | 1 | 1,481 | 5,952 (1) |
| `foot-stylized` | 1 | 798 | the cage |

## Space and size

Metres, Y up, facing +Z, the character's left at +X, as every form3d body. Bodies and the skeleton stand on y = 0 (soles reach up to 7 mm below it, as authored) and are centred on x = 0; every other entry has its own origin. Nothing was scaled: the realistic female is 1.64 m, the realistic male 1.69 m, the stylized female 1.62 m, the stylized male 1.80 m, the skeleton 1.76 m.

The two realistic bodies share one topology (the same faces over the same vertex numbers), and so do the two stylized bodies.

## Who is depicted

The pack holds all 25 assets of the bundle with every shape key. `depicts` in `index.json` is `adult` for the bodies and heads, except the stylized female: her face reads as a child's, so her head on its own (`head-stylized`) is `child` and her two bodies are `young-looking`. Two of the generic head's nine shape keys, `kid_realistic` and `kid_anime`, are children's heads: `key_depicts` marks them `child`, and so does the key in the F3BASE file. They are heads on their own, without joints. An app shows them as such and does not join them to a body.

## The stylized female is dressed

`body-female-stylized` and `body-female-primitive-stylized` wear a plain fitted base layer from the neck base to mid thigh, with short sleeves. It is the body's own surface, made plain by `convert.py`, at every level and in the GLB, the OBJ and the thumbnail. There is nothing under it: the shape Blender ships is not in the pack, and no level, shape key or option brings it back. The faces and vertex numbers are the bundle's, and the joints are where they were, so poses, rigs and sculpting work as on the other bodies.

`index.json` says so, and gives an app what it needs to colour the layer:

- `base_layer`: `true`
- `base_layer_parts`: the parts it covers, each with the face set that is the layer, or `null` when the whole part is
- `base_layer_color`: its neutral grey, linear RGBA

`frg_basemesh::BaseMesh::document` and `rigged` (form3d 0.17.2) give one material per part and no face sets, so an app that does not colour the layer draws it in the body's colour, and at a glance she then looks undressed. An app must colour it before it offers or renders either body. Take `part.at_level(level, &[])`, mark the vertices whose faces are all of that face set, carry the marks to the drawn vertices with the second value of `PolyMesh::to_mesh`, and give them to `form3d_view::Scene::set_colors`. The GLB has the layer as a second, opaque material `base_layer`, the OBJ as a group with `usemtl base_layer` and an `.mtl` beside it.

## The finest level as GLB or OBJ

The files under `export/` are the cages. The finest levels would add over 100 MB, so an app writes one when the user asks: `frg_basemesh::BaseMesh::document(level)` gives the triangles, texture coordinates and shape keys that `form3d-export` writes.

## Format

F3BASE (format 1), little-endian: the magic `F3BASE\0\0`, a format number that `frg-basemesh` checks (a newer format is refused), a JSON description and the arrays it points to. The finest level is stored as 16-bit offsets from the linear refinement of the cage, so its connectivity is derived, not stored, and the first vertices of the finest level are the vertices of every level before it. `convert.py`'s docstring has every field and the refinement rule.

## Joints

The realistic and stylized bodies carry 55 joints under FormRig's joint names (hips, spine, neck, head, eyes, jaw, arms, all five fingers, legs, toes) and a position for each of `frg-rig`'s 31 humanoid markers. Each is a weighted mean of cage vertices (`joints.json`: mostly the edge loops where the authors' face sets meet), so it follows the body when the cage is sculpted; the eyes are the middles of the eye parts. They are a starting point for a rig, not measured anatomy.

## Ready to pose

These four bodies also carry skin weights for their cage, so `frg_basemesh::BaseMesh::rigged(level, None)` gives the body at any level with its skeleton and skin, and a `frg_pose::Skeleton` for stances, IK, motion clips and pose libraries. The weights are made once by `bake/` (frg-skin's voxel bind, the arm's share set over the shoulder seam, a longer blend on the trunk, shoulders and hips) and carried to finer levels by the reader. The form3d-poses pack has its full-body and hand poses ready for all four.

## Layout

| Path | What it is |
| --- | --- |
| `convert.py` | reads the bundle with Blender's Python module (an offline tool; nothing of it ships) and writes the data; its docstring is the format |
| `joints.json` | the joints and markers of the realistic and the stylized topology |
| `bake/` | the skin weights of the posable bodies, a small Rust program on form3d's own crates (offline) |
| `pack.py` | checks the converted data against `basemeshes.json`, packs the archive and writes the record; checks a built archive for a release |
| `basemeshes.json` | the version, the format, the pinned bundle and converted data, and the entries |
| `records/form3d-basemeshes-<version>.json` | the record of each version |
| `NOTICE.md`, `LICENSE`, `licences/` | what travels with the archive |
| `HASHOUT_LOG.md`, `CHANGELOG.md` | why things are the way they are, and what each version changed |

## How an app uses it

1. Carry a copy of the record. Download `https://github.com/nodemode-dev/formai-binaries/releases/download/form3d-basemeshes-<version>/form3d-basemeshes-<version>.tar`, check its SHA-256 against the record, and unpack the top folder into the app's data folder. If the hash differs, nothing is installed. `FORM3D_BASEMESHES_ARCHIVE=/path/to/form3d-basemeshes-<version>.tar` makes the app use a local archive, still checked.
2. Read `index.json` with `frg_basemesh::Index::from_bytes`, show the entries with their thumbnails, and read the chosen one with `frg_basemesh::BaseMesh::from_bytes`. Colour the base layer of an entry that has one, as above. `frg-basemesh` does no I/O, so a browser build passes bytes it fetched.
3. Name "Human Base Meshes by Blender Studio, CC0 1.0" and the authors in the app's About panel. CC0 does not require it; we do it.

## Checks

```
python3 form3d-basemeshes/pack.py --check --text-only
python3 form3d-basemeshes/pack.py --check --data <converted data folder>
python3 form3d-basemeshes/pack.py --verify form3d-basemeshes/dist/form3d-basemeshes-<version>.tar
```

## Cutting a new version

1. Change `convert.py`, `joints.json`, `basemeshes.json` or the text on a branch of formai-binaries. Bump `version` in `basemeshes.json`, and `format` with `FORMAT` in `convert.py` when the file layout changes, which needs a form3d release whose `frg-basemesh` reads it. Add the `CHANGELOG.md` section and a `HASHOUT_LOG.md` entry.
2. In a virtual environment outside the repository with Python 3.11 and `pip install bpy==5.0.1`, run `python -I form3d-basemeshes/convert.py --bundle human-base-meshes-bundle-v1_4_1.zip --out <first>`, then `cargo run --manifest-path form3d-basemeshes/bake/Cargo.toml -- <first> <weights>`, then the converter again with `--out <data> --weights <weights>`, and put the SHA-256 it prints into `basemeshes.json` under `data.sha256sums`.
3. Commit, then run `python3 form3d-basemeshes/pack.py --data <data>`. It packs from the committed text and the checked data and writes the record; commit the record last.
4. Open a pull request. The `form3d-basemeshes` workflow runs `pack.py --check --text-only`.
5. After the merge, create a draft release named by the tag with the archive (`gh release create form3d-basemeshes-<version> --draft form3d-basemeshes/dist/form3d-basemeshes-<version>.tar`), then push the tag `form3d-basemeshes-<version>` on the merge commit. The workflow checks the tag against `basemeshes.json`, refuses a release already published, checks the draft's archive against the record with `pack.py --verify`, adds the record, `SHA256SUMS` and the notes, and publishes it.

## Licence

`index.json`, `meshes/`, `export/` and `thumbnails/`: CC0 1.0. The pack's own text and the conversion tools: Apache-2.0, Copyright 2026 NodeAgentc, Inc.
