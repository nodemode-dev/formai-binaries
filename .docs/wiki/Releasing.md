# Releasing

How each set's releases are published, and how the record gets back into this repository and the apps. A published tag is never replaced: the apps pin every file by hash, so a changed build is a new release name.

## FFmpeg, desktop (by hand)

1. Run the `build` workflow (Actions, by hand) for Linux and Windows; build the macOS targets on the build Mac.
2. Put the builds in one folder the way FormCut's src-tauri/binaries folder holds them: `ffmpeg-<triple>`, `ffprobe-<triple>` and `lib-<triple>/` per target, and record each with `update_record.py`.
3. Pack and check: `python pack_release.py --binaries path/to/binaries --sources`. Every recorded file must match or nothing is packed; results go to the dist folder.
4. Publish as a release rather than a draft (the apps download anonymously): `gh release create ffmpeg-<release> dist/* --title "..." --notes-file dist/RELEASE_NOTES.md`, or the same on github.com.

## FFmpeg, Android (workflow)

The `build-android` workflow runs by itself when it or `build/android.sh` changes on main, or by hand with nothing to type (an optional release name). It takes the next free name after the release the record names (`7.1.5-2` makes `7.1.5-3`), builds Android, takes the four desktop archives of the recorded release (checked against its `SHA256SUMS` and the record) unchanged, records Android with `update_record.py`, packs everything with `pack_release.py`, and publishes `ffmpeg-<release>` with the five archives, the source, `SHA256SUMS` and the filled record. It never replaces a published tag, and keeps the files as the run's artifacts.

## ttfautohint (workflow)

The `formmark-ttfautohint` workflow runs by itself when it, `formmark/build/` or `formmark/tools/fmbin.py` changes on main, or by hand. It publishes `ttfautohint-<release>` unless that tag is already published.

## FormCAD's workers (formcompiler)

formcompiler's binaries workflow (binaries.yml in that repository) builds, signs and records the workers from FormCAD's source and creates a draft release here; the owner reviews and publishes it.

## ctranslate2's wheels (workflow)

A pull request that touches `ctranslate2-wheels/` or `formtranslate/build/engine.sh` builds and tries all three wheels. After it merges, push the tag `ctranslate2-<release>` the record names (`git tag -m "ctranslate2 4.9.2-1" ctranslate2-4.9.2-1`, then `git push origin ctranslate2-4.9.2-1`). The workflow builds again and publishes.

## After every release

1. Put the filled record into this repository through a pull request, so the record in git is the one the release carries.
2. Put it into each app that uses the set, through a pull request there (FormMark takes the flat record from `fmbin.py app-record`).

## Release commits

A release series ends with a `chore(release): <name>` commit; here it names the release the workflow will publish when the pull request merges (for example `chore(release): self-publishing, the two Android workflows publish ffmpeg-7.1.5-3 and ttfautohint-1.8.4 themselves when this merges`). There is no version file to bump: the release names live in the records, and a release commit may change only the README or nothing at all (an empty commit that re-runs a workflow). Pull requests merge with a merge commit through the owner's `fpush`. This repository is not built by formcompiler's app pipeline. form3d, formvector, the data packs and the emulation engine each keep a `CHANGELOG.md`; for the programs, the release notes go with each release.

## Related

[[Records-and-Archives]] · [[Development-Workflow]] · [[Troubleshooting]]
