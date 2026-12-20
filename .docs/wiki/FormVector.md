# formvector

`@formai/vector`, the vector library FormPath and FormMorpheus share: FormPath's document engine, its drawing and editing tools, their cursors, icons and option descriptors, and their strings in 29 languages, with a registry where each tool says which kinds of object it acts on. It is TypeScript source under Apache-2.0, published here like the binaries so every Form app with vector drawing runs the same code. `formvector/README.md` is the full reference.

## Layout

| Path | What lives there |
| --- | --- |
| `formvector/index.ts` | The public entry and `FORMVECTOR_VERSION` |
| `formvector/engine/` | FormPath's document engine: model, geometry, path operations, paint, canvas rendering, hit testing, history |
| `formvector/tools/` | FormPath's tools, `registry.ts` (tools, kinds, panels, option descriptors), `acts.ts` (the kinds of each FormPath tool), `host.ts` (the app seams) |
| `formvector/ui/` | Cursors, the tool icons as currentColor SVG, `isMac` |
| `formvector/ui/kit/` | The UI kit (0.3.0): the tool rail, option bar, Stage, text editor, panels, dialogs and Layers panel both apps use, with `kit.css` |
| `formvector/i18n/` | The library's strings: rows copied from FormPath's 25 tables, and Greek, Serbian (Latin), Arabic and Hindi from FormMorpheus's tables and by hand |
| `formvector/extras/` | Features ported from FormMorpheus |
| `formvector/pack.py` | Packs the archive from a commit, writes the record, `SHA256SUMS` and the release notes; `--check` compares |
| `formvector/strings.py` | Copies the strings' rows from a FormPath checkout (and, with `--formmorpheus`, a FormMorpheus one for the four languages FormPath lacks); `--check` compares and fails on a missing row, composed tool names included |
| `formvector/records/formvector-<version>.json` | The record of each version |
| `.github/workflows/formvector.yml` | Typecheck and record check on pull requests; publish on the tag |

## A release

The tag `formvector-<version>` carries `formvector-<version>.tar`, the record `formvector-<version>.json` and `SHA256SUMS`. The archive holds one folder, `formvector-<version>/`, with `index.ts`, `package.json`, `tsconfig.json`, `README.md`, `LICENSE`, `THIRD-PARTY-NOTICES.txt` and the folders `engine`, `tools`, `ui`, `i18n` and `extras`. The record names the version, the asset, its SHA-256, the file count, the source commit and the licence. The record is beside the archive, never inside it.

The archive is reproducible: `pack.py` reads the files from git at a commit, sorts them, sets every time, owner and group to 0 and leaves the tar uncompressed, so the same commit gives the same SHA-256 on any machine. gzip is left out because its bytes depend on the zlib that writes them.

## How an app uses it

1. It carries a copy of the record (FormPath: `frontend/formvector.json`).
2. Its setup script downloads `https://github.com/nodemode-dev/formai-binaries/releases/download/formvector-<version>/formvector-<version>.tar`, checks the SHA-256 against the record, and unpacks the top folder to `frontend/vendor/formvector/`, which git ignores. If the hash differs, nothing is installed.
3. `FORMVECTOR_ARCHIVE=/path/to/formvector-<version>.tar` uses a local archive instead, for a version not yet published, still checked against the record.
4. npm `preinstall` or `prebuild` and the app's CI run the script; TypeScript and Vite resolve `@formai/vector` to the vendor folder through a path alias.
5. The app installs `paper` 0.12.18, calls `setFontSource` at boot, and its text editor sets `typing.editor`.
6. An app that uses the UI kit calls `installKit(host)` once at boot and loads `ui/kit/kit.css` before its own styles.

## The UI kit

Since 0.3.0 the vector UI is written once, in `formvector/ui/kit/`: the tool rail (one or two columns, the menus' more-below hint, floating and docked back), the option bar with its "cannot act here" hint, the Stage on its own view (FormPath) or over a host's affine matrix (FormMorpheus), the text editor, Color, Swatches, Gradient, Swatch and Brush Libraries with ASE in and out, Pattern Options, Linked Palette and Brush Strokes, the graph, perspective and width point dialogs, the Color Picker, and the Layers panel with FormPath's right-click menu. Each app gives what is its own (icons, strings, the storage prefix, its dialog shell and popup menu, its dropdown, notices, file saving, fonts, commands) through one `KitHost`, and no kit file imports anything outside the library. `kit.css` is scoped with `:where(.cv-kit)` and built on `--kit-*` tokens that fall back to the design tokens both apps share; z-index only from the app's scale.

## Kinds

Every tool has `acts`, a list of `ActKind`: the node kinds (`layer`, `group`, `path`, `compound`, `stroke`, `text`, `image`, `symbol`, `blend`, `envelope`, `mesh`, `repeat`) and `shape` (a path with a live shape), `canvas` (makes new objects) and `view` (acts on the view). `canAct(id, nodes)` and `toolsActingOn(nodes)` let an app dim the tools that cannot act on the selection, and `convertToPath` gives the one-click conversion.

Since 0.2.0 a brush stroke can be a node kind of its own, `stroke`: a centre line of samples with a size, pressure, tapers and a brush style. A host opts in with `registerExtras(icons, { set: 'all', strokeKind: true })`, as FormMorpheus does; without it the Vector Brush draws 0.1.0's path with its centre line in `ext`, so a host whose save and export know only 0.1.0's nodes (FormPath) loses nothing. With it on, a brush or stamp style can also be drawn on a plain path's own line, and a stamp keeps each shape's color. `registerNodeKind` adds a kind that the engine renders, hit-tests, bounds and transforms as the path it gives; `lowerDoc` turns every such node into its path for an app's own exporter, and `docSvg` writes a document's vector art as SVG.

## Seams for animating hosts

Since 0.3.0 every commit also reports which points it added and dropped and where they came from (`PointMap`, with `engine.pointIds` on), tools refuse to edit hidden or locked layers and objects, every canvas comes from `setCanvasFactory`, and strings made at run time go through `vt`, `vf` and `vn` in all 29 languages. FormMorpheus keys points per frame, so 0.2.0 adds `engine.replaceDocument` (a document in without a history step), `engine.commitHook` (sees and may change every commit before it is kept), the `commit` event, stable point ids (`engine.pointIds`, `keepPointIds`), `LayerNode.clipBelow` (a layer clipped by alpha to the one below) and `setDirectFalloff`. None of them changes what FormPath does unless it turns them on.

## Cutting a version

1. Change the source on a branch; bump `package.json` and `FORMVECTOR_VERSION` in `index.ts`; log the reason in `formvector/HASHOUT_LOG.md`.
2. Commit, then run `python3 formvector/pack.py` and commit the record last as `chore(release): formvector <version>`.
3. After the pull request merges, push the tag `formvector-<version>`. The workflow checks the tag against `package.json`, refuses if the release exists, checks the record against a fresh pack and publishes.
4. Put the record into each app through a pull request.

## The contract

1. The `formvector-` prefix is the library's.
2. A published tag is never replaced; a change is a new version.
3. The app pins the archive's SHA-256; a different archive is never installed.

## Related

[[Records-and-Archives]] · [[Using-the-Binaries]] · [[Releasing]]
