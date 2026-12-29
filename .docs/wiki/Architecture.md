# Architecture

formai-binaries is a pipeline from pinned upstream sources to release archives that the Form apps download and verify. No program here is linked into an app: each runs as a separate process, which is what lets Apache-2.0 apps use LGPL and GPL programs. The shared libraries (formvector, formsync, formtranslate, formlink, form3d) and ctranslate2's wheels are under licences that let an app carry them.

## Top-level folders

| Path | What lives there |
| --- | --- |
| `build/` | The FFmpeg build scripts: `build/linux.sh`, `build/windows-cross.sh`, `build/android.sh` |
| `update_record.py`, `pack_release.py` | The FFmpeg release tools: record a staged build, pack and check the archives |
| `ffmpeg-licence.json` | The FFmpeg record (schema 2): the release name, the pinned sources and, per target, every file's SHA-256 |
| `LGPL-2.1.txt`, `THIRD-PARTY-NOTICES.txt`, `LICENSE` | FFmpeg's licence, the notices for libopus and libvpx, and this repository's Apache-2.0 licence |
| `formcad/` | FormCAD's sets: `formcad/records/`, `formcad/tools/`, `formcad/templates/`, `formcad/licences/`, `formcad/energyplus/` ([[FormCAD-Workers]]) |
| `formmark/` | FormMark's ttfautohint: `formmark/build/ttfautohint.sh`, `formmark/tools/fmbin.py`, `formmark/records/` ([[FormMark-ttfautohint]]) |
| `vectorimport/` | The `.cdr` and `.cmx` reader of the drawing apps: `vectorimport/src/`, `vectorimport/build/vectorimport.sh`, `vectorimport/tools/vibin.py`, `vectorimport/client/`, `vectorimport/records/`; `vectorimport/README.md` is the full reference |
| `ctranslate2-wheels/` | CTranslate2 as Python wheels without Intel's libraries: `ctranslate2-wheels/build/wheel.sh`, `ctranslate2-wheels/pack.py`, `ctranslate2-wheels/records/` ([[CTranslate2-Wheels]]) |
| `tests/` | The pytest suite for the tools, the build scripts and the records |
| `.github/workflows/` | `build.yml`, `build-android.yml`, `formmark-ttfautohint.yml`, `formcad-preflight.yml`, `tests.yml`, `wiki.yml` |

## The pipeline

1. **Pinned sources.** Each record names every upstream source archive with its SHA-256. A build script downloads each one into the dist folder and refuses an archive that does not match.
2. **Build.** A script or workflow builds one target (a platform triple) and stages it: the programs, their libraries, and the licence documents.
3. **Record.** A record tool reads the staged files themselves and writes the target's entry: each file's path, size and SHA-256, what links them, the system libraries they need, the toolchain and what was run to check them. Nothing is typed by hand.
4. **Pack.** A pack tool checks every staged file against the record and writes one reproducible `.tar.gz` per target, the source asset, `SHA256SUMS` and the release notes. If one file differs, nothing is packed.
5. **Publish.** A GitHub release under a tag of the set's prefix (`ffmpeg-`, `ttfautohint-`, `occt-`, `mesher-`, `bim-`, `dwg-`, `energyplus-`). A published tag is never replaced; a rebuild gets a new number.
6. **Into the apps.** The filled record comes back into this repository and into each app through pull requests. The app ships the record and checks every downloaded file against it ([[Using-the-Binaries]]).

## Who builds what

| Set | Built by |
| --- | --- |
| FFmpeg, Linux and Windows | The `build` workflow (`build/linux.sh`, `build/windows-cross.sh`), started by hand |
| FFmpeg, macOS | The build Mac |
| FFmpeg, Android | The `build-android` workflow (`build/android.sh`), which also repacks the desktop builds of the recorded release into the new one |
| ttfautohint, five triples | The `formmark-ttfautohint` workflow (`formmark/build/ttfautohint.sh`) |
| FormCAD's workers | formcompiler's binaries workflow (binaries.yml in that repository), from FormCAD's own source, which drafts the release here |
| EnergyPlus | Unmodified official archives, recorded here |
| ctranslate2's wheels, three triples | The `ctranslate2-wheels` workflow (`ctranslate2-wheels/build/wheel.sh`), which publishes on the tag |

## The contract

1. Git holds text only. Binaries go to releases, never into the history; the dist folder is in `.gitignore`.
2. A published tag and its assets are never replaced. A changed build is a new release name and a new record in the apps.
3. Every file an app installs is pinned by SHA-256 in a record the app ships.
4. Each set keeps its own tag prefix, so a release of one set never touches another.
5. An app runs these programs as separate processes and never links them.

## Related

[[Records-and-Archives]] · [[Releasing]] · [[Using-the-Binaries]]
