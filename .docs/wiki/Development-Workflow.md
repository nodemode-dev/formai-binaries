# Development Workflow

How changes are made and checked here. The branch model is in `.docs/BRANCHING.md`; publishing is on [[Releasing]].

## Conventions

- **Text only in git.** Never commit a binary, an archive or the dist folder (`.gitignore` keeps it out).
- **Records are written by the tools.** Never edit a hash, size or target entry by hand; re-record from the staged files.
- **Reasons in the READMEs.** form3d, formvector, the data packs and the emulation engine each keep a `HASHOUT_LOG.md`. For the rest, the READMEs (`README.md`, `formcad/README.md`, `formmark/README.md`), `formcad/records/SCHEMA.md` and the header comment of each build script carry the reasons. Keep them in step with the scripts in the same pull request.
- **Surgical edits.** Change one region at a time, by hand. No scripted rewrites of existing files.
- **Versions with dots**, in release names and tags (`7.1.5-3`, `1.8.4`).
- **Commits.** Conventional Commits naming the set (`fix(formmark): ...`, `ci(ffmpeg): ...`), by `nodemode-ai <mackin@nodemode.ai>`, no attribution lines.
- **Licences.** A build may not bring in a GPL or non-free part where the set is LGPL or FreeType; the records' `licence_gates` and the tests guard it. Licence texts are copied unedited.
- **Tests.** A test checks a tool from outside, writes only under a temporary folder, builds and downloads nothing, and keeps a real fault visible with a strict `xfail` (`tests/README.md`).

## Pull requests

Branch from main (`feat/<topic>`, `fix/<topic>`, `docs/<topic>`, `chore/<topic>`), open a pull request into main, and merge with a merge commit through the owner's `fpush`. Never squash. Merging a change to `build/android.sh`, `formmark/build/` or the two Android workflows starts a build and publish on main, so those pull requests end with a `chore(release)` commit naming what will be published.

## What CI runs

| Workflow | When | What it does |
| --- | --- | --- |
| `tests.yml` | Every pull request and push to main | `python3 -m pytest` on ubuntu-22.04 |
| `formcad-preflight.yml` | Pull requests and pushes to main that touch `formcad/` | Checks FormCAD's records, and that they equal the copies inside the FormCAD app |
| `build.yml` | By hand | Builds FFmpeg for Linux and Windows and keeps them as artifacts |
| `build-android.yml` | Pushes to main that touch it or `build/android.sh`, or by hand | Builds FFmpeg for Android and publishes the next release |
| `formmark-ttfautohint.yml` | Pushes to main that touch it, `formmark/build/` or `formmark/tools/fmbin.py`, or by hand | Builds ttfautohint for five triples and publishes it |
| `vectorimport.yml` | Pushes to main that touch it, `vectorimport/src/`, `vectorimport/build/`, `vectorimport/CMakeLists.txt` or `vectorimport/tools/vibin.py`, or by hand | Builds vectorimport for four triples, reads real drawings with it and publishes it |
| `android-emulation-engine.yml` | Pull requests that touch `android-emulation-engine/`, or by hand for one app | Runs a Form app's released APK on an emulated Android 14 device and keeps the report. A fault in the app is a warning; the run is red only when the engine could not work |
| `wiki.yml` | Pushes to main that touch `.docs/wiki/`, or by hand | Publishes this wiki |

## Related

[[Getting-Started]] · [[Releasing]] · [[Troubleshooting]]
