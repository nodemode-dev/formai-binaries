# FormMark ttfautohint

ttfautohint, the program that adds TrueType hinting to the fonts FormMark builds. FormMark downloads the archive for its computer the first time a person builds a TrueType font with automatic hinting, checks every file against the record it ships, and runs the program as a separate process; if one file differs, nothing is installed and the font is built unhinted, with a message that says so. ttfautohint 1.8.4 is built with FreeType 2.14.3 and HarfBuzz 15.2.0 inside, distributed under the FreeType License, with LGPL-2.1 gnulib code. `formmark/README.md` is the full reference.

## Layout

| Path | What lives there |
| --- | --- |
| `formmark/build/ttfautohint.sh` | Builds one triple from the pinned sources: static FreeType, static HarfBuzz, then ttfautohint without Qt. It refuses an unpinned or changed source, and any build that needs a shared library the system does not have |
| `formmark/tools/fmbin.py` | `stage`, `record`, `pack`, `app-record` and `check` |
| `formmark/records/ttfautohint-licence.json` | The schema 2 record: the source pins, and one `targets` entry per triple once built |
| `formmark/licences/` | `FTL.TXT` and `HARFBUZZ-COPYING.txt`, unedited; the LGPL text is the repository's `LGPL-2.1.txt` |
| `formmark/templates/` | The archive's README, notices and release notes |
| `formmark/LGPL-OFFER.txt`, `formmark/SOURCES.md` | The written offer of source, and where each source lives |
| `.github/workflows/formmark-ttfautohint.yml` | Builds all five triples, stages, records, packs and publishes |

Triples: `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc` (cross-compiled with mingw-w64), `aarch64-linux-android` (NDK 28.2.13676358, API level 34, libc++ linked in).

## How it works

The `formmark-ttfautohint` workflow runs by itself when it, `formmark/build/` or `formmark/tools/fmbin.py` changes on main, or by hand. It builds on native runners, records, packs and publishes `ttfautohint-<release>` (the release the record names) as a release rather than a draft, since FormMark downloads anonymously. When the tag is already published it publishes nothing and says so. The record is published beside the archives, never inside them, because a file cannot hold its own hash. FormMark ships the flat record that `fmbin.py app-record` writes.

## State

The record in git names release `1.8.4` and has no targets yet. The last two release commits on main re-ran the workflow after fixes for macOS's bash 3.2 and a fully static Windows build. Whether `ttfautohint-1.8.4` is published could not be checked from here; once it is, its filled record comes back through a pull request.

## The contract

1. The `ttfautohint-` prefix is FormMark's.
2. A published tag is never replaced; a rebuild is `1.8.4-2`.
3. FormMark ships the flat record as backend/app/data/ttfautohint-licence.json in its own repository, copied from `fmbin.py app-record`.

## Related

[[Records-and-Archives]] · [[Using-the-Binaries]] · [[Releasing]]
