# formlink

How the Form apps on one computer see each other and hand work over: a drawing goes from FormDesign to FormPath, is worked on there, and comes back into its place. The contract is [`SPEC.md`](SPEC.md) with [`schema.json`](schema.json); beside it are three small packages that follow it.

| Folder | What it is |
| --- | --- |
| `python/formlink/` | The Python package an app's engine uses. Standard library only; `fastapi_routes.py` also uses the app's own FastAPI |
| `ts/` | `@formai/link`: types, and a client for the app's own engine routes. Imports nothing |
| `go/` | The same calls for an app whose engine is Go. Standard library only |
| `install/formlink.py` | The setup script an app copies |
| `pack.py`, `records/` | The archive and its record |

Nothing goes over the network between apps. A parcel is a folder of files with their SHA-256, in one private folder of the person's own account, and the receiving app asks the person before it opens one. Phones and tablets keep each app's files apart, so there the list of apps is empty.

## Putting it in an app

1. Copy `records/formlink-<version>.json` to `backend/formlink.json` and `install/formlink.py` to `setup/formlink.py`.
2. Add `backend/vendor/` (and `frontend/vendor/`, where the app has a frontend) to `.gitignore`.
3. Run `python3 setup/formlink.py` wherever the app installs its other pinned files, and `--check` in its checks. `FORMLINK_ARCHIVE=/path/to/formlink-<version>.tar` uses a local archive for a version that is not published yet; its hash must still match.
4. Put `backend/vendor` on the Python path before `import formlink`. In a frozen build, add that folder to PyInstaller's `pathex` and name `formlink` and `formlink.fastapi_routes` as hidden imports.
5. In TypeScript, point a path alias `@formai/link` at `frontend/vendor/formlink/index.ts`.

## The engine

```python
import formlink
from formlink.fastapi_routes import router

@asynccontextmanager
async def lifespan(_):
    presence = formlink.announce("formpath", "FormPath", VERSION, f"http://127.0.0.1:{port}",
                                 accepts=[("vector", ["svg", "fpth"])], does=["trace"])
    yield
    presence.withdraw()

app.include_router(router("formpath", guard=window_only))
```

`guard` is a FastAPI dependency of the app that raises when the caller is not the app's own window. It is required, and it runs before a request's body is read. When the app's guard is a middleware that already covers every `/api` route, pass the dependency that belongs to it, or one that checks the same key. The routes refuse a caller from another computer on their own as well. `announce` raises an `OSError` or a `LinkError` when the folder cannot be used; an app should log that and start without it.

| Call | What it does |
| --- | --- |
| `announce(app, name, version, url, accepts, does)` | Writes this app's record and answers a `Presence` with `withdraw()`. The record also goes at interpreter exit |
| `apps(kind=None, format=None)` | The running and the installed apps, each with `running`, `installed`, `ready`, `accepts`, `does`, `path` and `takes(kind, format)`. With a kind, only those that take it |
| `send(to, kind, files, title="", back=None, *, sender=None)` | Puts a parcel in the app's inbox and answers its id. A file is a path, `(name, bytes)`, or `{"name", "format", "data" or "path"}` where `data` may be an open binary file. `sender` is needed only when the process announced several apps, or none |
| `inbox(app)` | The waiting parcels, oldest first: `id`, `sender`, `kind`, `title`, `files`, `back`, `made`, `returned` |
| `take(app, id)` | Takes one for this process alone and checks its files. `path(i)` and `read(i)` give them. As a context manager it drops the parcel at the end and puts it back after an error |
| `release(app, id)`, `drop(app, id)` | Puts a held parcel back; deletes a held or waiting one |
| `safe_name(title, format)` | A file name that keeps the rules, from any title |

Errors are `LinkError` and its kinds: `Refused`, `Unsafe`, `UnknownApp`, `NotAccepted`, `TooLarge`, `Full`, `Gone`, `Damaged`, each with a `code` and an HTTP `status`.

## The window

```ts
import { LinkClient } from '@formai/link';

const link = new LinkClient({ fetch: engineFetch });
const targets = await link.apps('vector', 'svg');
await link.send({ to: 'formpath', kind: 'vector', title: 'Logo', files: [{ name: 'Logo.svg', format: 'svg', data: svg }],
                  back: { app: 'formdesign', document: doc.id, object: node.id } });

const stop = link.watch((parcels) => showWaiting(parcels));
const parcel = await link.take(id);
const text = await (await link.file(id)).text();
await link.remove(id);
```

- Ask the person before `take`. Until then only the title, the sender and the file names are known.
- After opening, keep `parcel.back` with the document. When `back.app` is the sender, offer *Send back*: `link.sendBack({ back, kind, title, files })`.
- A parcel with `returned` true is an answer. Replace `back.object` in `back.document` in one undo step, and offer to add it as a new object when that object is gone.
- An installed app with `ready` false has not run with this feature. It is in `apps()` without a kind and never in a list for a kind; say "Open it once, then it can receive".
- A received file is somebody's work, not code: an SVG goes through the app's own importer, never into the page as it is.

## Checks

```
cd formlink/ts && npm ci && npx tsc --noEmit -p tsconfig.json
cd formlink/go && go vet ./... && GOOS=windows go vet ./...
python3 formlink/pack.py --check
```

## Cutting a new version

1. Change the source on a branch. A change of the folder's layout or a record is a change of `SPEC.md` first, and of all three packages.
2. Set the version in `python/formlink/__init__.py`, `ts/index.ts`, `ts/package.json` (and its lockfile) and `go/rules.go`, and log the reason in `HASHOUT_LOG.md`.
3. Commit, then run `python3 formlink/pack.py`. It packs the committed tree, writes `records/formlink-<version>.json` and puts the archive in `formlink/dist/`. Commit the record last, as `chore(release): formlink <version>`.
4. After the merge, push the tag `formlink-<version>`. The `formlink` workflow checks the record against a fresh pack, refuses a release that exists, and publishes the archive, the record and `SHA256SUMS`.
5. Put the record into each app through a pull request.

## Licence

Apache-2.0 (`LICENSE`), Copyright 2026 NodeAgentc, Inc. There is no third-party code inside.
