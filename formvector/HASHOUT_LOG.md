# HASHOUT_LOG · formvector

Living context log for `formvector/`. In-code comments stay near zero; the reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Read this before editing. Newest entry first within each file.

## Org-navi-map

```text
formvector/
├── index.ts              the public entry, FORMVECTOR_VERSION
├── package.json          @formai/vector, version, paper 0.12.18, TypeScript 7.0.2 for the typecheck
├── tsconfig.json         strict, bundler resolution, the library and extras only
├── engine/               FormPath's document engine
├── tools/                FormPath's tools, registry.ts, acts.ts, host.ts
├── ui/                   cursors.ts, icons-vector.ts, platform.ts
├── i18n/                 keys.json, locales/<lang>.json, index.ts
├── extras/               features ported from FormMorpheus (agent X's folder)
├── pack.py               the archive, the record, SHA256SUMS, release notes
├── strings.py            the strings' rows from a FormPath checkout
├── records/              formvector-<version>.json
├── LICENSE, THIRD-PARTY-NOTICES.txt, README.md, HASHOUT_LOG.md
```

## Table of contents

- the library as a whole · where it comes from
- tools/registry.ts · acts, kinds and panels
- tools/acts.ts · the kinds of FormPath's tools
- tools/host.ts · the app seams
- engine/types.ts · ext on nodes and on the document
- i18n · rows copied from FormPath
- pack.py · a reproducible archive from a commit

## the library as a whole

### formvector · where it comes from
- refers-to: engine/**, tools/*.ts, ui/cursors.ts, ui/icons-vector.ts, ui/platform.ts
- kind: rationale
- logged: v0.1.0 · 2026-12-19

The base is FormPath's code at 0.73.0 (origin/main 253f505): `frontend/src/engine/` whole, `frontend/src/tools/`, `extensions/registry.ts` (now `tools/registry.ts`), `ui/cursors.ts` and `ui/icons-vector.ts`. The owner's decision is one vector library for FormPath and FormMorpheus, kept here so every Form app takes it the way it takes its binaries. It was extracted, not redesigned: FormPath must behave the same after it switches. The tools changed only in their imports: `../extensions/registry` is `./registry`, `../ui/dom` is `../ui/platform` (the `isMac` line, the only thing the select tool took from it), and `../ui/text-editor` and `../io/fonts` are `./host`. The text editor is a DOM class bound to FormPath's stage, and `io/fonts.ts` loads HarfBuzz and calls the engine service, so both stay in the app. The engine still makes a canvas with `document.createElement` where `OffscreenCanvas` is missing, as in FormPath; that fallback was kept so behaviour stays the same. `CUT.md` in the sprint folder has the dependency graph.

## tools/registry.ts

### tools/registry.ts · acts, kinds and panels
- refers-to: tools/registry.ts :: ActKind, Tool.acts, actsOf, kindsOf, canAct, toolsActingOn, PanelModule, registerPanel, panelList, getPanel
- kind: rationale
- logged: v0.1.0 · 2026-12-19

A user could not tell which tool works on which kind of drawing; the library now says it, so an app can dim a tool, explain it, and offer a conversion. `ActKind` is FormPath's own `NodeKind` plus `shape` (a path with a live shape), `canvas` (makes new objects, so it is never dimmed) and `view` (acts on the view). `kindsOf` gives a live-shape path both `path` and `shape`. `Tool.acts` is optional so FormPath's tool modules keep their bytes: their kinds sit in `tools/acts.ts`, and a tool's own `acts` wins. The panel registry is for extras that are panels rather than tools (agent X's linked palettes); the app renders `options(engine)` with its option bar renderer.

## tools/acts.ts

### tools/acts.ts · the kinds of FormPath's tools
- refers-to: tools/acts.ts :: TOOL_ACTS
- kind: rationale
- logged: v0.1.0 · 2026-12-19

One entry per registered FormPath tool id (86, the shape, graph and symbolism families spread from their id lists). The kinds were read from what each tool tests (`n.kind === ...`) and what it does: anchor tools act on paths and compounds, the liquify and detail brushes on paths, compounds and groups (they walk groups), type tools on text and, for area and path type, on paths. Selection lists every object kind. A tool missing here gets no kinds, which an app shows as acting on nothing; a new FormPath tool needs an entry.

## tools/host.ts

### tools/host.ts · the app seams
- refers-to: tools/host.ts :: typing, TypingEditor, TypeRequest, setFontSource, families, stylesOf, aliasesOf
- kind: rationale
- logged: v0.1.0 · 2026-12-19

`typing` is the same singleton FormPath's `ui/text-editor.ts` exported; the app's editor must set `typing.editor` on this object, so the app imports it from here and re-exports it. `TypingEditor` lists only what the type tools call. The font functions start empty and the app installs its own with `setFontSource` at boot; until then the Font and Style lists are empty.

## engine/types.ts

### engine/types.ts · ext on nodes and on the document
- refers-to: engine/types.ts :: NodeBase.ext, Doc.ext
- kind: rationale
- logged: v0.1.0 · 2026-12-19

Agent X asked for a place to keep the extras' data: the Vector Brush's centre line on its node and the custom styles on the document. Both are optional and typed only, so nothing in the engine reads them; nodes are spread when cloned and transformed and history keeps the whole document, so the field survives those. Keys are namespaced (`formvector.<extra>`). X's larger request, a registry for new node kinds, was declined for 0.1.0: export to SVG, PDF and AI lives in each app, outside the library, so a new kind could not be saved there, and adding cases in the engine would change FormPath's behaviour.

## i18n

### i18n · rows copied from FormPath
- refers-to: i18n/keys.json, i18n/locales/*.json, i18n/index.ts :: vectorStrings; strings.py
- kind: rationale
- logged: v0.1.0 · 2026-12-19

FormPath translates by English string. `strings.py` harvests `engine/`, `tools/` and `ui/` with FormPath's own harvester (`setup/i18n.py`, imported from a FormPath checkout) and copies the matching rows of its 25 tables unedited: 1389 keys, none missing. The one string the library added itself, the panel registry's `duplicate panel: {0}`, has no FormPath row, so it is translated by hand in `i18n/own.json`, worded like FormPath's `duplicate tool: {0}` and with each table's own word for panel; own rows are used only where FormPath has none. The tables here are for apps that do not have FormPath's; FormPath keeps its own. `vectorStrings(code)` loads one language lazily, as a dynamic JSON import Vite splits out. `extras/` keeps its own strings.

## pack.py

### pack.py · a reproducible archive from a commit
- refers-to: pack.py :: tree, outside, build, recheck, source_commit; records/formvector-<version>.json; ../.github/workflows/formvector.yml
- kind: rationale
- logged: v0.1.0 · 2026-12-19

The files come from `git ls-tree` and `git cat-file` at a ref, never from the working tree, so untracked or uncommitted files cannot change the archive and the same commit gives the same SHA-256. Entries are sorted, every time is 0, owners are 0 with no names, files are 0644 and folders 0755. The archive is an uncompressed tar, unlike `pack_release.py`'s `.tar.gz` for ffmpeg: those records are written from the build that is published, but this record is committed before CI packs, and gzip's bytes depend on the zlib (PR #18's check failed with record 31e54cd3... from zlib-ng and fresh pack 2c6d56d8... from CI's stock zlib, for the same tar 9afa2baf...). The record is outside the archive (a file cannot hold its own hash), so the release commit that writes it does not change the archive. `source.commit` is the last commit that changed a packed file; signing on merge rewrites it, so `--check` and the workflow compare version, asset, sha256 and the file count, not the commit. Before packing, every import of a packed file must resolve inside the folder or name `paper`.
