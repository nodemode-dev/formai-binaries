# formai-binaries

formai-binaries holds the programs the Form apps depend on but do not carry in their installers or repositories, published as GitHub release archives that each app downloads and checks against a SHA-256 record it ships. It has three sets today: the LGPL **FFmpeg** builds the media apps use, **FormCAD's workers** (two LGPL programs, two GPL program sets run as separate processes, and EnergyPlus), and **FormMark's ttfautohint**. Git holds only text: build scripts, records, licence texts and the release tools. Every binary lives on the releases page, never in the history. The repository was called formcut-binaries before; the old address keeps working.

**Current releases named in the records on main:** FFmpeg `7.1.5-3` (four desktop targets and Android in `ffmpeg-licence.json`), ttfautohint `1.8.4` (five triples in `formmark/records/`), FormCAD kernel `8.0.1-2`, mesher `6.2.2608`, BIM `0.9.0`, DWG tools `0.14`, EnergyPlus `26.2.0` · **Stack:** Bash build scripts, Python 3 standard-library tools, GitHub Actions · **Platforms built:** macOS (Apple silicon and Intel), Linux x86_64, Windows x86_64, and Android arm64 for FFmpeg and ttfautohint

This is a pipeline repository with no user interface, so it has no user manual.

## Status at a glance

| Area | State |
| --- | --- |
| FFmpeg desktop builds (`ffmpeg-7.1.5-3`) | Stable, published. FormCraft, FormCut, FormDAM, FormEncoder, FormLit, FormPromo, FormTools, FormVFX, FormVis and FormWav pin `7.1.5-3` (FormAvatar too, for Android); FormMorpheus and FormShot pin `7.1.5-2`, whose desktop files are the same |
| FFmpeg Android build | **In testing.** Published as `ffmpeg-7.1.5-3` by the `build-android` workflow; the record in git carries the Android target, with the same hashes the apps pin |
| FormMark ttfautohint (`ttfautohint-1.8.4`) | **In testing.** The workflow builds five triples and publishes the release; the record in `formmark/records/` carries all five, as published |
| FormCAD workers | Built by formcompiler's binaries workflow, released here; the kernel, mesher and BIM records under `formcad/records/` are filled and the DWG record has no targets yet. Desktop only |
| EnergyPlus `26.2.0` | Record filled; unmodified official archives |
| Android builds of FormCAD's workers | **Not built**, on purpose ([[FormCAD-Workers]]) |
| Tests | The `tests` workflow runs the release tools' suite on every pull request and on main |

## Where to go

| Page | What it covers |
| --- | --- |
| [[Getting-Started]] | Running the tools and the tests, and building a target locally |
| [[Architecture]] | The sets, the folders, and the path from pinned source to an app's install |
| [[FFmpeg-Builds]] | The FFmpeg targets, build scripts and configure choices |
| [[FormCAD-Workers]] | FormCAD's worker programs and EnergyPlus |
| [[FormMark-ttfautohint]] | FormMark's ttfautohint |
| [[FormVector]] | formvector, the vector library FormPath and FormMorpheus share |
| [[FormSync]] | formsync, which lines recordings up by their sound for FormCut and FormWav |
| [[FormTranslate]] | formtranslate, translation on the person's own computer, for FormPDF and form.md |
| [[CTranslate2-Wheels]] | The engine FormLingo, FormPDF and FormAT translate and recognise speech with, without Intel's libraries |
| [[FormLink]] | formlink, how the Form apps on one computer hand work to each other |
| [[Records-and-Archives]] | The record format (schema 2), archive layout, tags and names |
| [[Using-the-Binaries]] | How the apps find, download, check and install a release, on the desktop and in an APK |
| [[Releasing]] | Publishing a release, the workflows, and getting the record into the apps |
| [[Development-Workflow]] | Conventions, the CI workflows, pull requests |
| [[Troubleshooting]] | Known failure modes and their fixes |

## Editing this wiki

The source of truth is `.docs/wiki/` in this repository. Edit pages there on a `docs/*` branch and merge them through a pull request. The `wiki` workflow (`.github/workflows/wiki.yml`) publishes the folder to the GitHub wiki on every push to main that touches `.docs/wiki/`, and can be run by hand. Direct edits in the GitHub wiki UI are overwritten at the next publish. The GitHub wiki must have one page created by hand once before the first publish; until then the workflow stops and says so.

Formatting rules for every page: no emoji anywhere, no em dash (use the interpunct `·`, a comma, a colon or parentheses), versions written with dots, times in US Eastern.
