# HASHOUT_LOG · formlink

Living context log for `formlink/`. In-code comments stay near zero; the reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Read this before editing. Newest entry first within each file.

## Org-navi-map

```text
formlink/
├── SPEC.md               the contract: folder, records, parcels, routes, error codes
├── schema.json           the three records as a JSON schema
├── python/formlink/
│   ├── rules.py          names, limits, records as data, the errors; no disk
│   ├── disk.py           private folders and files, renames, which process is alive
│   ├── portal.py         FormPortal's installed.json and preferences.json, read only
│   ├── core.py           announce, apps, send, inbox, take, release, drop
│   └── fastapi_routes.py the routes of an app's own window
├── ts/                   @formai/link, types and LinkClient
├── go/                   the same calls in Go; sys_unix.go and sys_windows.go hold what differs
├── install/formlink.py   the setup script an app copies
├── pack.py               the archive, the record, SHA256SUMS, release notes
├── records/              formlink-<version>.json
├── LICENSE, README.md, HASHOUT_LOG.md
```

## formlink as a whole

### formlink · folders, not a socket
- refers-to: SPEC.md
- kind: rationale
- logged: v0.1.0 · 2026-12-25

A parcel is a folder because the receiving app may be closed, and because the engines answer only their own window: opening a route in every engine for other apps would have needed a second key in each. The url in a presence record is used for one thing, to see whether something accepts a connection there. Programs of one user can always read each other's files on a desktop, so the hashes and modes catch damage and other users, not another program of the same person. The answer to that one is the question the receiver asks before it opens a parcel.

## python/formlink/core.py

### core.py · known/<app>.json
- refers-to: core.py :: announce, _profile, apps
- kind: departure from the plan's C6, which names apps/ and inbox/ only
- logged: v0.1.0 · 2026-12-25

The presence record goes when an app ends, so nothing would say what a closed app takes, and "installed" could not be filtered by kind. The app leaves the same record without address and process number in `known/`. An installed app without one is an older version or was never opened: it is listed as not ready, because a parcel for it might wait for ever.

### core.py · which process decides
- refers-to: core.py :: take, _tidy, release, _TAKEN
- kind: rationale
- logged: v0.1.0 · 2026-12-25

Taking is one rename to a name that holds the process number and the time, so the claim and its owner are written in one step and a crash between the two cannot happen. A claim whose process is gone goes back to the inbox at the next look. So does one held for over an hour, because a process number can be used again and a window can close between take and remove. `held` finds the claim on disk by this process's number, so no table in memory has to agree with it.

### core.py · a live number with a dead address
- refers-to: core.py :: _running; disk.py :: answers
- kind: rationale
- logged: v0.1.0 · 2026-12-25

A process number is used again after a crash, so a live number alone does not say that the app runs. A record whose address does not accept a connection within 0.3 s is left out, but not deleted: an engine may announce itself a moment before it listens. This process's own record is not probed.

### core.py · back tells an answer from a request
- refers-to: rules.py :: Parcel.returned; fastapi_routes.py :: dispatch
- kind: rationale
- logged: v0.1.0 · 2026-12-25

The plan's parcel has no field that says "this is the answer". `back.app` does: when it is the receiver, the object is the receiver's own. So an answer carries the same `back` it came with, and a parcel can never name a third app or be sent to its own sender. An answer skips the check of what the app takes, because that app asked for it.

## python/formlink/disk.py

### disk.py · os.kill is not asked on Windows
- refers-to: disk.py :: alive, _alive_windows
- kind: rationale
- logged: v0.1.0 · 2026-12-25

On Windows os.kill(pid, 0) is a console event or ends the process, so OpenProcess with PROCESS_QUERY_LIMITED_INFORMATION and GetExitCodeProcess are used there. Access denied means that the process exists. Not run on Windows here.

### disk.py · what counts as a link
- refers-to: disk.py :: open_plain, is_link, folder
- kind: rationale
- logged: v0.1.0 · 2026-12-25

O_NOFOLLOW covers the last step of a path only, so `folder` checks every step below `<family>` itself. O_NONBLOCK keeps a named pipe from holding the engine. On Windows every reparse point is refused, junctions included, since O_NOFOLLOW is not there. A read error that is not about a link stays an OSError, so `take` puts the parcel back and does not call it damaged.

## python/formlink/fastapi_routes.py

### fastapi_routes.py · the form is read in the handler
- refers-to: fastapi_routes.py :: _form, dispatch, router
- kind: rationale
- logged: v0.1.0 · 2026-12-25

FastAPI reads a declared form before it runs dependencies, so an `UploadFile` parameter would have let a caller without the key write 2 GB to the temporary folder before the guard answered. The handler takes the Request, so the guard runs first, then the length is checked, then the body is read. A body without a length is refused.

### fastapi_routes.py · files are downloads
- refers-to: fastapi_routes.py :: file
- kind: rationale
- logged: v0.1.0 · 2026-12-25

A received SVG or HTML file must never open as a page of the engine's own origin, so every file is application/octet-stream, an attachment and nosniff, whatever its format. The window reads the bytes and gives them to its importer.

## pack.py

### pack.py · one version, four places
- refers-to: pack.py :: version_of
- kind: rationale
- logged: v0.1.0 · 2026-12-25

The three packages follow one SPEC.md and go out together, so they carry one version and pack.py refuses a tree where they differ. The record sits outside the archive, as for formvector.
