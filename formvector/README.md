# formvector

`@formai/vector`, the vector library FormPath and FormMorpheus share: the document engine, the drawing and editing tools, their cursors and icons, their option descriptors and their strings in 25 languages. It is FormPath's own engine and tools, moved here so every Form app with vector drawing uses the same code, the same tool names, icons and settings, and the same behaviour. Unlike the other sets in this repository it is TypeScript source, not a program; it is published the same way, as a release archive each app downloads and checks against a SHA-256 record it carries.

Git holds the source. The release archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `formvector-<version>`.

| Tag | Assets |
| --- | --- |
| `formvector-<version>` | `formvector-<version>.tar`, `formvector-<version>.json` (the record), `SHA256SUMS` |

A published tag is never replaced; a change goes out as a new version.

## Layout

The paths below are relative to `formvector/`.

| Path | What it is |
| --- | --- |
| `index.ts` | the public entry: everything the engine exports, the registry, the kinds, the app seams, cursors, icons and strings |
| `engine/` | the document model, geometry, path operations, paint, rendering to a 2D canvas, hit testing, history; FormPath's `frontend/src/engine/`, unchanged except an optional `ext` record on nodes and on the document |
| `tools/` | every FormPath tool, registered on import; FormPath's `frontend/src/tools/` with only their imports changed |
| `tools/registry.ts` | `registerTool`, `Tool`, `ToolContext`, `OptionSpec` (the option bar descriptors), the kinds each tool acts on, and the panel registry; FormPath's `extensions/registry.ts` plus the kinds |
| `tools/acts.ts` | the kinds each of FormPath's tools acts on, by tool id |
| `tools/host.ts` | the two seams an app fills: `typing` (its text editor) and `setFontSource` (its font list) |
| `ui/` | `cursors.ts`, `icons-vector.ts` (the tool icons as currentColor SVG), `platform.ts` |
| `i18n/` | `keys.json` and `locales/<lang>.json`: the strings of `engine/`, `tools/` and `ui/` in FormPath's 25 languages, English being the key |
| `extras/` | features ported from FormMorpheus, registered like the other tools |
| `pack.py` | packs the archive from a commit and writes the record, `SHA256SUMS` and the release notes |
| `strings.py` | copies the strings' rows from a FormPath checkout (`--check` compares) |
| `records/formvector-<version>.json` | the record of each version |
| `HASHOUT_LOG.md` | why things are the way they are |

## Kinds

Each tool says which kinds of object it acts on, so an app can dim a tool that cannot act on the selection, say why, and offer a conversion. `ActKind` is FormPath's node kind (`layer`, `group`, `path`, `compound`, `text`, `image`, `symbol`, `blend`, `envelope`, `mesh`, `repeat`) or one of `shape` (a path with a live shape), `canvas` (the tool makes new objects and needs no selection) and `view` (it acts on the view only). A stroke is not a kind of its own: it is an appearance item of a path, compound or text.

```ts
import { actsOf, canAct, toolsActingOn } from '@formai/vector';
actsOf('scissors');                    // ['path']
canAct('scissors', engine.selected()); // false for a text object
```

A tool may carry its own `acts`; FormPath's tools take theirs from `tools/acts.ts`.

## Extras

`extras/` holds features ported from FormMorpheus 0.91.0, registered like the other tools. Call `registerExtras(icons)` once at boot with the app's icon record; `@formai/vector` exports it, and the rest of `extras/index.ts` as `extras`.

- **Vector Brush** (`vectorBrush`, Shift+F): a brush stroke that stays a stroke. Its width follows the pen (or the mouse's speed), the ends taper, Smooth or Rope steadies the line, and a line that ends where it began closes. The stroke is a path node holding its outline, with the centre line in `ext['formvector.vbrush']`; moves, scales and turns made by any tool carry onto the centre line, and an outline edited point by point becomes a plain path. Convert to Path, or Draw as Paths, gives the same smooth outline FormMorpheus gives.
- **Magnet** (`magnet`, Shift+K): every point inside the circle follows the drag by (1-(d/r)^2)^3, most at the centre and none at the edge, with its handles. No points are added, so a sparse path shows corners where it bends. [ and ], Alt-drag or the Radius field change the radius, which is kept between sessions.
- **Linked Palette** (panel `linked-palette`, Alt+Mod+L): a color group of global swatches used as a palette. Palette from Selection links the selection's colors to new entries; editing an entry repaints everything linked to it; Delete Entry asks whether linked objects keep their color or move to another entry. Custom styles (brush profiles, stamps along a stroke, generated tiles) are kept in the document under `doc.ext['formvector.styles']`; editing one redraws every stroke and fill linked to it.
- Strings: `extras/i18n/locales/<lang>.json`, loaded with `extraStrings(code)`.

## How an app uses it

1. Carry a copy of the record (`frontend/formvector.json` in FormPath). The app reads `version`, `asset` and `sha256`.
2. A setup script downloads
   `https://github.com/nodemode-dev/formai-binaries/releases/download/formvector-<version>/formvector-<version>.tar`,
   checks its SHA-256 against the record, and unpacks the contents of the one top folder `formvector-<version>/` to `frontend/vendor/formvector/`, which git ignores. If the hash differs, nothing is installed and the script says so.
3. `FORMVECTOR_ARCHIVE=/path/to/formvector-<version>.tar` makes the script use that file instead of the download, for a version not yet published. It is still checked against the record's hash.
4. The app's npm `preinstall` or `prebuild` and its CI run the script.
5. TypeScript and Vite resolve `@formai/vector` to `frontend/vendor/formvector/index.ts` and `@formai/vector/*` to the files under it, through a path alias.
6. The app installs `paper` 0.12.18 itself; the engine imports `paper/dist/paper-core`.
7. At boot the app calls `setFontSource({ families, stylesOf, aliasesOf })` with its own font functions, and its text editor sets `typing.editor` on the `typing` object it imports from the library.

```ts
import { Engine, toolList, setFontSource, typing, VECTOR_ICONS, vectorStrings } from '@formai/vector';
import { getTool } from '@formai/vector/tools/registry';
import { geomBounds } from '@formai/vector/engine/bounds';
```

## Checks

```
cd formvector && npm ci && npx tsc --noEmit -p tsconfig.json
python3 formvector/pack.py --check
python3 formvector/strings.py --formpath path/to/formpath --check
```

The typecheck covers the library and its extras on their own, with no app around them. `pack.py` refuses any import of a packed file that leaves the folder, other than `paper`.

## Cutting a new version

1. Change the source on a branch. When FormPath's engine or tools change, copy the changed files here with only their imports adjusted, and run `strings.py --formpath <checkout>` for their strings.
2. Bump `version` in `package.json` and `FORMVECTOR_VERSION` in `index.ts` (minor for features, patch for fixes), and add a `HASHOUT_LOG.md` entry.
3. Commit, then run `python3 formvector/pack.py`. It packs the committed tree (never uncommitted files), writes `records/formvector-<version>.json` and puts the archive in `formvector/dist/`. Commit the record last, as `chore(release): formvector <version>`. The record is outside the archive, so committing it does not change the archive.
4. Open a pull request. The `formvector` workflow typechecks the library and checks the record against a fresh pack.
5. After the merge, push the tag `formvector-<version>` on the merge commit. The workflow checks the tag against `package.json`, refuses if that release exists, checks the record again, and publishes the archive, the record and `SHA256SUMS`.
6. Copy the record into each app (`frontend/formvector.json`) through a pull request, so the app pins the new hash.

The archive is reproducible: the same commit gives the same bytes and the same SHA-256 (entries sorted, times, owners and groups 0, files 0644, folders 0755). It is an uncompressed tar on purpose: gzip's bytes depend on the zlib that writes them (CI's stock zlib and zlib-ng gave different `.tar.gz` files from the same content), and the record has to match the archive CI publishes.

## Licence

Apache-2.0 (`LICENSE` in this folder, FormPath's). The code comes from FormPath, the same owner, and holds no third-party code. Its one dependency, paper.js 0.12.18 (MIT), is installed by the app and is not inside the archive; `THIRD-PARTY-NOTICES.txt` carries its licence.
