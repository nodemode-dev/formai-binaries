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
├── style-dialog.ts       New Style for the Vector Brush
├── width-point-dialog.ts, ase.ts, pattern-thumb.ts, palette.ts, color-sampler.ts, text-decode.ts, keys.ts
├── width-profiles.ts     the width profiles the person added, kept through the host's storage
├── panels/               color, color-picker, libraries, brushes, pattern-options, graph-data, graph-dialogs,
│                         perspective-grid, preview-edit, layers, layer-menu, registered, properties,
│                         stroke, kit (controls)
├── embed.ts              openVectorEditor; embed-shell.ts its dialogs and menu, embed-icons.ts, embed.css
├── kit.css               the kit's look on --kit-* tokens, scoped :where(.cv-kit)
```

## Table of contents

- pattern-thumb.ts · a pattern swatch in its own layout
- the kit as a whole · why one layer, where each file comes from
- embed.ts, embed-shell.ts, embed-icons.ts, embed.css · a whole editor in one call
- host.ts · the one host interface
- stage.ts · two Stages in one
- rail.ts, rail-dock.ts · markup, data-kit, columns and floating
- panels/layer-menu.ts · FormPath's right-click menu for both apps
- kit.css · scope, tokens, load order
- index.ts · every helper the apps use, from the entry
- rail.ts, rail-dock.ts, dom.ts · flyouts and the floating rail in right-to-left languages
- keys.ts · one shortcut formatter
- panels/kit.ts, kit.css · segment labels on one line in every language
- panels/layers.ts, panels/color.ts, stage.ts · row names, swatch names, canvas labels
- coherence.ts, host.ts · the dimmed tool's hint in every language
- panels/properties.ts, panels/stroke.ts, width-profiles.ts · FormPath's Properties, Transform and Stroke panels for both apps
- options.ts, kit.css · a grid of thumbnails, and rows that stay hidden
- kit.css · a registered panel's labels on one line
- panels/layers.ts · the layer clipping mask on a sublayer
- panels/layers.ts · the layer clipping mask in the host's clip style
- stage.ts · a selected brush stroke shows its line
- panels/brushes.ts, panels/libraries.ts, style-dialog.ts, form-dialog.ts, tool-dialogs.ts · brushes of one's own in both apps
- stage.ts, tool-dialogs.ts, panels/properties.ts · turns in a stretched view
- panels/kit.ts · arrow keys in a number field
- stage.ts · a ruler guide over an object
- color-sampler.ts · one color from anywhere in the window
- panels/color.ts, kit.css · the Gradient panel laid out anew
- panels/properties.ts · parts an app adds

## 0.10.0

### stage.ts · a ruler guide over an object

- 2027-01-02 · `guideUnder(p)` is the one answer for the press, the cursor and the hover outline, so the three cannot disagree. It asks the tool's `grips` first. Why is in the library's log, tools/registry.ts.
- A guide moves after 3 px. A press that stays within that is a click, and goes to the tool at the place it was pressed, so an object under a guide can still be selected and no empty undo step is made.
- A second finger clears the guide being dragged with the rest of the press.

Removed: `if (gid && !this.engine.hit(p.doc)) {` with the guide looked up inside it, and the same lookup in `updateCursor`.

### color-sampler.ts · one color from anywhere in the window

- 2027-01-02 · `pickFromWindow` lays a clear veil over the window for its cursor and takes every pointer, mouse and key event in the capture phase, so the click does not press a button, close a menu or change the selection. The listeners stay one task longer than the pick, because the `click` comes after the `pointerup` that ends it.
- `sampleThrough` marks the Stage's overlay. Without it a sample on a guide or an outline gave the color of the guide.

### panels/color.ts, kit.css · the Gradient panel laid out anew

- 2027-01-02 · Asked for in formpath issue 64. The rows go from the whole gradient to one stop. Words became icons where three of them shared a row, since they did not fit in German or Russian; the words are their tooltips.
- Angle and Aspect, and Location and Opacity, share a row and wrap when the words are long. A number field is never narrower than 56 px: with a fixed row "Seitenverhältnis" left it no room at all.
- Controls that do not apply (Aspect of a linear gradient, the stroke mode while Fill is active) are dimmed, not hidden, so the rows stay where they are.
- There is no Spread (Pad, Reflect, Repeat): a gradient here holds its end colors and has nowhere to keep another choice.

Removed: the text segments for the type, `strokeMode` and `method`, `icon('refresh', 16)` on Reverse, and `if (!g) return;` in the ramp's press, which now applies a gradient.

### panels/properties.ts · parts an app adds

- 2027-01-02 · FormPath wanted Character and Paragraph fields here, and those panels are FormPath's own (its fonts, its editor). `sections` lets an app add a part without the kit knowing what it is. The elements are made once; only whether they are shown changes.

## 0.9.1

### panels/kit.ts · arrow keys in a number field

- 2027-01-01 · `setValue` leaves a field alone while it has the focus, so that a sync does not overwrite what is being typed. The arrow keys changed the object and relied on that sync, so the field kept its old number, and a number typed before the steps was written back on leaving. The step writes the field itself now.
- `last` moves with the step, not with the next frame's sync: under load quick presses started from the same number and some were lost. It is read again after `change`, because Rotate and Shear set their field back to 0.
- A step starts from the typed number when there is one (`typing`), else from the object's.

Removed: `let v = (last ?? 0) + d; if (o.min !== undefined) v = Math.max(o.min, v); if (o.max !== undefined) v = Math.min(o.max, v); change(v);`

## 0.6.1

### stage.ts, tool-dialogs.ts, panels/properties.ts · turns in a stretched view

- 2026-12-26 · `syncView` hands the block's matrix to the engine (`Engine.setShown`) each frame; it keeps the old object when nothing changed, so the box cache holds. The rotate dialog and the Rotate field turn through `engine.turned`. Why is in the library's log, engine/index.ts.
- A turn, a slant or a dialog that goes round a point the person has moved puts the mark back on that point: the mark is a share of the box, and the box is another one after a slant.

## 0.8.0

### pattern-thumb.ts · a pattern swatch in its own layout

- 2026-12-26 · Swatch thumbnails tiled the art as a plain grid whatever the pattern was, so a brick or hex pattern, or one with spacing, looked like another pattern until it was on the canvas. `tileThumb` now takes the layout and draws through `patternLattice` and `latticeCopies`, as the canvas does. The key has the layout, since Pattern Options changes it and keeps the art.
### embed.ts, embed-shell.ts, embed-icons.ts, embed.css · a whole editor in one call

- 2026-12-25 · FormVis and FormDesign want vector editing without building a host of their own, so `openVectorEditor` is the kit's third host, inside the library: its own dialogs, menu, icons and status line, all in one element. `embed.css` styles the controls FormPath's stylesheets style (`.cv-btn`, `.cv-num`, `.cv-lrow` and so on), under `:where(.fv-embed)` where kit.css has a finer rule for the same control.
- The overlay element is a manual popover. Flyouts and menus are placed in window pixels with `position: fixed`, and a host dialog with a transform or a backdrop filter would make itself their frame; the top layer has the window as its frame, and staying inside the root keeps key and pointer events inside too. Without `showPopover` it is a plain fixed layer.
- Keys are taken on the window in the capture phase, so a host's document handlers never see them; a key in a field, a kit dialog or an open flyout goes its usual way and is stopped at the root. The Stage blurs what has the focus on a press, so keys also come with the body as their target: they are the editor's while the last press was in it.
- One at a time: the kit's host, `typing`, `toolHost` and the traced-picture seam are single. `destroy` puts back what was there. `kitScope` in host.ts collects every listener, observer and list entry the kit adds outside its own elements; without a scope, as in FormPath and FormMorpheus, nothing is collected and nothing changes.
- The result comes from `io/svg.ts`, not `docSvg`: `docSvg` leaves raster effects, opacity masks and meshes to the host, and an SVG with a shadow would lose it on the way through. Pictures in `doc` are renamed to their own data address, which `openVectorEditor` reads back.
- The option bar's labels are English in the tools' specs; FormPath and FormMorpheus translate the text of the page themselves. `OptionsBar`'s `translate` does it in the kit for a host that does not, and stays off for the two that do, or their tables would see translated text as the English.
- After `destroy` with no kit host before it, the spent host stays in place for 200 ms: frames the bars had asked for still draw once, and would throw without one.
- `askForm` keeps one window per kit host, not one for the page: the window of a destroyed editor would have opened in an element that is gone.
- Layers: Alt with a click on a layer's row selects its art, beside the target circle and the square; a plain click still picks the layer alone.
- The icons were drawn for this set; the apps' own chrome icons are not the library's to give.

## 0.6.0

### panels/brushes.ts, panels/libraries.ts, style-dialog.ts, form-dialog.ts, tool-dialogs.ts · brushes of one's own in both apps

- 2026-12-25 · The owner asked for a way to add brushes. FormPath had one, in its own Brushes panel (`ui/panels/stroke.ts`); FormMorpheus had none, though a tester's report the same week was about its one-entry Brush list. The panel moved here as `BrushesPanel`, with `newBrush` and `brushOptions` beside it, since the Paintbrush's option bar opens the same forms through `toolHost.run`.
- New Brush asks for the type first and the rest after. The name moved to the second form, where the picture is. A type that needs artwork says so at once when nothing is selected, not after its settings were filled in.
- The picture is a form field (`picture`), drawn on white with dark ink: most art brushes are black, and on a dark panel they could not be seen. The brush in it comes from `engine.brushFrom` and `brushWith`, the code that makes and edits the real one.
- My Brushes is a user library with a fixed id, so the User Defined menu, the library panel and Delete Brush there need nothing new. Its brushes are told apart by name and kind, as `addLibraryBrushes` does. `toolHost.myBrushes` hands them to the Paintbrush, which must not import the kit.
- Numbers are kept to a thousandth. An art brush made of one drawn line took 170 KB before; the browser's store holds a few MB.
- `BrushLibraryMenu` is FormPath's menu for a host that has none. How a brush file is read and written is the host's (`BrushFiles`): a zip reader is not this library's business.
- The kinds in the lists were lowercase words no table had a row for, so they stayed English in every language. They are capitalized words with rows now.

## 0.5.0

### stage.ts · a selected brush stroke shows its line

- 2026-12-24 · A selected Vector Brush stroke (node kind `stroke`, which only FormMorpheus turns on) had no outline and no points on the canvas, whatever selected it, so a loop that picked one looked as if it had missed. `traceEdges` draws its centre line, and `drawAnchors` its points once points are picked with Direct Selection. `ownLine` keeps that line for as long as the node stays the same object. Paths look as before.

## 0.3.5

### panels/layers.ts · the layer clipping mask in the host's clip style

- 2026-12-21 · The foot's clipping mask button and Object > Clipping Mask > Make (Ctrl+7) did two different things in FormMorpheus 0.94.0: the button kept the top object's stroke as an outline, the menu stripped the clipping object's paint, and after Release that object stayed invisible. Both now follow `engine.clipStyle`: Make sets `clipUnder` with `clip` when the host asked for `'under'`, and Release takes both off, so a layer clipped by the button and a group made by the menu draw the same way and give every object back whole. FormPath leaves `clipStyle` at `'top'` and sees no change.

## 0.3.4

### options.ts, kit.css · a grid of thumbnails, and rows that stay hidden

- 2026-12-20 · The Style Palette shows styles as thumbnails, so the option bar has a `tiles` kind: a label and a grid of buttons, each an SVG thumbnail with its name as the tooltip, one picked (`is-on`, `aria-selected`). The grid is kept by id: a sync adds, moves or drops only the buttons that changed and sets a button's markup only when its SVG changed, so editing a style repaints one thumbnail and nothing jumps. kit.css gives it `auto-fill` columns of at least 60 px. Two more rules for registered panels: a checkbox row starts with its box, label beside it (it was spread to both ends), and a row `when` hides is `display: none`. Before, `.cv-xpanel-body .cv-opt { display: flex }` beat the `hidden` attribute, so in FormMorpheus's Studio the Linked Palette showed the settings of every style kind at once; FormPath hides them with its own rule.

### kit.css · a registered panel's labels on one line

- 2026-12-20 · In FormMorpheus's Vector Studio the registered panels (Brush Strokes, Linked Palette) sit in a 284 px column. Their option rows are flex rows of a label, a slider, a number box and a unit, all `flex: 0 1 auto`, so the label gave way first: Russian "Размер штампа" and German "Dünnste Stelle" wrapped to two lines at 62 px while the slider kept 104. The label now keeps its width on one line (`flex: none; white-space: nowrap`) and the slider takes what is left (`flex: 1 1 auto; min-width: 48px`). Checked in en, de, ru, fi, hu and el: no label of an option row wraps; only full-sentence notes do, as they should.

### panels/layers.ts · the layer clipping mask on a sublayer

- 2026-12-20 · The foot's Make or Release Clipping Mask for the active layer mapped `doc.layers` only, so on a sublayer it changed nothing. It goes through `updateNode` now, which finds the layer at any depth. A tester's report that masking in the Objects panel did not work came down to this and to FormMorpheus's Studio not running the object menu's keys (that part is the app's).

## 0.3.3

### panels/properties.ts, panels/stroke.ts, width-profiles.ts, dom.ts, kit.css

- 2026-12-20 · A FormMorpheus tester drew a rectangle in the Vector Studio and could not find a way to change its stroke weight: the Studio had no Properties panel and no Stroke panel, because both were FormPath's own code (`ui/properties.ts`, `ui/shape-fields.ts`, `ui/panels/stroke.ts`, `io/width-profiles.ts`) and never moved into the kit. They are moved here unchanged in what they do: `PropertiesPanel` (Transform, Appearance with the fill and stroke chips and the weight, opacity, Quick Actions, the live shape's fields, or the Document part with nothing selected), `TransformPanel`, `ShapeFields`, `refPoint`, `StrokePanel`, and the added width profiles.
- What changed in moving: the text FormPath left to its page translator goes through `t` and `tf` (button labels, "No Document", "{0} Objects", the chips' and the link's labels); the reference point's nine buttons are named in the language ("Reference point {0} {1}" with Top, Middle, Bottom and Left, Center, Right), where FormPath named them in English only; and the dash fields are "Dash" and "Gap", the rows FormPath has, where the lowercase labels had none. `setOwnText` moves into `dom.ts` with them.
- `PropertiesHost`: `run(cmd)` is the app's command; `has(cmd)` says which Quick Actions and Document buttons the app can run, and a button for one it cannot is left out (FormMorpheus runs about two dozen through the engine; FormPath runs all); `document: false` replaces the Document part with "Select an object to see its properties." for an app whose drawings have no units, artboards or view switches of their own. The chips and the Stroke label still send `cv-paint-menu` and `cv-stroke-menu`; FormPath opens its popovers, FormMorpheus brings its Color and Stroke panels into view.
- The width profiles are read through `readStore`/`writeStore` (`<prefix>widthProfiles`), on first use since the host is installed after the module loads. With FormPath's prefix `formpath.` the key is `formpath.widthProfiles`, the one FormPath already writes, so its saved profiles carry over.
- kit.css has the panels' rules on the kit's tokens. The X, Y, W and H fields take 2 px less padding and gap than FormPath's: a 3840-pixel movie's 1066.67 is 50 px of text and the field had 48.
- FormPath keeps its own copies for now; moving it onto these is the next step, and its own rules load after kit.css and win where both style a control.

## 0.3.2

### coherence.ts, host.ts

- 2026-12-19 · The hint on a dimmed tool (its tooltip and the option bar's note) listed the kinds it acts on in English in every language ("選択ツールはgroups, paths, compound paths, …に作用します"): the kind words had no rows, `named()` joined them with an English ", " and ", …", and the sentence put the list where each language needs a different case. Each kind is now a plural noun with a row in all 29 languages ("images" and "text objects" replace "pictures" and "text", whose existing rows were count forms such as 张图片 and kuvaa), read when the hint is made; the list is joined by `vlist`, the library's `Intl.ListFormat` in the current language, and past three kinds ends in "others" (German "Gruppen, Pfade, zusammengesetzte Pfade und weitere", Japanese "グループ、パス、複合パス、その他", Arabic with و). The hint is three whole sentences with the list after a colon, so neither the tool's name nor the list has to change form: "{tool} works on: {kinds}. The selection has none of them.", the same with "This drawing", and "Nothing to work on yet. ...". FormPath passes the kit only `t`, whose lookup matched these sentences against its shorter patterns and translated them piece by piece ("The selection has none von them"), so the kit's `tf` now fills a template from the library's row when the library has one and asks the app only for templates the library lacks. Checked in Chrome on FormPath 0.75.0 with this tree in English, German, Japanese, Russian, Korean and Arabic (the library's table, the page right to left): the tooltip and the option bar read as whole sentences in each, and FormPath's start screen and Swatches panel are pixel-identical to 0.3.1 in English, German and Japanese. The Edit Toolbar's tool names are listed with `vlist` too.

## 0.3.1

### rail.ts, rail-dock.ts, dom.ts

- 2026-12-19 · M3 found that in Arabic the tool flyouts opened off screen: `Rail.place()` put them at the rail's right edge, and in a right-to-left page the rail sits at the window's right edge. `besideRail` (dom.ts) places a popup on the rail's inline-end side (right in LTR, left in RTL), on the other side when that one has no room, and always inside the window; the flyout and the hidden-tools menu use it. The floating rail's drop target and the drag that floats it read the rail's side too (`dockZone` at the home's right edge in RTL, the float threshold and the hint's slack mirrored). Checked in Chrome on FormPath 0.75.0 with this tree at 1366x768, the page set right to left: the rail docks at the right edge, the flyouts of the top and bottom slots open to its left inside the window, floating and dropping back shows the hint at the right edge and docks there; left to right is unchanged.

### keys.ts

- 2026-12-19 · `keyLabel(combo)` is the one formatter for shortcuts the kit shows: the canonical `Mod+Z`, `Shift+Mod+G`, `Alt+Shift+P` become the modifier names in the app's language through `t` (FormPath's rows: German Strg and Umschalt, Italian Maiusc, French Ctrl and Shift), joined by `+`, and on macOS the symbols in Apple's order with no separator (⌥⇧⌘D). The rail's tooltips and flyout keys, Edit Toolbar, Swap Fill and Stroke and the drawing-mode button use it; the drawing-mode tooltip's template takes the key as a placeholder now. The kit's menu rows still hand the canonical `keys` to the app, which draws its own menus; `keyLabel` is exported for them. The "(Ctrl+Z)" undo tooltip M3 mentions is not the kit's: no kit file writes it (FormMorpheus's paint view has "Undo (Ctrl or Cmd+Z, two-finger tap)").

### panels/kit.ts, kit.css

- 2026-12-19 · "グラデーション" wrapped onto two lines in the Swatches panel's kind tabs, since the segments shared the width equally whatever their labels. Segment labels no longer wrap: a segment is at least as wide as its label, and when a row of text segments does not fit, `fitSeg` tightens it (less padding, 10 px type) and then, only if that is not enough, lets each segment give up width with an ellipsis, its full label in its tooltip. It is checked when the row is laid out, resized or relabelled, in the same frame, so nothing flickers. Checked in Chrome with the kit's control in a `.cv-kit` box 266 and 230 px wide in German, Japanese, Russian and Arabic at 1366x768: one line everywhere, Japanese and Russian at 230 px tightened, no ellipsis needed. FormPath's Swatches panel sits outside `.cv-kit` and FormPath's own `.cv-seg` rules style it, so its Japanese tab still wraps there; that is FormPath's stylesheet to change.

### panels/layers.ts, panels/color.ts, stage.ts

- 2026-12-19 · The Layers panel's row names, its search and its rename field use `rowLabel`: a name the person gave or a text object's own words as they are, a kind label ("Rectangle", "Compound Path", "Clip Group") through `t`; pressing Enter on an unchanged label no longer stores it as a name. The rows relabel on a language change. The Swatches panel shows `[None]` and `[Registration]` and the kinds in its tooltips in the app's language. The Stage's artboard names and smart-guide labels are anchored at their left edge in either direction, as they are measured.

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
