# formsync

`formsync` lines up separately recorded clips by their sound, for FormCut and FormWav. It finds each clip's place to a fraction of a sample, measures how its clock drifted, and leaves a clip alone when nothing sounds like it. It is a Python package under Apache-2.0 that needs only NumPy, published here like the binaries so both apps run the same code. `formsync/README.md` is the full reference.

## Layout

| Path | What lives there |
| --- | --- |
| `formsync/__init__.py` | The public names and `FORMSYNC_VERSION` |
| `formsync/clips.py` | What goes in and comes out, and the reasons |
| `formsync/engine.py` | The whole job: groups, order, confidence, drift |
| `formsync/features.py`, `coarse.py`, `sweep.py`, `fine.py`, `fit.py` | Listening, the loudness pass, the search for short clips, the waveform pass, the line |
| `formsync/install/formsync.py` | The setup script an app copies |
| `formsync/pack.py` | Packs the archive from a commit, writes the record, `SHA256SUMS` and the release notes; `--check` compares |
| `formsync/records/formsync-<version>.json` | The record of each version |
| `.github/workflows/formsync.yml` | The checks on pull requests; publish on the tag |

## What an app does

1. It carries the record as `backend/formsync.json` and the script as `setup/formsync.py`.
2. The script downloads `https://github.com/nodemode-dev/formai-binaries/releases/download/formsync-<version>/formsync-<version>.tar`, checks the SHA-256 against the record, and unpacks the top folder to `backend/vendor/formsync/`, which git ignores. If the hash differs, nothing is installed. `FORMSYNC_ARCHIVE=/path/to/formsync-<version>.tar` uses a local archive, still checked.
3. It calls `formsync.analyse(clips, reference, decode, options, progress, cancelled)`. The app's own `decode` reads the sound, so the library runs no program and opens no file.
4. It moves each matched clip by `offset` and, when a drift was found, plays it at `speed`. It shows `reason` in its own languages.

## Cutting a version

1. Change the source on a branch; set `FORMSYNC_VERSION`; log the reason in `formsync/HASHOUT_LOG.md` and the change in `formsync/CHANGELOG.md`.
2. Commit, then run `python3 formsync/pack.py` and commit the record last as `chore(release): formsync <version>`.
3. After the pull request merges, push the tag `formsync-<version>`. The workflow refuses if the release exists, checks the record against a fresh pack and publishes.
4. Put the record into each app through a pull request.

## The contract

1. The `formsync-` prefix is the library's.
2. A published tag is never replaced; a change is a new version.
3. The app pins the archive's SHA-256; a different archive is never installed.
4. A clip that is not matched is reported and never moved.

## Related

[[Records-and-Archives]] · [[Using-the-Binaries]] · [[Releasing]]
