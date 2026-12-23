# form3d-gnm

Google's GNM Head v4.0 for the Form apps: a high-fidelity statistical 3D model of the human head (skin, eyeballs, teeth, gums and tongue) with identity and expression bases, four joints, texture coordinates, mesh components, vertex groups, landmarks and the semantic samplers, converted into F3GNM files for form3d's `frg-gnm` (form3d 0.17.0 or later). The weights and the code they come with are Apache-2.0 (Google LLC); the tongue was adapted by Google from Salvador Medina's MIT-licensed tongue meshes. It is data, not code, and it does not go inside the form3d source archive or inside any app's installer: an app downloads it when the user wants a GNM head, checks it against the SHA-256 record it carries, and by installing it the user receives the files under their licences (`NOTICE.md`).

Git holds only text: the converter, the pack script, the list of upstream files with their SHA-256 (`gnm.json`), the licence and the notice. The archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `form3d-gnm-<version>`. A published tag is never replaced.

| Tag | Assets |
| --- | --- |
| `form3d-gnm-<version>` | `form3d-gnm-<version>.tar`, `form3d-gnm-<version>.json` (the record), `SHA256SUMS` |

## What is inside

```
form3d-gnm-<version>/
  gnm/gnm-head.f3gnm          the full head: 17,821 vertices, 17,662 quads, 4 joints, 253 identity components
                              (170 head, 3 eyeball, 80 teeth), 383 expression components (100 per eye region,
                              150 lower face, 32 tongue, 1 pupil), 46 vertex groups, 6 mesh components, the
                              head_sparse_68 landmarks, the identity and expression sampler decoders
  gnm/gnm-openxr-head.f3gnm   the OpenXR head: the same mesh and joints, 126 identity components and the 68
                              expressions named as XR_ANDROID_face_tracking names them (jaw_drop, lip_corner_puller_l,
                              tongue_out and the rest), the landmarks
  NOTICE.md                   the licence, the attribution and every change made to the upstream data
  LICENSE                     Apache-2.0, for the pack's own text
  licences/GNM-LICENSE.txt    the GNM repository's licence file, byte for byte
  licences/Medina-tongue-MIT.txt   the MIT licence of the tongue meshes Google adapted (Salvador Medina)
  gnm.json                    the upstream files the data came from, with their SHA-256
  README.md
```

An app passes the bytes of a `.f3gnm` file to `frg_gnm::GnmModel::from_bytes`.

## Layout

| Path | What it is |
| --- | --- |
| `convert.py` | standard-library Python: reads the upstream NumPy archives with its own `.npy` reader (refuses object arrays, so nothing is unpickled) and writes F3GNM; its docstring is the format |
| `pack.py` | fetches and checks the upstream files, runs the converter, packs the archive and writes the record; `--check` compares a fresh pack with the committed record |
| `gnm.json` | the version, the two models, and every upstream file with its address and SHA-256: the weights at a pinned Hugging Face revision of `google/gnm-v4`, the landmarks, the sampler decoders and the licence at a pinned commit of `google/GNM` |
| `records/form3d-gnm-<version>.json` | the record of each version |
| `NOTICE.md`, `LICENSE`, `licences/` | what travels with the archive |
| `HASHOUT_LOG.md`, `CHANGELOG.md` | why things are the way they are, and what each version changed |

Pack locally from copies already on disk (each is still checked against `gnm.json`):

```
python3 form3d-gnm/pack.py --local-weights <folder holding v4_0/gnm_head.npz> --local-code <a GNM checkout>
python3 form3d-gnm/pack.py --check
```

## F3GNM

Little-endian: `F3GNM\0`, a format number (1), a section table, then 4-byte aligned sections: `META` (JSON: name, variant, GNM version, units, counts, joints and parents, identity, expression, component and group names, the rotation frame, the landmark sets, the samplers, the source, what was left out), `TMPL`, `JTMP`, `JPAR`, `BONE` (template, joints, parents, bone orientations), `IDVB`, `IDJB`, `EXPB` (the identity and expression bases, sparse by vertex runs, every float the published float32), `SKIN`, `JREG`, `QUAD`, `QUVS`, `GRPS`, `MIRR`, `LM68`, and on the full head `DECI` and `DECE` (the sampler decoders). `convert.py`'s docstring has every field. A change to the layout raises the format number; `frg-gnm` refuses a format it does not know.

## Not carried

GNM's pose corrective regressor (zero in v4.0, and its method is claimed by live patents; frg-gnm's HASHOUT log; the converter stops if a later release has a value that is not zero), the triangle arrays (derived from the quads by GNM's split, checked equal), GNM's prediction models and the LiteRT expression mapper. GNM's model card notes that its data uses binary gender labels and four broad demographic groups, which do not represent every identity or population; the identity sampler's classes are those labels.

## Adults only

GNM states no youngest age for the people it learned from, and its predictors' evaluation cards group subjects from 13 years up. form3d makes no person under 18, so `frg-gnm` evaluates only identities with adult facial proportions and has no age control; its README gives the range. The data here is the whole published basis; a program that reads it without `frg-gnm` must hold its own limit.

## The record

`records/form3d-gnm-<version>.json`, written by `pack.py`: the version, tag, asset name and address; the archive's SHA-256 and size; every file with its SHA-256 and size; each model's variant, counts, components, landmarks and samplers; the reader (`frg-gnm`, F3GNM format 1); the upstream sources with their revision, commit and file hashes; the licences; and the source commit.
