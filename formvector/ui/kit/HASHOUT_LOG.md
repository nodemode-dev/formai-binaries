# HASHOUT_LOG · formvector/ui/kit

Living context log for the kit, the DOM UI layer FormPath and FormMorpheus build their vector UI from. In-code comments stay near zero; the reasons and choices live here. Newest entry first within each file.

## Org-navi-map

```text
ui/kit/
├── index.ts              the kit's public entry (also `kit` on the library root)
├── host.ts               KitHost, installKit, t / tf / tn, storeKey, localize, the kit's own grip and pin icons
├── dialog.ts             Dialog on the host's dialog shell, promptName
├── dom.ts                patchList and the set* helpers (no app code)
├── rail.ts               Rail, railMarkup, paintCss
├── rail-dock.ts          RailDock: columns, floating, docking
├── tool-groups.ts        the rail's groups and each group's last tool
├── options.ts            OptionsBar and its fit hint
├── coherence.ts          fitOf: can a tool act on this drawing
├── stage.ts              Stage on its own view (FormPath) or over a host matrix (FormMorpheus)
├── overlay-space.ts      the overlay canvas on any affine block matrix
├── text-editor.ts        the type tools' editor
├── form-dialog.ts        askForm, formHooks
├── tool-dialogs.ts       hostToolCommands: what toolHost.run opens
├── width-point-dialog.ts, ase.ts, pattern-thumb.ts, palette.ts, color-sampler.ts, text-decode.ts, keys.ts
├── panels/               color, color-picker, libraries, pattern-options, graph-data, graph-dialogs,
│                         perspective-grid, preview-edit, layers, layer-menu, registered, kit (controls)
├── kit.css               the kit's look on --kit-* tokens, scoped :where(.cv-kit)
```

## Table of contents

- the kit as a whole · why one layer, where each file comes from
- host.ts · the one host interface
- stage.ts · two Stages in one
- rail.ts, rail-dock.ts · markup, data-kit, columns and floating
- panels/layer-menu.ts · FormPath's right-click menu for both apps
- kit.css · scope, tokens, load order
- index.ts · every helper the apps use, from the entry

## 0.3.1

### index.ts

- 2026-12-19 · FormPath 0.75.0 imports `iconButton` from `@formai/vector/ui/kit/panels/kit` in three files (the Attributes panel, Properties and the library kits), a path that is not part of the kit's entry and may move. `iconButton` and `fmtNum`, the number format the kit's fields use, are now exported from `ui/kit/index.ts`, so `@formai/vector/ui/kit` carries every kit helper the two apps import. FormMorpheus has no deep kit imports; its `fmtNum` in the brush studio is its own.

## 0.3.0

### the kit as a whole

- 2026-12-19 · FormMorpheus 0.92.0 got FormPath's look by copying FormPath's UI files into `ui/vec-studio/`, with improvements (the affine overlay, pattern thumbnails, the one or two column rail with the menus' more-below hint, the floating rail, the fit hint, no inert buttons, the clipping fixes). Two copies drift, so the kit is one copy in the library. Each file started from FormMorpheus's version and was diffed against FormPath's original; what FormPath had and FormMorpheus had dropped came back: the Graph Column, Graph Marker and Graph Design dialogs, the Brush Libraries panel and the user brush and symbol libraries, the select search `terms`, the select disposers, and the whole of FormPath's own-canvas Stage (pasteboard, artboards, view turn, wheel and pinch).
- No import leaves the library: app pieces (strings, icons, dialogs, menus, dropdowns, notices, file saving, fonts, the canvas) come through `KitHost`. Storage keys are the app's prefix plus the same names both apps used, so saved choices carry over.

### host.ts

- `t`, `tf` and `onLanguage` are optional: the app's table first, the library's (`vt`, `vf`, `onVectorText`) for anything the app does not carry. `tn` is `vn` so counts take each language's plural forms.
- `icon` may return an empty string; the kit then draws its own `grip` and `pin`, since FormPath has neither.
- `localize` and `localized` keep the English of `title`, `aria-label`, `placeholder` and `data-kit-say` text on the element, so static markup relabels in place after a language change.

### stage.ts

- One Stage: without a `KitStageHost` it is FormPath's canvas (own viewport, CSS turn of both canvases, pasteboard and artboards, wheel and pinch, widgets placed in Stage pixels); with one it is FormMorpheus's overlay on any block matrix (the scene canvas carries the block's CSS matrix, the overlay stays in Stage pixels through `docAwareOverlay`, widgets are kept upright with `--kit-up`). The standalone branches are FormPath's code as it was, so FormPath draws pixel for pixel as before.

### rail.ts, rail-dock.ts

- The rail writes its own markup into an empty element. Its chevron and drawing-mode button carry `data-kit`, not `data-cmd`: FormPath runs every `button[data-cmd]` click as a command, which toggled them twice.
- RailDock keeps the column choice under `toolColumns` (FormPath's own key) and sets `--kit-rail-w` on the wrap, so each app maps its layout width to it.

### panels/layer-menu.ts

- FormPath's Layers right-click menu was its app context menu. The kit builds the same rows on the library engine, each run by the host's command of that id when the host has one, so FormPath keeps its clipboard and dialogs and FormMorpheus's Objects panel gets the menu. A row with neither is left out (no inert rows).

### kit.css

- Built from FormMorpheus's port of FormPath's rules, scoped with `:where(.cv-kit)` so it adds no specificity: an app stylesheet loaded after it keeps its own tunings of shared controls (FormPath's Properties, Align and Character panels use the same controls). Colours, spaces and z-index come from `--kit-*` with the shared token names as fallback; z-index only from the host's scale.
