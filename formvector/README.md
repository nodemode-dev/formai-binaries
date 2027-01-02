# formvector

`@formai/vector`, the vector library FormPath and FormMorpheus share: the document engine, the drawing and editing tools, their cursors and icons, their option descriptors and their strings in 29 languages. It is FormPath's own engine and tools, moved here so every Form app with vector drawing uses the same code, the same tool names, icons and settings, and the same behaviour. Unlike the other sets in this repository it is TypeScript source, not a program; it is published the same way, as a release archive each app downloads and checks against a SHA-256 record it carries.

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
| `engine/` | the document model, geometry, path operations, paint, rendering to a 2D canvas, hit testing, history; FormPath's `frontend/src/engine/`, plus an optional `ext` record on nodes and on the document, the node-kind registry (`kinds.ts`), stable point ids (`point-ids.ts`), `docSvg` (`svg.ts`) and the host seams |
| `tools/` | every FormPath tool, registered on import, and what several of them share: `live-stroke.ts`, `snap-ends.ts` and `loop.ts` (see Drawing aids) |
| `tools/registry.ts` | `registerTool`, `Tool`, `ToolContext`, `OptionSpec` (the option bar descriptors), the kinds each tool acts on, and the panel registry; FormPath's `extensions/registry.ts` plus the kinds |
| `tools/acts.ts` | the kinds each of FormPath's tools acts on, by tool id |
| `tools/host.ts` | the two seams an app fills: `typing` (its text editor) and `setFontSource` (its font list) |
| `ui/` | `cursors.ts`, `icons-vector.ts` (the tool icons as currentColor SVG), `platform.ts` |
| `ui/kit/` | the DOM UI both apps build their vector UI from: the tool rail, the option bar, the Stage, the text editor, the panels, the dialogs and the Layers panel, with `kit.css` (see UI kit) |
| `ui/kit/embed.ts` | `openVectorEditor`, the whole editor in one call, with `embed.css` (see A whole editor in one call) |
| `io/` | reading and writing SVG, FormPath's own: `readSvg`, `importSvg`, `exportSvg` |
| `i18n/` | `keys.json` and `locales/<lang>.json`: the strings of `engine/`, `tools/` and `ui/` in FormPath's 25 languages and in Greek (`el`), Serbian Latin (`sr-Latn`), Arabic (`ar`) and Hindi (`hi`), English being the key; `own.json` and `hand/<lang>.json` hold the rows translated here, `composed.json` the tool names the registry composes, `ignore.json` the literals that are not interface text; `text.ts` is the run-time formatter |
| `extras/` | features ported from FormMorpheus, registered like the other tools |
| `motion/` | the timeline's maths, on its own: easing, keyed values, the playback clock and the timeline's scale (see Motion and effects) |
| `fx/` | the effects, on their own: the registry, 21 effects with their pixel maths and GPU passes, and the pixel filters under them (see Motion and effects) |
| `pack.py` | packs the archive from a commit and writes the record, `SHA256SUMS` and the release notes |
| `strings.py` | copies the strings' rows from a FormPath and a FormMorpheus checkout and the hand tables, and checks the extras' tables (`--check` compares and fails on any gap) |
| `records/formvector-<version>.json` | the record of each version |
| `HASHOUT_LOG.md` | why things are the way they are |
| `CHANGELOG.md` | what each version changed |

## Kinds

Each tool says which kinds of object it acts on, so an app can dim a tool that cannot act on the selection, say why, and offer a conversion. `ActKind` is a node kind (`layer`, `group`, `path`, `compound`, `stroke`, `text`, `image`, `symbol`, `blend`, `envelope`, `mesh`, `repeat`) or one of `shape` (a path with a live shape), `canvas` (the tool makes new objects and needs no selection) and `view` (it acts on the view only). Since 0.2.0 a brush stroke can be a node kind of its own, `stroke`, when the host opts in (see Extras); a path's outline stroke is still an appearance item of the path. `canConvertToPath(n)` and `convertToPath(n, doc)` give the one-click conversion for a node whose kind a tool does not take, and `extras.convertToStrokes(engine)` goes the other way.

```ts
import { actsOf, canAct, toolsActingOn } from '@formai/vector';
actsOf('scissors');                    // ['path']
canAct('scissors', engine.selected()); // false for a text object
```

A tool may carry its own `acts`; FormPath's tools take theirs from `tools/acts.ts`.

A tool may also carry `continues(ctx, p)`: true when a press at `p` goes on with work that is there (a path being drawn, text under the pointer) and starts no new mark. A host that makes something new for each mark, as FormMorpheus makes a drawing on an empty frame, asks it before it passes the press on:

```ts
if (!getTool(engine.tool)?.continues?.(ctx, p)) addDrawing();
```

And it may carry `grips(ctx, p)`: true when a press at `p` takes a handle of the tool's own. The Stage asks it before it lets a ruler guide in the same place have the press.

## Drawing aids

- **The line as it will be.** The Pencil, the Paintbrush and the Blob Brush draw the finished line on the overlay while the pointer moves (`tools/live-stroke.ts`), with a ring of its width at the pointer.
- **Snap** (Off, Low, Medium, High; `tools/snap-ends.ts`): one setting for the Vector Brush, Pencil, Paintbrush, Eraser and Stroke Eraser, Low at first, and one of its own for the Blob Brush, Off at first. A small box shows the line end, path point or nearest line within 6, 12 or 20 screen pixels, and the line starts or ends there.
- **Freehand selection** (`tools/loop.ts`): **Select by** Rectangle or Freehand in the option bar of Selection and Direct Selection. A loop picks what lies wholly inside it; Include Intersection also picks what it touches. `engine.selectWhere(test, mode, deep)` picks by a test of the host's own.

## Node kinds

`registerNodeKind(module)` adds a kind of node. The engine renders, hit-tests, bounds, clips and outlines a node of that kind as the path `module.asPath(n, doc)` returns, transforms it with `module.transform(n, m)`, warps it with `mapPoints`, labels it with `label`, and lets Direct Selection edit `editPath(n)` and write it back with `withEditPath(n, d)`. `drawn(n, guides)` can hide a node or draw it faint, `migrate(n, doc)` turns an older node into this kind when a document opens (`migrateDoc`, run by `addProject` and `replaceDocument`), and `toPath(n, doc)` is its Convert to Path.

The library registers one kind, `stroke` (in `extras/vbrush/node.ts`): `StrokeNode { kind: 'stroke'; pts; size; thin?; taper?; closed?; bstyle?; guide?; ids? }`, a centre line of samples `[x, y, pressure, ...]` with a size, a thinning, tapers and a brush style. Its fill item is the line's colour. A `guide` stroke is a gap line: it is not drawn, exported or printed, it is drawn at 35% when `RenderContext.guides` is set, and the Fill tool treats it as an edge. When the host opts in to the stroke kind, a 0.1.0 path that carries its centre line in `ext['formvector.vbrush']` opens as a stroke; otherwise it stays that path.

A module may also give `render(n, doc)`, a node (a group, say) drawn and exported in place of `asPath`. `registerLowering((n, doc) => node | null)` does the same for a node of a built-in kind (it returns null for a node it leaves alone, and gives back a function that removes it): a path with a line style, or a 0.1.0 brush path with a stamp of several colors, is drawn and exported as the group it lowers to, and stays the same editable path.

Exporters that do not know a kind call `lowerDoc(doc, { guides? })` first: every node of a registered kind, and every node a lowering takes, becomes what it draws as, and guides are left out. `docSvg(doc, { width, height, viewBox?, precision?, guides?, background? })` writes the vector art of a document as SVG (layers, groups, clip groups, paths, compounds, strokes, live blends, envelopes and repeats, symbols and data-URL images; solid, gradient and pattern paints; caps, joins, dashes, alignment and width profiles; opacity and blend) and its text as FormPath's SVG export writes it (point and area text as `<text>` with a `<tspan>` per run and line, vertical text and text on a path glyph by glyph, with FormPath's text-on-path hint), so FormPath's SVG import reads it back as text. Raster effects are the host's.

`convertToPath(n, doc)` gives what the node draws as: a brush stroke's whole outline with its holes, a styled stroke's brush outline or stamps, or a group of paths for a stamp of several colors.

## Seams for hosts

| Seam | What it does |
| --- | --- |
| `engine.replaceDocument(doc, { selection?, keepAnchors? })` | Puts a document in the current project without a history step, for a host that keeps its own undo or shows another frame |
| `engine.commitHook(name, before, after, points?)` | Called on every commit (`edit` and `commitDrag`) before the document is kept; the document it returns is kept and pushed; `points` is the commit's point map when `pointIds` is on |
| event `commit: { name, doc, merge, points? }` | After each push; `merge` is true when the push merged into the step before; `points` as above |
| `pointCorrespondence(before, after)` | The point map of any two documents, for a host that edits outside `edit` (see Point correspondence) |
| `engine.asTool(fn)`, `lockedChange(before, after)` | `fn` runs as a tool: an edit or drag in it that changes a hidden or locked layer or object is refused, with one notice. Every registered tool's handlers and option callbacks run this way; `editsAsTool(options)` (in `tools/registry`) wraps a panel's |
| `registerClipboardExt({ key, collect, merge })` | Copy and paste carry a part of `doc.ext` the copied nodes use: `collect(doc, nodes)` when copying, with the nodes and the art they use (masks, symbols, patterns, brushes, graph designs), `merge(doc, data)` into the target when pasting. The extras register the custom styles this way |
| `engine.createOutlines(provider, ids?)` | Turns type into paths. `provider(text)` gives the outlines in document points, as one path or, so that type in several colors keeps them, as runs `{ d, style }` of characters painted alike (what `textOutlineRuns` gives); null when the font is missing |
| `setCanvasFactory((w, h) => canvas)` | Where the engine, tools and extras get every canvas; the default makes an `OffscreenCanvas` and throws where there is none. No `document` call is left in them |
| `engine.pointIds`, `keepPointIds(before, after)` | Stable ids on path anchors (`Anchor.id`) and stroke samples (`StrokeNode.ids`): carried by index when the count is the same, by position otherwise, fresh and unique per node for new points |
| `LayerNode.clipBelow` | A layer that draws only where the sibling below its run of `clipBelow` layers draws, by alpha; `renderNodes` draws a node list with it |
| `jointOf(anchor)`, `engine.pickedJoint()`, `engine.setJoint(joint)` | How the two handles of a point go together: `'straight'`, `'mirrored'`, `'detached'` or `'asymmetric'`. `pickedJoint` is `''` where the picked points differ and null with none picked. Kept on the anchor as `smooth` and `mirror` (`engine/joints.ts`) |
| `anchorUi` in `tools/util.ts` | The size of points and handles on the canvas in screen pixels, `node` and `handle`, and `scale`, which multiplies both and the reach of a press |
| `penFor(matrix)`, `RenderContext.pen`, `HitOpts.pen`, `engine.pen` | Lines that are as wide all round where the document is shown stretched or slanted: `penFor` (`engine/pen.ts`) takes the matrix from the document to what is seen (null when it is even), the render context and the hit test take the pen. `engine.pen` has it for the view given to `setShown`, and the kit's Stage uses that. `penBounds(doc, node, pen)` is the box of what is then painted |
| `engine.clipStyle`, `clipUnder` | `'top'` (the default) is Illustrator's clipping mask: the top object clips, and Make strips its paint. `'under'` is Rive's: Make Clipping Mask and the Layers panel's button set `clipUnder`, the bottom object clips the ones above it, its fill draws under them and its stroke over them, and it keeps its paint. The Inside drawing mode makes a clip group of the same kind; with `'top'` it keeps the shape's fill under the new art and its stroke over it. `clipIndexOf(node)` and `clipParts(node)` find the clipper of either kind |
| `engine.newDocument(w, h, options)` | `NewDocOptions`: `title`, `units`, `colorMode`, `artboards`, and `background` (the color of every artboard, transparent when left out), `bleed` in points and `rasterPpi` |
| `setDirectFalloff(on, radius)` | Shows Direct Selection's Falloff field and turns it on; off by default |
| `vectorLanguage(code)` | Maps `zh-CN`, `zh-SG`, `zh-TW`, `zh-HK`, `pt`, `no`, `sr` and `sr-Latn-RS` to the tables' codes; `vectorStrings` and `extraStrings` accept them |
| `useVectorLanguage(code, more?)`, `setVectorText(code, table)` | The language of the strings the library makes at run time (see Strings) |

### Point correspondence

With `engine.pointIds = true`, every path anchor and stroke sample has an id, and every commit carries a `PointMap` that says where points came from and went:

```ts
interface PointRef { node: string; id: string; w: number }        // an old or new point and its weight
interface PointMap {
  added: Array<{ node: string; id: string; from: PointRef[] }>;   // new points, from old points (weights sum to 1)
  dropped: Array<{ node: string; id: string; to: PointRef[] }>;   // old points gone, to the new points that replaced them
}
engine.commitHook = (name, before, after, points) => keyed(after, points);
engine.on('commit', ({ points }) => { /* the same map, after the push */ });
```

- An id kept in the same node is not listed; its keys stay on it.
- An added point's key is the weighted sum of its `from` points' keys: Add Anchor at a midpoint gives two refs at 0.5; a piece of a split or a weld gives one ref at 1 (the same position under a new id); Smooth, Simplify and Convert give the nearest old segment. `from` is empty only for new art.
- A dropped point's `to` says where its key can go: Delete Anchor gives its two new neighbours; a resample gives the nearest new segment. `to` is empty only when its whole node was deleted with nothing near.
- `node` is the node the point is in after (added) or was in before (dropped); a split piece or a converted stroke can be a new node.
- Magnet moves points and adds none, so its map is empty. Covered: Scissors, Knife, Join, Path Eraser, Smooth, Simplify, Add and Delete Anchor Point, Add Anchor Points, the Eraser and Stroke Eraser, Smooth Lines, Weld, Split, Merge, Convert to Path and Convert to Stroke, and any other edit, since the map is computed from the two documents at commit.

## Extras

`extras/` holds features ported from FormMorpheus 0.91.0, registered like the other tools. Call `registerExtras(icons)` once at boot with the app's icon record; `@formai/vector` exports it, and the rest of `extras/index.ts` as `extras`. Without options it registers the 0.1.0 set (Vector Brush, Magnet, Linked Palette) and, since 0.3.4, the Style Palette that holds the custom styles the Linked Palette used to, which `EXTRA_TOOLS` and `EXTRA_PANELS` list; `registerExtras(icons, { set: 'all' })` registers every extra below (`ALL_EXTRA_TOOLS`, `ALL_EXTRA_PANELS`), and may be called after the plain call.

The stroke kind is opt-in, so a host whose save, export or reopen code knows only 0.1.0's nodes loses nothing:

```ts
registerExtras(icons, { set: 'all', strokeKind: true }); // FormMorpheus
registerExtras(icons);                                   // FormPath: 0.1.0's set and 0.1.0's nodes
```

Without `strokeKind: true` (or `setStrokeKind(true)`), the Vector Brush draws what 0.1.0 drew, a `path` whose outline is the stroke and whose `ext['formvector.vbrush']` holds the centre line; Direct Selection edits that outline; a 0.1.0 document opens unchanged; and every stroke action (Magnet, Brush Strokes, Stroke Eraser, Fill, Snap) reads and writes that path. With it, the Vector Brush draws `stroke` nodes and a 0.1.0 brush path opens as one. `brushIn(n)` gives either form as a `StrokeNode` view and `brushOut(s, doc, like)` writes one back in the form of `like`, so code of the host's own handles both. `strokeMode.node` says which is on.

- **Vector Brush** (`vectorBrush`, Shift+F): a brush stroke that stays a stroke. Its width follows the pen (or the mouse's speed), the ends taper, Smooth or Rope steadies the line, and a line that ends where it began closes. Moves, scales and turns made by any tool change its centre line. With the stroke kind on, each stroke is a `stroke` node and Direct Selection edits the centre line's points and the segments between them, not the outline. Snap, shared with the Pencil, the Paintbrush and the erasers (see Drawing aids), starts and ends it on another line. Brush Style lists the document's own styles, then the ones kept in My Styles, then every built-in brush and stamp style; the first stroke with one the document does not have adds it there. New Style makes one, from a built-in kind or from the selected artwork, and keeps it in My Styles (`extras/styles/mine.ts`, on this computer). Convert to Path, or Draw as Paths, gives the same smooth outline FormMorpheus gives.
- **Blob Brush** (`blob`, Shift+B; `tools/blob.ts`): a line drawn with the Vector Brush's options that becomes a painted shape at once, one with the shapes of its color it touches. Its settings are its own: at first one width, no steadying, and Auto Close and Auto Fill off. Both tools are a `LineBrush` (`extras/vbrush/tool.ts`): what differs is where the settings are kept and what becomes of the finished line.
- **Stroke Eraser** (`strokeEraser`, Shift+Z): cuts brush strokes and fills while the pointer drags; Erase is Cut Everything, Cut Lines, Cut Fills, Cut Picked or Whole Lines. The Eraser erases the same way, with a library drag (`beginDrag`, `dragTo`, `commitDrag`), so a host writes one step at release.
- **Magnet** (`magnet`, Shift+K): every point inside the circle follows the drag by (1-(d/r)^2)^3, most at the centre and none at the edge, with its handles. On a brush stroke it pulls the samples. No points are added, so a sparse path shows corners where it bends. [ and ], Alt-drag or the Radius field change the radius, which is kept between sessions.
- **Fill Tool** (`areaFill`, Shift+Y): a click fills the closed area under it, bounded by brush strokes, stroked paths and shapes of the Blob Brush together. The fill ends on the path each line runs along, so the line covers its edge at any size. Breaks of No, Small, Medium or Large gaps are closed, as large as they look on the screen when the view is zoomed out; Shift-drag fills every closed area in a lasso. A click on a filled shape recolors it. A path that runs all round the area takes the fill as its own; otherwise the fill is a path behind the lines.
- **A line and its fill** (`extras/fill/shapes.ts`): a fill whose edge runs along one line of its layer or group belongs to that line. The Selection tool picks the two together, a color goes to the right one, and a double-click on a fill picks all the lines around it. It is told from where they lie, so nothing is stored but a mark on the fill (`ext['formvector.area']`), and copies and older documents pair up too.
- **Close Gap Tool** (`closeGap`, Shift+U): a drag across an opening joins the two nearest line ends, of brush strokes and of open paths with a stroke, with a gap line (a `guide` stroke), so the Fill tool can close the area.
- **Brush Strokes** (panel `brush-strokes`, Alt+Mod+K): Smooth Lines, Thicker, Thinner, Weld (two open strokes into one), Split (at the point picked with Direct Selection), Merge (a fill and its strokes into one shape), Convert to Path and Convert to Stroke.
- **Linked Palette** (panel `linked-palette`, Alt+Mod+L): a color group of global swatches used as a palette. Palette from Selection links the selection's colors to new entries; editing an entry repaints everything linked to it; Delete Entry asks whether linked objects keep their color or move to another entry.
- **Style Palette** (panel `styles`, Alt+Mod+Y): custom styles (brush profiles, stamps along a stroke, generated tiles), kept in the document under `doc.ext['formvector.styles']` and shown as thumbnails; a click on a kind under New Style makes a style and gives it to the selection, and editing one redraws every stroke and fill linked to it. Stamp styles have the settings of Moho's Stroke Brushes (Size variation and Variation scale, Spacing, Follow the line, Scatter, Angle jitter and drift, Hue and Brightness drift, Pressure sets opacity, Merge overlaps, One shape per stamp, Random order) and cover a fill with stamps (`applyFillStyle`, `ext['formvector.fillStyle']`). Line boil moves the stamps every few frames in a host that calls `enableLineBoil()` and, before it draws a frame, `setBoilFrame(frame)`. A host with a timeline can also draw with styles kept on its keys: `setDrawStyles(list)` before it draws and `setDrawStyles(null)` after; styles in the list win over the document's by id, and the panels keep showing the document's. In place of a list it takes a function `(id, object, use) => style`, for keys that belong to single objects.
- **Line styles and colored stamps** (with the stroke kind on, as FormMorpheus has them): a brush or stamp style applied to a plain path or compound draws on the path's own line, kept in `ext['formvector.lineStyle']`; the path stays an editable path and its fill is kept. Stamp from Selection keeps each selected shape's color (`BrushStyle.parts`, `StampPart { d, color? }`), and a stamp of several parts draws each part in its own color on strokes and on lines. `lineStyleOf`, `isLineStyle`, `styledLine` and `partsFromSelection` are exported. Without the stroke kind, Apply Custom Style works as in 0.1.0 and stamps are one shape in the line's color.
- Strings: `extras/i18n/locales/<lang>.json` in all 29 languages, loaded with `extraStrings(code)`.

## Motion and effects

`motion/` and `fx/` import nothing from the engine, the tools or paper, and touch no DOM, so an app that draws no vectors (video, audio, compositing, photo editing, avatars) can import them alone. FormMorpheus runs on them since 1.0.5.

| Import | What it gives |
| --- | --- |
| `@formai/vector/motion/easing` | `Ease`, `EASES` (ids and English labels), `easeCurve(ease)`, `spanValue`, `bezierSeg` for free Bezier handles |
| `@formai/vector/motion/keys` | `evalChannel(keys, frame)`: the value of a keyed channel at any frame; `MotionKey` is what it needs of a key, an app's key may carry more. With a `KeyLoop` on a key the keys before it repeat; `loopAt` says which frame plays |
| `@formai/vector/motion/clock` | `playSpan(duration, loop, view)` for the frames that play, and `playStep(state, elapsed, span, mode)` for loop, ping-pong and one-shot; the app owns the timer |
| `@formai/vector/motion/timescale` | `fitScale`, `scaleFloor`, `zoomScroll`, `framesInView`, `markStep`: zoom, scroll and numbering for a grid of frames or a sequencer |
| `@formai/vector/motion` | all four |
| `@formai/vector/fx` | registers every effect and exports the registry |
| `@formai/vector/fx/<name>` | one effect, registered on import |
| `@formai/vector/fx/registry` | `registerEffect`, `effectOf`, `allEffects`, `activeFx`, `channelsOf(effect)` for lanes and cards, and `onEffect(fn)`, called for every effect there is and every one added later |
| `@formai/vector/fx/pixel-filters` | blur, sharpen, noise, color and lens blur on RGBA pixels |

An effect works on finished pixels, so the same one runs on a vector picture and on a painted one. Its labels are English keys: the app translates them, as FormMorpheus does in its own tables.

## Strings

The tables hold every string of the engine, tools, extras and kit in all 29 languages, with no English fallback: FormPath's rows first for its 25 languages, the hand tables (`i18n/hand/<lang>.json`) for Greek, Serbian (Latin), Arabic and Hindi, then FormMorpheus's rows, then the rows translated here (`i18n/own.json`). Tool names the registry composes (`Symbol Shifter Tool`, `Bar Graph Tool`) have rows too (`i18n/composed.json`). `strings.py --check` fails on any key with no row in any language, on a row whose placeholders differ from its key's, and on a missing plural row, for the core and the extras' tables alike. Arabic text carries no direction marks; the host sets the direction.

Strings the library makes at run time go through `i18n/text.ts`, exported from the root:

```ts
await useVectorLanguage('de', hostTable);   // core and extras tables for de, the host's own rows over them
vt('Pencil Tool');                          // a plain string
vf('Add Symbol {name}', { name });          // a template; its key is 'Add Symbol {0}', and a row may move the placeholders
vn(count, '{n} swatch', '{n} swatches');    // a count, in the form Intl.PluralRules picks
vtx('Add Symbol Star');                     // a composed English string (a history step name), translated by its template
onVectorText((code) => relabel());          // after a table change
```

A template's key is the template with its named placeholders numbered in order of first appearance, FormPath's own harvester rule, so FormPath's rows apply. `vn` reads the row of the `one` template for the category `one` and of the `other` template otherwise; a language with more categories (Russian, Ukrainian, Polish: few and many; Czech and Serbian: few; Arabic: zero, two, few and many) has rows under `<other key>#few` and so on. With no table set, every call gives the English, as 0.2.0 did. Default names (`Layer 2`, `Artboard 3`, `Brush 4`, `<name> copy`) are made in the current language; history step names stay English, since hosts compare them.

## UI kit

`ui/kit/` (`@formai/vector/ui/kit`, also `kit` on the root) is the one DOM layer FormPath and FormMorpheus build their vector UI from, so the rail, the bars, the panels and the dialogs are written once. It started from FormMorpheus 0.92.0's copies of FormPath's UI, with everything either app had that the other lacked:

| Part | What it is |
| --- | --- |
| `Rail`, `RailDock` | the tool rail: groups with fly-outs, families separated, one column or two (the chevron, kept under the app's `toolColumns` key), the menus' more-below fade and pill while slots remain below, Fill and Stroke, Color, Gradient and None, the drawing mode, Edit Toolbar; floating as a panel and docked back by a drop on its spot, a double-click or its pin |
| `OptionsBar` | the option bar of the tool in use, with its scroll edges and, when the tool cannot act on the drawing, the reason and a Convert button |
| `Stage` | without a host view, FormPath's canvas (its own viewport, turn, pasteboard and artboards, wheel and pinch); with a `KitStageHost`, an overlay on the host's view under any affine matrix (FormMorpheus's blocks) |
| `TextEditor` | the type tools' editor |
| panels | Color, Swatches, Gradient, Swatch Libraries (with ASE in and out and User Defined), Brushes, Brush Libraries (with My Brushes, User Defined and, through the host's `BrushFiles`, brush files), Pattern Options, the registered panels (Linked Palette, Style Palette, Brush Strokes, each with its hint), Layers (FormMorpheus's Objects) with FormPath's right-click menu |
| dialogs | the form dialog and live preview, Color Picker, Width Point Edit, Graph Data, Graph Type, Column, Marker and Design, Define Grid and its presets, New Brush, Brush Options and New Style with a picture of the result, the transform and corner dialogs behind `toolHost.run` (`hostToolCommands`) |
| `PropertiesPanel` | Properties; `PropertiesHost.sections` adds an app's own parts under the Quick Actions, each with a title, an element and a `sync()` that says whether it is shown for the selection |
| `pickFromWindow()` | a promise of the color the person clicks next, anywhere in the window, or null on Escape; nothing under the pointer gets the click. `sampleThrough(element)` marks an overlay whose pixels are not art |

The app gives the kit what is its own through one `KitHost`, once at boot:

```ts
import { installKit } from '@formai/vector/ui/kit';
installKit({
  prefix: 'formpath.',                          // every localStorage key the kit keeps
  icon: (name, size) => markup,                 // '' for a name the app has not; the kit draws its own grip and pin
  t, tf, onLanguage,                            // optional: the library's vt, vf and onVectorText otherwise
  overlayRoot: () => document.getElementById('overlay-root')!,
  dialog: (title, width) => new Dialog(title, width),   // the app's dialog shell
  menu: (items, x, y) => showMenu(items, x, y), // items: '-', { id, label, keys?, enabled?, checked?, run }, { label, items }
  enhanceSelect, notify, save,                  // the app's dropdown, toasts and file saving
  commands: { cut, copy, paste, 'move-dialog': moveDialog },  // run ahead of the kit's own by id
  fonts, canvas, tokens, hooks,                 // optional
});
```

No file of the kit imports anything outside the library. `kit.css` is in the archive: load it before the app's own stylesheets and put `cv-kit` on the element that holds the kit's UI. Its rules are scoped with `:where(.cv-kit)`, so they add no specificity, and read `--kit-*` tokens with the design tokens both apps share as the fallback; z-index comes only from the app's scale (`--kit-z-raised`, `--kit-z-menu`, `--kit-z-window` and the rest). The rail's own buttons carry `data-kit`, not `data-cmd`, so an app that runs every `data-cmd` click as a command does not run them twice.

## A whole editor in one call

`openVectorEditor(host, options)` builds a complete editing surface in an element of the app: the tool rail, the option bar, the canvas with rulers, the panels (Properties, Color, Swatches, Stroke, Gradient, Brushes and the registered ones), Layers, undo and redo, Cancel and Done. An app that is not a vector editor itself mounts it in a dialog or a workspace.

```ts
import { openVectorEditor, type VectorEditor } from '@formai/vector';
import '@formai/vector/ui/kit/embed.css';          // brings kit.css with it

let editor: VectorEditor | null = openVectorEditor(host, {
  svg: picture.svg,                                 // or doc: picture.doc, which wins; neither gives an empty artboard
  width: 400, height: 300, unit: 'px',              // px, pt, mm, cm, in or pc
  language: 'de',
  onDone: ({ svg, doc }) => { replacePicture(svg, doc); close(); },
  onCancel: () => close(),
});
function close(): void { editor?.destroy(); editor = null; dialog.close(); }
```

- **Size.** The editor fills `host`: give it a width and a height (at least about 720 by 480). `width` and `height` are the empty artboard's size, and an SVG's that names neither a size nor a view box; otherwise the SVG's own size is kept, and comes back with the same view box.
- **Done and Cancel** only call back. The app calls `destroy()` in both cases. Undo inside the editor is the editor's own; the app makes one undo step from `onDone`.
- **What comes back.** `svg` is the active artboard as an SVG with its pictures inside, live text, gradients, patterns, masks, clips, blurs and shadows; effects SVG has no way to say are drawn as pictures. `doc` is the document itself with its pictures inside as data addresses, plain JSON: keep it and pass it back as `doc` to go on with live shapes, layers and effects exactly as they were.
- **Reading an SVG** (`readSvg(text)`, also exported, with `importSvg` and `exportSvg`; they are FormPath's, in `io/`). Paths, basic shapes, groups, `use` and symbols, text with styled spans and text on a path, linear and radial gradients, patterns, clip paths, masks, markers, class and inline styles, blend modes, embedded pictures, and blur, shadow and glow filters. An SVG FormPath wrote with its editing data opens as the document it was. Left out, and named in `editor.leftOut` and the status line: other filters, pictures the file only links to, text on the right side of a path. Left out without a word: scripts, animation, `foreignObject`, and CSS selectors other than a single class. Text that is not an SVG throws, so call it inside a `try`.
- **Look.** Every color, radius and space comes from `--kit-*`, else from the design tokens the Form apps share (`--surface-1`, `--accent-color` and the rest), read where `host` sits; a page with neither gets a dark set. Flyouts, menus and dialogs lie in the browser's top layer, so a host dialog with a transform or its own stacking does not clip them.
- **Keys** pressed in the editor, or anywhere with nothing focused after a press in it, stay in it: the app's handlers on the document and below do not see them. A handler the app put on the window in the capture phase before the editor opened runs first; let it return early while `document.querySelector('.fv-embed')` finds an element. Escape never leaves the editor, so an app's dialog does not close by it.
- **Nothing stays** after `destroy()`: listeners, observers, canvases, pictures and the kit's host are put back as they were. One editor can be open at a time; a second call throws.
- More options: `icon(name, size)` for the app's own icons, `fonts` (a `FontSource`) for its font list, `notify` for its toasts, `storagePrefix` for what is kept in localStorage. `editor.engine` is the live `Engine`; the interface is built at once, or after the language's table has loaded.

## How an app uses it

1. Carry a copy of the record (`frontend/formvector.json` in FormPath). The app reads `version`, `asset` and `sha256`.
2. A setup script downloads
   `https://github.com/nodemode-dev/formai-binaries/releases/download/formvector-<version>/formvector-<version>.tar`,
   checks its SHA-256 against the record, and unpacks the contents of the one top folder `formvector-<version>/` to `frontend/vendor/formvector/`, which git ignores. If the hash differs, nothing is installed and the script says so.
3. `FORMVECTOR_ARCHIVE=/path/to/formvector-<version>.tar` makes the script use that file instead of the download, for a version not yet published. It is still checked against the record's hash.
4. The app's npm `preinstall` or `prebuild` and its CI run the script.
5. TypeScript and Vite resolve `@formai/vector` to `frontend/vendor/formvector/index.ts` and `@formai/vector/*` to the files under it, through a path alias.
6. The app installs `paper` 0.12.18 itself; the engine imports `paper/dist/paper-core`.
7. At boot the app calls `setFontSource({ families, stylesOf, aliasesOf })` with its own font functions (or passes `fonts` to `installKit`), and its text editor sets `typing.editor` on the `typing` object it imports from the library.
8. An app that uses the kit calls `installKit(host)` before building any kit part and loads `vendor/formvector/ui/kit/kit.css` before its own styles.

```ts
import { Engine, toolList, setFontSource, typing, VECTOR_ICONS, vectorStrings } from '@formai/vector';
import { getTool } from '@formai/vector/tools/registry';
import { geomBounds } from '@formai/vector/engine/bounds';
```

## Checks

```
cd formvector && npm ci && npx tsc --noEmit -p tsconfig.json
python3 formvector/pack.py --check
python3 formvector/strings.py --formpath path/to/formpath --formmorpheus path/to/formmorpheus --check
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
