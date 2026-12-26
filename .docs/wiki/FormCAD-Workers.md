# FormCAD Workers

The worker programs FormCAD downloads on first use: two LGPL workers (the geometry kernel and the mesher), the BIM worker (GPL), and EnergyPlus, unmodified files of its official release archives that FormCAD installs on request for its energy study. Each runs as a separate process. The DWG tools (GPL) are prepared and have never been released; FormCAD reads and writes DWG itself. Everything for them lives under `formcad/`; nothing else in this repository depends on that folder. `formcad/README.md` is the full reference, and the release/formCAD-binaries folder in the FormCAD repository mirrors this folder.

## The programs

| Program | Contains | Tag | Asset per platform |
| --- | --- | --- | --- |
| `formcad-kernel` | OpenCascade Technology 8.0.1 (LGPL-2.1 with the Open CASCADE exception), build123d, rhino3dm | `occt-<release>` | `occt-lgpl-<release>-<triple>.tar.gz` |
| `formcad-mesher` | Netgen 6.2.2608 and OpenCascade (LGPL-2.1) | `mesher-<release>` | `mesher-lgpl-<release>-<triple>.tar.gz` |
| `formcad-bim` | IfcOpenShell 0.9.0 and its tools (GPL-3.0-or-later as a whole) | `bim-<release>` | `bim-gpl-<release>-<triple>.tar.gz` |
| `formcad-dwg-tools` | GNU LibreDWG 0.14, `dwg2dxf` and `dxf2dwg` (GPL-3.0-or-later) | `dwg-<release>` | `dwg-gpl-<release>-<triple>.tar.gz` |
| `energyplus` | EnergyPlus 26.2.0, unmodified official archives | `energyplus-<release>` | `energyplus-<release>-<triple>.tar.gz` |

Triples: `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`.

## Layout

| Path | What lives there |
| --- | --- |
| `formcad/records/` | `occt-licence.json`, `mesher-licence.json`, `bim-licence.json`, `dwg-licence.json` (schema 2, each the newest published release; the DWG one names no files) and `formcad/records/SCHEMA.md` |
| `formcad/energyplus/` | `energyplus-licence.json` (filled in) and its notices and README templates |
| `formcad/tools/` | `fcbin.py` (shared code), `stage_notices.py`, `update_record.py`, `pack_release.py` (`pack`, `finalize`, `app-record`, `check`), `merge_records.py`, `component_list.py` (parts lists), `preflight.py` |
| `formcad/notes/` | What changed in a release, printed at the top of its release text |
| `formcad/templates/` | Per-archive README and THIRD-PARTY-NOTICES texts |
| `formcad/licences/` | The licence texts, copied unedited from upstream |
| `formcad/LGPL-OFFER.txt`, `formcad/GPL-OFFER.txt`, `formcad/SOURCES.md` | The written offers of source, and where each source lives |
| `.github/workflows/formcad-preflight.yml` | Record checks, including equality with the copies inside the FormCAD app and of this folder with its copy there |
| `.github/workflows/formcad-sign.yml` | By hand, for a published tag: checks every file against `SHA256SUMS` and the record, then signs the list with a GitHub attestation |

## How it works

The build workflow lives in formcompiler (binaries.yml there), where the family's signing values are. It checks out FormCAD, freezes the programs from FormCAD's own source with FormCAD's own scripts, builds one archive per triple on native runners (ubuntu-22.04 for a glibc 2.35 floor), signs, records, merges the records, writes `SHA256SUMS`, the source asset and the release notes, and creates a **draft** release here. The owner publishes it. `preflight.py` checks the records from the repository root:

```sh
python3 formcad/tools/preflight.py --records formcad/records
python3 formcad/tools/preflight.py --records formcad/records --app-data path/to/formCAD/backend/app/data
```

The GPL programs are never linked by FormCAD; it talks to them over standard input and output, and their archives carry `GPL-OFFER.txt` in place of `LGPL-OFFER.txt`.

## Android

None of these sets is built for Android, on purpose: the kernel, mesher and BIM workers are frozen Python programs over bindings with no Android build (PyInstaller has no Android target), LibreDWG is GPL and no Form APK bundles a GPL program, and EnergyPlus publishes no Android archive. FormCAD treats these features as desktop only on Android.

## The contract

1. The tags here are FormCAD's and never collide with `ffmpeg-` or `ttfautohint-`.
2. A published tag is never replaced; a rebuild gets a new number such as `8.0.1-2`.
3. A record change here is matched by the copy inside FormCAD; `formcad-preflight` fails otherwise (it needs read access to the FormCAD repository).

## Related

[[Records-and-Archives]] · [[Releasing]] · [[Architecture]]
