# formlink, schema 1

How Form apps on one computer see each other and hand work over. The Python and Go packages here follow this page, and so must any other reader or writer. `schema.json` describes the records; this page also has the rules a schema cannot say.

There is no server and no network traffic between apps. Everything is a file in one private folder. An app's address is in its presence record only so that others can tell that it answers.

## The folder

`<family>` is:

| System | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/formai` |
| Windows | `%LOCALAPPDATA%\formai` |
| Linux | `${XDG_DATA_HOME:-~/.local/share}/formai`; a relative `XDG_DATA_HOME` is ignored |

`FORMAI_LINK_DIR` (a full path) takes the place of `<family>`. Below it:

```text
<family>/link/
├── apps/<app>.json                         an app that runs now
├── known/<app>.json                        what an app said it takes when it last started
└── inbox/<app>/
    ├── <id>/                               a parcel that waits: parcel.json and its files
    ├── <id>.<pid>.part/                    being written by the process <pid>
    ├── <id>.<pid>.<unix seconds>.taken/    held by the process <pid> since then
    └── <id>.<pid>.<8 hex digits>.gone/     being deleted
```

1. `link` and every folder in it are plain folders of this user with mode 0700. A writer makes them so, and a reader sets the mode again when it is wider. On Windows the folder inherits the user's own rights from `%LOCALAPPDATA%`.
2. Files have mode 0600. A record or a parcel's file that others can write to is refused.
3. A symbolic link, a junction or any other reparse point in place of a folder or file below `link` is refused, and so is a folder or file that another user owns. Files are opened without following links.
4. `<family>` is refused when every user can write to it, unless it has the sticky bit.
5. A record is written under a temporary name, `.<name>.<pid>.<random>.tmp`, and renamed. A temporary file older than an hour may be removed.

Two processes of the same user can read and change each other's files on every desktop system, so these rules keep other users out and catch accidents and damage. They are not a wall between programs of one user. That is why the receiving app always asks the person first.

## Names

| Field | Rule |
| --- | --- |
| app id | FormPortal's product id: `[a-z][a-z0-9]*` in parts joined by `.` or `-`, at most 32 characters, not a Windows device name (`form.md` is one, `nul` is not) |
| parcel id | `YYYYMMDDtHHMMSS-` in UTC and 32 lowercase hex digits from a secure random source |
| kind | one of the seven below |
| format | `[a-z0-9]{1,16}`, the usual file extension without its dot |
| what an app does | `[a-z0-9][a-z0-9-]{0,63}`, for example `photo-edit` |
| file name | 1 to 200 characters and at most 200 bytes of UTF-8; none of `/ \ : * ? " < >` or a vertical bar, no control or text direction character, no `..`, no dot or space first or last, not a Windows device name, not `parcel.json`; no two the same when case is ignored. A writer should write NFC |

A reader refuses a name that breaks a rule. It never repairs one.

## Presence

A running engine writes `apps/<app>.json`:

```json
{"schema": 1, "app": "formpath", "name": "FormPath", "version": "1.2.0", "url": "http://127.0.0.1:8420", "pid": 4711,
 "accepts": [{"kind": "vector", "formats": ["svg", "fpth"]}], "does": ["trace"]}
```

- `url` is `http://`, a loopback address (`127.0.0.0/8`, `::1` or `localhost`) and a port, with nothing after it. Anything else is refused.
- At a normal end the engine removes the record, if the record still has its pid.
- A reader ignores and removes a record whose process is gone. It ignores, and leaves alone, a record whose address does not accept a connection: a new process may have the old number.
- An engine that finds its record missing, or a dead process's record in its place, writes it again. It looks whenever it reads its inbox.
- `accepts` or `does` entries a reader does not know are left out; the rest of the record counts.
- When two engines of one app run, the last one's record stands, and both read the same inbox.

At each start the engine also writes the same record without `url` and `pid` to `known/<app>.json`, and leaves it there. So an app that is installed and closed can still be offered, and the parcel waits for it.

An app is *installed* when FormPortal's `installed.json` has it, on the stable, beta or nightly channel in that order, and the path exists in FormPortal's folder for that app. An installed app without a known record has not run with this feature: it is listed as not ready, and nothing can be sent to it.

## Parcels

`parcel.json`:

```json
{"schema": 1, "id": "20261225t223436-127e472f2370ecf35eb807bf6c3e51a5", "from": "formdesign", "to": "formpath", "kind": "vector",
 "title": "Logo", "files": [{"name": "Logo.svg", "format": "svg", "sha256": "..."}],
 "back": {"app": "formdesign", "document": "d-1", "object": "n-7"}, "made": "2026-12-25T22:34:36Z"}
```

| Kind | Formats an app is expected to use |
| --- | --- |
| `vector` | svg, fpth |
| `picture` | png, tiff, psd |
| `layout` | idml, pdf |
| `document` | pdf, docx, md |
| `audio` | wav, flac, mp3 |
| `video` | mp4, mov, webm |
| `timeline` | otio |

An app may name other formats in `accepts`; the kinds are fixed in schema 1.

Limits: 1 to 256 files, 2 GiB for all of them together, 1 MiB for `parcel.json`, 64 KiB for a presence record, 200 characters for `title`, 512 for `document` and for `object`, 200 parcels waiting for one app.

### Sending

1. The receiver must have a presence or known record that takes the kind and every file's format. An answer (below) needs only the record.
2. Make `<id>.<pid>.part`, write the files into it, each made new and never over another, flush them, write `parcel.json` last.
3. Rename the folder to `<id>`. Until then no reader looks at it. When anything fails, remove the folder.

### Receiving

1. While it runs, and at its start, the receiver lists its inbox. A folder that breaks a rule is left out of the list.
2. **It asks the person before it opens anything.**
3. To take a parcel, rename `<id>` to `<id>.<pid>.<unix seconds>.taken`. The rename is what decides between two processes: one succeeds, and for the other the folder is gone.
4. Check `parcel.json` again and every file's SHA-256. When one does not match, remove the parcel and say so. When a file could not be read for another reason, put the parcel back.
5. Open it. Then remove the parcel, or rename it back to `<id>` when it could not be opened.

To remove a parcel, rename it to the `.gone` name first and then delete it, so a program that dies halfway leaves no half parcel that looks whole.

### Cleaning

Whoever starts, sends to an inbox or lists it also cleans it:

| Found | Done |
| --- | --- |
| `.part`, its process gone or older than a day | deleted |
| `.taken`, its process gone or held for over an hour | renamed back to `<id>` |
| `.gone` | deleted |
| `<id>` older than 30 days | deleted |

### Send back

`back` names one object: an app, that app's own name for a document, and its own name for an object in it (empty for the whole document).

- When `back.app` is the sender, the sender wants the work back. The receiver keeps `back` with what it opened and offers *Send back*.
- An answer goes to `back.app` with the same `back`. So when `back.app` is the receiver, the parcel is an answer, and the app replaces that object in one undo step. When the object is no longer there, it says so and offers to add the work as a new object.
- `back` never names a third app.

## The app's own routes

An app's window talks to its own engine only, at `/api/link`, behind the app's own guard. `python/formlink/fastapi_routes.py` has the routes; an engine in another language answers the same.

| Route | Body | Answer |
| --- | --- | --- |
| `GET /apps?kind=&format=` | | `{"apps": [{"app","name","version","accepts","does","running","installed","ready"}]}`, without this app itself |
| `POST /send` | multipart: `parcel`, the JSON `{"to","kind","title","back","files":[{"name","format"}]}`, and one part `files` per file in the same order | `{"id","to"}` |
| `POST /back` | the same with `back` and no `to` | `{"id","to"}` |
| `GET /inbox` | | `{"parcels": [...]}`: parcel.json's fields without `schema`, each file's `size`, and `returned`, true for an answer |
| `POST /inbox/{id}/take` | | the parcel, now held by this engine |
| `GET /inbox/{id}/files/{index}` | | the bytes of a file of a held parcel, as a download |
| `POST /inbox/{id}/release` | | `{"released": true}` |
| `DELETE /inbox/{id}` | | `{"removed": true}` |

An error is `{"detail": "a sentence", "code": "a word"}`:

| Code | Status | Meaning |
| --- | --- | --- |
| `refused` | 422 | a name, a field or a kind breaks a rule |
| `not-accepted` | 422 | the app does not take this kind or format |
| `unknown-app` | 404 | the app has not run with this feature |
| `gone` | 404 | the parcel was opened elsewhere, or removed |
| `damaged` | 409 | a file is not the one that was sent; the parcel has been removed |
| `too-large` | 413 | over 2 GiB |
| `full` | 507 | 200 parcels wait already, or the disk is full |
| `unsafe` | 403 | a link, or another user's file |
| `disk` | 500 | the folder could not be read or written |
| `request` | 4xx | the request is not the multipart form above, or has no length |

## Changing this page

A new field that old readers may ignore keeps schema 1. A changed meaning, a new kind or a new limit is a new schema number, and readers leave out what they do not know.
