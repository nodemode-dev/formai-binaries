# form3d-groom

The hairstyle, brow and lash library of form3d's `frg-groom`: 24 hairstyles across length (very short to long) and texture (straight, wavy, curly, coily, locs), 12 brow styles and 8 lash styles. Every style is a recipe, not a frozen mesh: an app grows it on the user's own head, MHR or MPFB2 at any shape, and every step after that is an editable record. Everything here is NodeAgentc, Inc.'s own work, made with `frg-groom` and checked by growing and rendering the styles (`HASHOUT_LOG.md` says on which heads).

Git holds only text: the styles as JSON, the pack script, the version, the notice. The archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `form3d-groom-<version>`. A published tag is never replaced.

| Tag | Assets |
| --- | --- |
| `form3d-groom-<version>` | `form3d-groom-<version>.tar`, `form3d-groom-<version>.json` (the record), `SHA256SUMS` |

## What is inside

```
form3d-groom-<version>/
  hair/<id>.fgroom      a hairstyle recipe (the procedural cut and its edit records), no solved guides
  brows/<id>.fgroom     a brow style
  lashes/<id>.fgroom    a lash style
  library.json          every style: kind, file, id, name, description, length and texture class
  groom.json            the version, the .fgroom format, the reader
  NOTICE.md, LICENSE, README.md
```

Hairstyles: buzz cut, crew cut, side-part taper, pixie with swept fringe, textured crop, slicked back, undercut, short coils (very short and short); blunt bob with bangs, mid-length curtain bangs (chin); rounded afro, mullet (medium); wavy lob, shoulder-length straight, shoulder locs, two-strand twists (shoulder); long straight, long layers, long waves, long curls, high ponytail, low ponytail, low bun, high bun (long). In dynamics (`frg-hairsim`) hair up to 6 cm long moves with the head and is not simulated; from 6 to 9 cm it comes loose gradually. Known limits of the motion: with the solver's final settings the worst stretch measured is 6.7 % (mullet, MHR); slicked back, undercut, locs and the mullet on MPFB2 were last measured with the settings before those, at 10 to 18 % in their worst motion, and not again. Since 0.2.0 every style sets its strand density per square centimetre at the scalp (160 to 300, the render target; an app's level of detail is the preview factor), its clumps, and for curls and waves where the curl starts and how flat it is; the curls keep their length. Brows: natural, straight, soft arch, high arch, bold, thin, feathered, angular, rounded, tapered, sparse, bushy. Lashes: natural, long, short, curled, dramatic, sparse, wispy, straight.

## Layout

| Path | What it is |
| --- | --- |
| `hair.json`, `brows.json`, `lashes.json` | the styles, each with an id, a name, a description and the fields of `frg_groom::Recipe`, `BrowStyle` or `LashStyle` |
| `groom.json` | the version, the `.fgroom` format, the reader and the minimum counts |
| `pack.py` | checks every style, writes one `.fgroom` per style and `library.json`, packs the archive and writes the record |
| `records/form3d-groom-<version>.json` | the record of each version |
| `NOTICE.md`, `LICENSE` | what travels with the archive |
| `HASHOUT_LOG.md`, `CHANGELOG.md` | why things are the way they are, and what each version changed |

## .fgroom

form3d's own groom file, read and written by `frg_groom::GroomFile`: little-endian, `FGROOM\0\0`, a format number (1), a section table, then 4-byte aligned sections: `META` (JSON `{"format": 1, "file": {...}, "guides": n}` with the name, description, kind, recipe or style, edit records and the groom settings) and, in a saved groom, `GUID` (the solved guides). The library's files carry `META` only. `frg-groom`'s `file.rs` documents every field.

## The record

`records/form3d-groom-<version>.json`, written by `pack.py`:

| Field | What it holds |
| --- | --- |
| `version`, `tag`, `asset`, `url` | the version, the tag, the archive's name and its download address |
| `sha256`, `bytes` | the archive's SHA-256 and size |
| `files` | every file in the archive with its SHA-256 and size |
| `styles` | how many hairstyles, brows and lashes |
| `reader` | the `frg-groom` version and `.fgroom` format it needs |
| `licences`, `source` | the licence, and this repository, the folder and the commit |

## How an app uses it

1. Carry a copy of the record. When the user opens the style library, download `https://github.com/nodemode-dev/formai-binaries/releases/download/form3d-groom-<version>/form3d-groom-<version>.tar`, check its SHA-256 against the record and unpack the top folder into the app's data folder. If the hash differs, nothing is installed. `FORM3D_GROOM_ARCHIVE=/path/to/form3d-groom-<version>.tar` makes the app use a local archive, still checked.
2. List `library.json`. To apply a style, read its file and pass the bytes to `frg_groom::GroomFile::from_bytes`; build the head with `frg_groom::Head::from_body` from the user's `frg-body` body; grow the recipe with `Recipe::grow` (a hairstyle) or the style with `BrowStyle::grow` or `LashStyle::grow`. Make the strands with `frg_groom::fibres_on` (hair; the level of detail is the preview factor of the style's density) and `Brows::fibres` or `Lashes::fibres`, and draw them with form3d-view's `Scene::add_fibres`. Darken the skin the hair grows from with `frg_groom::scalp_shade` (without it the scalp shines between short hairs). Save the user's groom as a `.fgroom` of their own.

## Checks

```
python3 form3d-groom/pack.py --check
```

`--check` packs from the committed text and compares the result with the committed record. The pack is deterministic: the same commit gives the same bytes on every machine.

## Cutting a new version

1. Change the styles or the text on a branch of formai-binaries. Bump `version` in `groom.json` (minor for new styles, patch for fixes); a new `.fgroom` format needs a form3d release whose `frg-groom` reads it. Add the `CHANGELOG.md` section and a `HASHOUT_LOG.md` entry, and grow and render every changed style on both heads.
2. Commit, then run `python3 form3d-groom/pack.py`. It packs from the committed text and writes the record; commit the record last as `chore(release): form3d-groom <version>`.
3. Open a pull request. The `form3d-groom` workflow runs `pack.py --check`.
4. After the merge, push the tag `form3d-groom-<version>` on the merge commit. The workflow checks the tag against `groom.json`, refuses a release that exists, packs again and publishes the archive, the record and `SHA256SUMS`.

## Licence

Apache-2.0 (`LICENSE`), Copyright 2026 NodeAgentc, Inc. Every style, recipe and parameter here is our own; no third-party hair, brow or lash data is used.
