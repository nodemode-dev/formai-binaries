# formlink

How the Form apps on one computer see each other and hand work over: "Send to", and "Send back" into the place the work came from. It is source under Apache-2.0 with no third-party code, published here so every app reads and writes the same folders. `formlink/SPEC.md` is the contract and `formlink/README.md` the guide for an app.

## Layout

| Path | What lives there |
| --- | --- |
| `formlink/SPEC.md`, `formlink/schema.json` | The folder, the records, the parcels, the routes and the error codes |
| `formlink/python/formlink/` | The Python package an app's engine uses, standard library only; `fastapi_routes.py` has the routes of the app's own window |
| `formlink/ts/` | `@formai/link`: types and `LinkClient`, which talks to the app's own engine |
| `formlink/go/` | The same calls in Go, standard library only |
| `formlink/install/formlink.py` | The setup script an app copies |
| `formlink/pack.py` | Packs the archive from a commit, writes the record, `SHA256SUMS` and the release notes; `--check` compares |
| `formlink/records/formlink-<version>.json` | The record of each version |
| `.github/workflows/formlink.yml` | Typecheck, `go vet` and record check on pull requests; publish on the tag |

## How it works

1. A running engine writes `link/apps/<app>.json` in the family folder: its address on this computer, its process number and what it takes. It leaves the same record without address and number in `link/known/`, so an installed app that is closed can still be offered.
2. A sender writes a parcel, a folder with `parcel.json` and its files, into `link/inbox/<app>/` under a `.part` name and renames it when it is whole.
3. The receiver lists its inbox, asks the person, and takes the parcel with one rename. Of two processes one gets it. It checks every SHA-256 before anything is opened, and removes the parcel after.
4. `back` names the sender's document and object. An answer carries it, and the sender replaces that object in one undo step.

The family folder is `~/Library/Application Support/formai`, `%LOCALAPPDATA%\formai` or `${XDG_DATA_HOME:-~/.local/share}/formai`; `FORMAI_LINK_DIR` overrides it. Installed apps are found in FormPortal's own records.

## What it refuses

An address that is not on this computer, a file name with a separator or `..`, a symbolic link or junction anywhere below `link`, another user's file, a file whose hash differs, more than 2 GiB or 256 files in a parcel, and more than 200 parcels waiting for one app. What a dead process left half written or half opened is removed or put back.

## Problems

| What you see | Why |
| --- | --- |
| An installed app is not in the list | It has not run with a version that has formlink. Open it once |
| A parcel does not show at once | The receiver looks every few seconds, and at its start when it was closed |
| "the parcel was damaged and has been removed" | A file changed after it was sent. Send it again |
| A parcel is back after a crash | The app that had taken it died before it was done with it |
| No app is ever listed on a phone or tablet | Android keeps each app's files apart |

## Cutting a version

1. Change the source on a branch, `SPEC.md` first when a record or the folder changes. Set the version in `python/formlink/__init__.py`, `ts/index.ts`, `ts/package.json` and `go/rules.go`.
2. Commit, run `python3 formlink/pack.py`, and commit the record last as `chore(release): formlink <version>`.
3. After the merge, push the tag `formlink-<version>`. The workflow checks the record against a fresh pack, refuses a release that exists, and publishes.
4. Put the record into each app through a pull request.

## Related

[[FormVector]] · [[Records-and-Archives]] · [[Using-the-Binaries]] · [[Releasing]]
