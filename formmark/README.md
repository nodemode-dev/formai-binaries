# FormMark binaries

ttfautohint, the program that adds TrueType hinting to fonts, built for FormMark. FormMark does not carry it in its installer or its repository: the first time a person builds a TrueType font with automatic hinting, FormMark downloads the archive for its computer from a release here, checks every file against the SHA-256 in the record it ships, and runs the program as a separate process. If one file differs, nothing is installed and the font is built unhinted, with a message that says so.

ttfautohint is offered under the FreeType License or the GNU GPL version 2, and these builds are distributed under the FreeType License. It also links gnulib code under the GNU LGPL 2.1 or later. Keeping it here, outside FormMark, keeps FormMark's repository and build free of both, as the Form family's licence law asks. FormMark's own PostScript (CFF) hinting uses otfautohint from AFDKO, which is Apache-2.0 and ships inside FormMark.

Git holds text only. Every binary lives on a release of this repository, never in the git history.

| Program | Contains | Tag | Asset per platform |
| --- | --- | --- | --- |
| `ttfautohint` | ttfautohint 1.8.4, with FreeType 2.14.3 and HarfBuzz 15.2.0 built in | `ttfautohint-<release>` | `ttfautohint-<release>-<triple>.tar.gz` |

Triples: `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `aarch64-linux-android`. A published tag is never replaced; a rebuild gets a new number such as `1.8.4-2`. The `ttfautohint-` prefix is FormMark's and never collides with `ffmpeg-`, `occt-`, `mesher-`, `bim-` or `dwg-`.

## Layout

The paths below are relative to `formmark/`.

| Path | What it is |
| --- | --- |
| `records/ttfautohint-licence.json` | the schema 2 record: the pins of every source, and one `targets` entry per triple once built |
| `build/ttfautohint.sh` | builds the program for one triple from the pinned sources: static FreeType, static HarfBuzz, then ttfautohint without Qt. It refuses an unpinned or changed source and any build that needs a shared library the system does not have |
| `tools/fmbin.py` | `stage`, `record`, `pack`, `app-record` and `check`, standard library only, Python 3.12 |
| `licences/` | `FTL.TXT` (from FreeType 2.14.3) and `HARFBUZZ-COPYING.txt` (from HarfBuzz 15.2.0), unedited; the LGPL 2.1 text is the repository's `LGPL-2.1.txt` |
| `templates/` | the archive's `README.md`, `THIRD-PARTY-NOTICES.txt` and the release notes |
| `LGPL-OFFER.txt`, `SOURCES.md` | the written offer of source, and where each source lives |
| `../.github/workflows/formmark-ttfautohint.yml` | builds all five triples on native runners (Windows cross-compiled with mingw-w64, Android with NDK 28.2.13676358), stages, records, packs, publishes `ttfautohint-<release>` unless it is already published, and keeps the release folder as an artifact |

## An archive

```
ttfautohint-<release>-<triple>/
  ttfautohint[.exe]        the program, first in the record
  FTL.TXT  HARFBUZZ-COPYING.txt  LGPL-2.1.txt  LGPL-OFFER.txt  THIRD-PARTY-NOTICES.txt  README.md
```

The record is published as a release asset beside the archives, never inside them, because a file cannot hold its own hash. FormMark ships the flat record that `tools/fmbin.py app-record` writes from it.

## Publishing a release

1. The `formmark-ttfautohint` workflow runs by itself when it, `formmark/build/` or `tools/fmbin.py` changes on `main`, or from Actions (Run workflow). It builds, records and packs all five triples and publishes `ttfautohint-<release>`, the release the record names, as a release rather than a draft, since FormMark downloads anonymously: the archives, the source asset, the record and `SHA256SUMS`, with `RELEASE_NOTES.md` as its text. When that tag is already published it publishes nothing and says so. The same files stay as the run's artifacts, `formmark-ttfautohint-release` and `formmark-ttfautohint-record`.
2. Put the filled record into `formmark/records/` through a pull request, so the record in git is the one the release carries.
3. Copy the flat record (`python3 formmark/tools/fmbin.py app-record --out ttfautohint-licence.json`) into FormMark at `backend/app/data/ttfautohint-licence.json`.

Never replace an asset under a published tag.

## Local check

```
python3 formmark/tools/fmbin.py check
formmark/build/ttfautohint.sh x86_64-unknown-linux-gnu
```

The build needs a C and C++ compiler, make, pkg-config, git, curl, Python 3 with meson and ninja, for Windows the mingw-w64 cross compiler, and for Android NDK 28.2.13676358 named by `ANDROID_NDK_HOME`.

## Android

`formmark/build/ttfautohint.sh aarch64-linux-android` cross-compiles the same pinned sources with the NDK's clang for API level 34, with LLVM's libc++ linked in, so the program needs only Android's C library; the script refuses a build that needs anything else or is not a position-independent executable. Android does not let an app run a program from its writable storage, so FormMark's `setup/build_android` takes the archive when the APK is built, checks it against the record, and ships `ttfautohint` as `jniLibs/arm64-v8a/libttfautohint.so`, started from the app's `nativeLibraryDir` as a separate process. The archive, its notices and its written offer are those of the other triples; `THIRD-PARTY-NOTICES.txt` names libc++ for the Android build.

## Licence

The files of this folder are Apache-2.0 (`LICENSE` in this folder). The program in the releases carries its own licences, listed in `THIRD-PARTY-NOTICES.txt` inside each archive.
