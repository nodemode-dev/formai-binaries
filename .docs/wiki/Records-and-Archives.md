# Records and Archives

The data formats every set shares: the record (schema 2), the archive layout, and the tag and file names the apps depend on.

## The record

Each set has one JSON record. The app ships a copy and checks every downloaded file against it; the release carries the same record as an asset.

| Record | Set |
| --- | --- |
| `ffmpeg-licence.json` | FFmpeg |
| `formcad/records/occt-licence.json`, `mesher-licence.json`, `bim-licence.json`, `dwg-licence.json` | FormCAD's workers |
| `formcad/energyplus/energyplus-licence.json` | EnergyPlus |
| `formmark/records/ttfautohint-licence.json` | ttfautohint |
| `vectorimport/records/vectorimport-licence.json` | vectorimport |

Common keys (schema 2; `formcad/records/SCHEMA.md` has the full table):

| Key | Meaning |
| --- | --- |
| `schema` | `2` |
| `program` | The program set (the FormCAD and FormMark records) |
| `release` | The release name, which is also the tag suffix: `7.1.5-2` tags `ffmpeg-7.1.5-2` |
| `licence` | The SPDX expression (FFmpeg's record holds an object naming the licence text and third-party notices) |
| `documents` | Each notice file shipped beside the programs, with its SHA-256 |
| `source` | Every upstream source with its version, licence, address and SHA-256, and the source asset on the release page |
| `targets[triple]` | One entry per platform: the programs (the executable first), where the libraries are and how they are found, the minimum OS, the toolchain, the configure line (FFmpeg), what was run to verify the build, the system libraries needed, and `files`, a list of path, SHA-256 and size |
| `licence_gates` | Name patterns that must not appear, and patterns that need a person's review |

The records are written by the tools from the staged files, never by hand: `update_record.py` (FFmpeg), `formcad/tools/update_record.py` and `formcad/tools/merge_records.py` (FormCAD), `fmbin.py record` (FormMark).

## The archive

Every archive is a reproducible `.tar.gz` holding one folder named like the archive. For FFmpeg:

```
ffmpeg-lgpl-<release>-<triple>/
  ffmpeg-<triple>          (ffmpeg-<triple>.exe on Windows)
  ffprobe-<triple>
  lib-<triple>/            the seven FFmpeg libraries, found through a relative path
  LGPL-2.1.txt
  THIRD-PARTY-NOTICES.txt
  ffmpeg-licence.json
```

FormCAD's and FormMark's archives hold the program first, then their notices, offers and README. A release also carries the source asset, `SHA256SUMS`, and the release notes.

## Tags and names

| Set | Tag | Archive |
| --- | --- | --- |
| FFmpeg | `ffmpeg-<release>` | `ffmpeg-lgpl-<release>-<triple>.tar.gz` |
| ttfautohint | `ttfautohint-<release>` | `ttfautohint-<release>-<triple>.tar.gz` |
| FormCAD kernel, mesher | `occt-<release>`, `mesher-<release>` | `occt-lgpl-...`, `mesher-lgpl-...` |
| FormCAD BIM, DWG tools | `bim-<release>`, `dwg-<release>` | `bim-gpl-...`, `dwg-gpl-...` |
| EnergyPlus | `energyplus-<release>` | `energyplus-<release>-<triple>.tar.gz` |

A rebuild of the same upstream version adds a number: `ffmpeg-7.1.5-2`, `8.0.1-2`, `1.8.4-2`.

## The contract

1. Names, tags and layout of a published release never change: the apps build download addresses from them.
2. A record is the only source of truth for hashes; tests recompute hashes and never copy them from a tool.
3. The record in git must be the one the published release carries; after a release, the filled record comes back through a pull request.

## Related

[[Architecture]] · [[Using-the-Binaries]] · [[Releasing]]
