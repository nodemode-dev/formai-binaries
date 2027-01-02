# HASHOUT_LOG · formvector

Living context log for `formvector/`. In-code comments stay near zero; the reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Read this before editing. Newest entry first within each file.

## Org-navi-map

```text
formvector/
├── index.ts              the public entry, FORMVECTOR_VERSION
├── package.json          @formai/vector, version, paper 0.12.18, TypeScript 7.0.2 for the typecheck
├── tsconfig.json         strict, bundler resolution, the library and extras only
├── engine/               FormPath's document engine
├── tools/                FormPath's tools, registry.ts, acts.ts, host.ts; blob.ts, the Blob Brush; live-stroke.ts, snap-ends.ts and loop.ts, which several tools share
├── ui/                   cursors.ts, icons-vector.ts, platform.ts
├── ui/kit/               the UI kit both apps use; its own HASHOUT_LOG.md
├── i18n/                 keys.json, locales/<lang>.json (29), own.json, hand/<lang>.json, composed.json, ignore.json, index.ts, text.ts
├── extras/               features ported from FormMorpheus (agent X's folder)
├── motion/               easing, keyed values, the playback clock, the timeline's scale; stands alone
├── io/                   reading and writing SVG, FormPath's own
├── fx/                   the effect registry, the effects, their pixel filters; stands alone
├── pack.py               the archive, the record, SHA256SUMS, release notes
├── strings.py            the strings' rows from a FormPath and a FormMorpheus checkout and the hand tables; --check fails on any gap
├── records/              formvector-<version>.json
├── LICENSE, THIRD-PARTY-NOTICES.txt, README.md, HASHOUT_LOG.md
```

## Table of contents

- the library as a whole · a loop belongs to a key; motion and fx stand alone; where it comes from
- engine/intertwine.ts · a new Interlace weaves; the Smooth tool's missed corners; a lock deselects
- io/svg.ts · FormPath's SVG in and out; a gradient that mirrors or repeats on import
- tools/registry.ts · a tool's own handles go ahead of a ruler guide; a press that goes on with work; every tool edits through the hidden or locked check; acts, kinds and panels
- tools/live-stroke.ts · the line as it will be, while it is drawn
- tools/snap-ends.ts · one Snap for every drawing tool, and the box that shows the place
- tools/loop.ts · Freehand selection
- tools/acts.ts · the Eraser cuts brush strokes; the stroke kind in the tools' acts; the kinds of FormPath's tools
- tools/host.ts · the app seams
- tools/paint.ts · the Eyedropper on a picture; the Gradient tool on a stroke, a group and a linked swatch
- tools/freehand.ts · the Pencil starts where it is pressed
- tools/blob.ts · the Blob Brush is a Vector Brush line that becomes a shape
- tools/select.ts · a line is picked with its fill; Direct Selection on a stroke's centre line; the Falloff a host turns on
- tools/pivot.ts · the turning point is a place in the drawing's own box
- engine/geometry.ts · a fitted curve never leaves the line it follows
- engine/starter-brushes.ts · the brushes a new document starts with, apart from the brush code
- engine/ops/swatch-links.ts · every use of a swatch, and what is left when it goes
- engine/width-outline.ts · a line with width points keeps its caps and corners
- engine/effects.ts · the warp styles' names written out
- engine/filters.ts · an effect looks the same at every zoom
- engine/kinds.ts · Convert to Path may give a group; render and lowerings; the node-kind registry
- engine/types.ts · the stroke node, point ids, clip below, the commit event; ext on nodes and on the document
- engine/doc.ts · copies stay linked among each other
- engine/index.ts · a turn is made in what is seen; type in several colors keeps them as outlines; default names that are free; copy follows everything the art needs; the clipboard carries what extras keep in the document; the point map on every commit, and the hidden or locked check; the seams for animating hosts
- engine/history.ts · edits that merge say what they belong to
- engine/kernel.ts · Simplify fits the curve, not the anchors
- engine/ops/objects.ts · Draw Inside; Clean Up removes only what nothing rests on
- engine/transform.ts · a grid repeat moves as one picture
- engine/point-map.ts · kept neighbours only when they were neighbours; which old points each new point comes from
- engine/guard.ts · what counts as a change to hidden or locked art
- engine/canvas.ts · the canvas from a host seam
- engine/point-ids.ts · ids that survive edits
- engine/joints.ts · how a point's two handles go together; the size of points and handles
- engine/own-paint.ts · a group's own fill and stroke: which one a control changes, and what it runs along
- engine/pen.ts · a line as wide all round in a stretched view
- engine/render.ts · a gradient mesh drawn pixel by pixel; radial aspect, dithered strokes and patterns that follow their swatches; clipping masks the Rive way; layers clipped to the one below, guides
- engine/svg.ts · text in docSvg; docSvg
- i18n · lists in the language's own form; swatch kinds, default names and the kit's own lowercase words; the canvas readouts; strings at run time, templates and plural forms; every language complete, checked; names the registry composes; Greek, Serbian (Latin), Arabic and Hindi; language aliases, the Falloff row; rows copied from FormPath
- pack.py · a reproducible archive from a commit
- fx · the Mirror effect reaches past the picture
- ui/kit · one UI layer for both apps (details in ui/kit/HASHOUT_LOG.md)

## the library as a whole

### motion/keys.ts · a loop belongs to a key
- refers-to: motion/keys.ts :: KeyLoop, loopStart, loopAt, looped, evalChannel
- kind: feature (asked for by a FormMorpheus tester, with Moho as the reference)
- logged: v0.6.0 · 2026-12-25

The loop is on the key that ends the stretch, not on the channel: it moves, is copied and is deleted with that key, a later key ends it, and one channel can hold several. `back` is Moho's relative start, `from` its absolute one, and neither means the first key.

- The key's own frame shows the key, and the first pass begins on the frame after it. So a stretch whose ends match has no doubled frame, and one whose ends differ jumps between two frames and never eases across the jump.
- The value is worked out from the frame alone, so scrubbing to any frame costs the same as playing to it.
- `span > 0` is asked that way round so a broken number in a file ends the loop instead of recursing for ever.

### motion, fx · modules that stand alone
- refers-to: motion/**, fx/**
- kind: rationale
- logged: v0.4.0 · 2026-12-22

A FormMorpheus tester asked for the timeline, easing and effects as core libraries the whole suite can use. They live in this package, not in a second one, so there is one release, one record and one pin for an app to follow. To keep them usable without vectors, neither folder may import from `engine/`, `tools/`, `ui/` or `extras/`, and `index.ts` does not export them: an app imports `@formai/vector/motion` or `@formai/vector/fx`, and paper never loads. The code is FormMorpheus's at 1.0.5, moved, not rewritten; its unit tests run against it there. `registerEffect` used to add the keyframe lane itself; that is the app's now, through `onEffect`. Motion blur stayed in FormMorpheus, because it draws the block several times and so needs the app's renderer. Labels are English keys the app translates, so `strings.py` does not harvest these folders.

### ui/kit · one UI layer for both apps
- refers-to: ui/kit/**, index.ts :: kit
- kind: rationale
- logged: v0.3.0 · 2026-12-19

FormMorpheus 0.92.0 carried copies of FormPath's rail, bars, panels and dialogs in its own tree, and two copies drift. 0.3.0 moves them into the library once, from FormMorpheus's versions with what FormPath had and FormMorpheus had dropped, behind one `KitHost`. The kit is DOM code, so it lives under `ui/` beside the cursors and icons, not in the engine, which stays free of the DOM. The reasons file by file are in `ui/kit/HASHOUT_LOG.md`; pack.py leaves every HASHOUT_LOG.md out of the archive and packs `kit.css` with the rest of `ui/`.

### formvector · where it comes from
- refers-to: engine/**, tools/*.ts, ui/cursors.ts, ui/icons-vector.ts, ui/platform.ts
- kind: rationale
- logged: v0.1.0 · 2026-12-19

The base is FormPath's code at 0.73.0 (origin/main 253f505): `frontend/src/engine/` whole, `frontend/src/tools/`, `extensions/registry.ts` (now `tools/registry.ts`), `ui/cursors.ts` and `ui/icons-vector.ts`. The owner's decision is one vector library for FormPath and FormMorpheus, kept here so every Form app takes it the way it takes its binaries. It was extracted, not redesigned: FormPath must behave the same after it switches. The tools changed only in their imports: `../extensions/registry` is `./registry`, `../ui/dom` is `../ui/platform` (the `isMac` line, the only thing the select tool took from it), and `../ui/text-editor` and `../io/fonts` are `./host`. The text editor is a DOM class bound to FormPath's stage, and `io/fonts.ts` loads HarfBuzz and calls the engine service, so both stay in the app. The engine still makes a canvas with `document.createElement` where `OffscreenCanvas` is missing, as in FormPath; that fallback was kept so behaviour stays the same. `CUT.md` in the sprint folder has the dependency graph.

## engine/intertwine.ts

### engine/intertwine.ts :: weaveZones · a new Interlace weaves
- refers-to: engine/index.ts :: makeIntertwine; engine/ops/paths.ts :: smoothRegion; engine/index.ts :: setObjectProps
- kind: rationale
- logged: unreleased · 2026-12-25

FormPath's seventh audit: Make Interlace changed nothing one could see until an overlap was clicked. The zones now start as a weave: the crossings are found once, each member lists its own in order (along its line when it is only a line, along the longer side of its area when it is filled), and from a first crossing with the upper object on top every next one along a member turns. Two objects that overlap once keep their order, since one crossing has nothing to alternate with. Overlaps of three or more are left as stacked. Past 60 members or 400 crossings the zones start empty, as before.

The Smooth tool skipped some corners for good. An anchor at the start of a path was the first point of its run, so a closed shape's first and last corners were never smoothed, and a brush that covered two separate stretches at once did nothing. Runs are now taken one by one and round the end of a closed path, and a fitted stretch joins a smooth neighbor in its direction, which left small kinks before. A drag that smooths nothing no longer makes a history step.

Locking an object in the Layers panel deselects it and what is in it, as locking a layer and Object > Lock did already.

## io/svg.ts

### io/svg.ts, svg-refs.ts, svg-text.ts, svg-filter.ts, native.ts · FormPath's SVG in and out
- refers-to: io/svg.ts :: readSvg, importSvg, exportSvg, SvgOptions; engine/index.ts :: Engine.attach, Engine.detach
- kind: rationale
- logged: unreleased · 2026-12-25

`openVectorEditor` takes an SVG and gives one back, so FormPath's reader and writer came here from `frontend/src/io/` at v0.78.0. They had three ties to the app: text outlines from its font files, its project manifest, and its lowering, which is `lowerDoc`. The first two are now options (`outlineText`, `manifest`); a manifest inside an SVG is still read (`native.ts`). FormPath keeps its own copies until it takes these, with `outlineText: (n) => outlineText(n, swapped)` and `manifest: (p) => serialize(p).manifest`. `readSvg` is the import without a promise, since nothing in it waits. New: a picture the file only links to is named in `leftOut`, where it was dropped in silence, and `sized` writes 210mm for a document in millimeters.

An `Engine` takes the traced-picture and 3D-model callbacks in its constructor, which left the app's own engine deaf once an embedded one had been made. `attach` gives them back, and `detach` lets go of the last one.

### io/svg.ts · a gradient that mirrors or repeats on import
- refers-to: io/svg.ts :: spreadOver, readSvg gradPaint
- kind: rationale
- logged: unreleased · 2026-12-26

A gradient here holds its end colors, as SVG's `pad` does, so `spreadMethod` reflect and repeat came in as flat ends. `spreadOver` writes the turns out as ordinary stops, as far as the object's box reaches and at most 256 turns, so nothing else has to know about them and they stay editable. A shape stretched afterwards does not get more turns, and a wide stroke past the box holds the last color.

## tools/registry.ts

### tools/registry.ts · a tool's own handles go ahead of a ruler guide
- refers-to: tools/registry.ts :: Tool.grips; tools/select.ts :: selection and direct grips; ui/kit/stage.ts :: guideUnder
- kind: fix (formpath issue 64)
- logged: v0.10.0 · 2027-01-02

The Stage gave a press on a guide to the guide only where there was no object, so a guide over art could not be moved. Turning that round would have taken the scale handles and points that lie on a guide, which is where snapping puts them. Only the tool knows its handles, so it says so itself. The turn zones outside the corners are left out: they are wide, and a guide through one could not be taken.

### tools/registry.ts · a press that goes on with work
- refers-to: tools/registry.ts :: Tool.continues; tools/pen.ts, tools/type.ts, tools/dimension.ts, tools/shaper.ts, tools/paint.ts, tools/freehand.ts :: continues
- kind: rationale
- logged: v0.5.0 · 2026-12-24

FormMorpheus makes a new drawing when a mark is begun on a frame that has none of its own, and it must do so before the tool sees the press. Only the tool knows whether a press begins a mark or goes on with one, so a tool may answer that: the Pen and Curvature for a path being drawn (the Pen also for the end, a segment or a point of a picked path), the Pencil for the end of a selected open path, the type tools for text or a path under the pointer, Dimension for every press but the last, the Shaper for a Shaper Group, the Symbol Sprayer while the document has no symbol. Without the method every press counts as a new mark. FormPath does not call it.

### tools/registry.ts · every tool edits through the hidden or locked check
- refers-to: tools/registry.ts :: registerTool, scoped, scopedOptions, editsAsTool; engine/index.ts :: Engine.asTool; tools/symbolism.ts :: the repeat timer; tools/view.ts :: contentsOf; extras/strokes/panel.ts :: strokeActionsPanel
- kind: rationale
- logged: v0.3.0 · 2026-12-19

`registerTool` keeps a copy of the tool whose `down`, `move`, `up`, `dblclick`, `keydown`, `activate` and `deactivate`, and the `set` and `run` of its option descriptors, run inside `engine.asTool`, so every tool, the extras' and a host's own included, is covered by the engine's check without code of its own. The Symbolism tools' repeat timer runs outside a handler, so it calls `asTool` itself; the Brush Strokes panel wraps its options with `editsAsTool`. The Artboard tool moved the art on an artboard even when it sat on a locked or hidden layer (it skipped only objects locked themselves), which the check would have refused as a whole; it now leaves that art where it is, as Illustrator does. Audited in Chrome by dragging every registered tool over a selected path and stroke on a layer locked, then hidden, after selection, with and without the check: without it, Pen, Curvature, Line, Arc, Spiral, both grids, Rectangle, Rounded Rectangle, Ellipse, Polygon, Star, Flare, Pencil, Shaper, Paintbrush, Blob Brush, Vector Brush, the nine graph tools and the Artboard tool changed the locked layer, and on the hidden layer also Direct Selection, Rotate, Reflect, Scale, Shear, Warp, Twirl, Pucker, Bloat, Scallop, Crystallize, Wrinkle, Magnet, Gradient, Shape Crafter and Fill Regions, and the Fill tool on the locked one; with it, none did. Selection, Group Selection, Free Transform, Reshape, Width, Eraser, Stroke Eraser, Mesh and Perspective Selection already skipped such art. Smooth, Path Eraser, Join, Scissors, Knife and Add and Delete Anchor made no edit with that gesture even on an unlocked layer; the same wrapping covers them.

### tools/registry.ts · acts, kinds and panels
- refers-to: tools/registry.ts :: ActKind, Tool.acts, actsOf, kindsOf, canAct, toolsActingOn, PanelModule, registerPanel, panelList, getPanel
- kind: rationale
- logged: v0.1.0 · 2026-12-19

A user could not tell which tool works on which kind of drawing; the library now says it, so an app can dim a tool, explain it, and offer a conversion. `ActKind` is FormPath's own `NodeKind` plus `shape` (a path with a live shape), `canvas` (makes new objects, so it is never dimmed) and `view` (acts on the view). `kindsOf` gives a live-shape path both `path` and `shape`. `Tool.acts` is optional so FormPath's tool modules keep their bytes: their kinds sit in `tools/acts.ts`, and a tool's own `acts` wins. The panel registry is for extras that are panels rather than tools (agent X's linked palettes); the app renders `options(engine)` with its option bar renderer.

## tools/live-stroke.ts

### tools/live-stroke.ts · the line as it will be, while it is drawn
- refers-to: tools/live-stroke.ts :: liveFit, drawLive, drawLiveBlob, brushSpan, sizeRing, endLive; tools/freehand.ts :: startLine, growLine, lineShape, extended, pencilNode, brushNode, lineOverlay; engine/geometry.ts :: fitCurve; engine/types.ts :: StrokeItem.brushSeed; engine/brushes.ts
- kind: rationale (a tester's wish, with Tahoma2D as the reference)
- logged: v0.5.0 · 2026-12-24

The Pencil and the Paintbrush showed a thin line until release. The overlay now draws the finished node itself, with the document's own `renderNode`, and release adds the node made by the same function, so nothing jumps.

- `liveFit` fits a long line in runs of 96 points that share their tangent where they meet, so a new point costs the same however long the line is. That is why `fitCurve` takes the directions at its two ends.
- A brush too slow for every frame is drawn as often as there is time for; its newest part is a plain line of the same width until then.
- A bristle brush placed its hairs by the length of the line, so they shimmered while it grew. `brushSeed` keeps them; a stroke without it draws as before.
- A line that goes on from a selected open path is shown in the picture itself (`beginDrag`, `dragTo` once a frame), because the path's fill and its place among the others must hold.
- `lineShape` moves only the end point, and its handle, onto the snapped place. Fitting to the snapped point would bend the whole last curve.
- Fixed on the way: a closed line lost its last handle, so a drawn circle came out dented beside its start.
- A very short line inside the closing distance is still closed on release, but the preview shows it closed only once it has been away from its start.

## tools/snap-ends.ts

### tools/snap-ends.ts · one Snap for every drawing tool, and the box that shows the place
- refers-to: tools/snap-ends.ts :: drawSnap, snapOption, snapReach, geoOf, geosOf, nearestEnd, snapAt, snapLineEnd, drawSnapMark; extras/vbrush/tool.ts :: release; tools/freehand.ts :: lineEnd, closesOnStart; extras/erase/live.ts :: eraseStart
- kind: rationale (a tester's wish, with Tahoma2D as the reference)
- logged: v0.5.0 · 2026-12-24

One setting (`formvector.drawSnap`) for the Vector Brush, Pencil, Paintbrush, Eraser and Stroke Eraser: Off, or a reach of 6, 12 or 20 screen pixels. It starts at Low, because a box that never shows until a setting is found helps nobody; FormPath gets the same start. The old Snap reach is not carried over: its first value was Off, so a chosen Off cannot be told from an untouched one.

- The nearest line end or path point within reach is taken first, else the nearest place on a line. A brush stroke counts by its centre curve as drawn, not by its outline. Hidden and locked art and guides do not count.
- What an object offers is kept per node and per document in WeakMaps, so an edit reads only the changed object again and a hover costs little.
- `release` in the Vector Brush works out the box and the finished line together, so the line ends where the box was. The pointer picks the place; the steadied tip, which runs behind it, only where the pointer has none. A snapped end keeps its exact coordinates, other points are rounded to 0.01.
- A line is not pulled back onto its own start before it has been away from it.
- The box is 7 px, a dark ring between two light ones on whole screen pixels, the same size at every zoom.
- A key to turn snapping off for one stroke was left out: Shift already draws the Vector Brush's straight line.

## tools/loop.ts

### tools/loop.ts · Freehand selection
- refers-to: tools/loop.ts :: pickOptions, Loop, loopTakes, drawLoop; tools/select.ts :: pickLoop, growLoop, selectAnchorsWhere, setDirectFalloff; engine/index.ts :: Engine.selectWhere, Engine.selectInRect
- kind: rationale (a tester's wish, with Tahoma2D as the reference)
- logged: v0.5.0 · 2026-12-24

One setting (`formvector.select`) for Selection and Direct Selection. Rectangle comes first and keeps its rule: touching is enough and Shift toggles. A loop picks what lies wholly inside it; Include Intersection starts off, as in the tester's video, where the loop round a head crosses the neck and only the head is wanted.

- A brush stroke is inside when its centre line is, as a path with a stroke is, so a thick line near the loop is not lost. With Include Intersection it is touched where its ink is.
- A group, compound path or blend is inside when all its visible parts are; a clip group goes by its clip shape; text and pictures by their own turned frame; text on a path and meshes by their bounds.
- Shift adds and Alt takes away, read at the press or at the release.
- A loop drawn past its own start counts the full turn as well as the line closed from its end, so the overlap leaves no hole.
- `selectInRect` is one line on `selectWhere`, so layers, locks and isolation are walked by the same code for both.
- Direct Selection's loop runs through the Lasso's code. Shift with a second loop on the same path dropped the points picked before, against the Lasso's own hint; that is fixed. Its rectangle still does it.
- `setDirectFalloff` now only switches Falloff on or off. The option bar of Direct Selection is always there, with Select by, and the Falloff row is hidden while off.

## tools/acts.ts

### tools/acts.ts · the Eraser cuts brush strokes
- refers-to: tools/acts.ts :: TOOL_ACTS.eraser; tools/freehand.ts :: leaves, erasable
- kind: rationale
- logged: v0.5.0 · 2026-12-24

The Eraser stands first in its group and answered a drawing of brush strokes with a message that it works on paths, while the eraser that cuts them was behind a held press. It takes `stroke` nodes now, cut by the Stroke Eraser's code (see extras/HASHOUT_LOG.md). With a selection it still erases only what is selected.

### tools/acts.ts · the stroke kind in the tools' acts
- refers-to: tools/acts.ts :: OBJECTS, TOOL_ACTS.direct, TOOL_ACTS.lasso
- kind: rationale
- logged: v0.2.0 · 2026-12-19

`stroke` joined `OBJECTS` (selection, group selection, magic wand, the transform tools, eyedropper, puppet warp, perspective selection: they treat a stroke as a whole object through the kind module's `transform`) and the lists of Direct Selection and the Lasso, which edit its centre line. The anchor tools, pathfinder and the liquify family stay on paths: they rebuild geometry, and a stroke reaches them through Convert to Path. FormPath draws no stroke nodes until it registers the extras on 0.2.0, so its dimming is unchanged.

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

## tools/paint.ts

### tools/paint.ts · the Eyedropper on a picture
- refers-to: tools/paint.ts :: eyedropper up; ui/kit/stage.ts :: ctx.sample
- kind: fix (formpath issue 64)
- logged: v0.10.0 · 2027-01-02

A click copied the appearance of the object under it. A picture and a mesh have none, and a group often has none, so the selection got an empty fill, which looked as if the click did nothing; only a press and drag read the pixels. Such objects have their shown color taken now. Type is left out of the test: its color is in its runs, which the copy reads.

Removed: `if (!h) { const c = ctx.sample?.(p.screen); if (c) e.setActivePaint(solid(rgb(c.r, c.g, c.b))); return; }`

### tools/paint.ts · the Gradient tool on a stroke, a group and a linked swatch
- refers-to: tools/paint.ts :: freeformTarget, gradientObjects, slotGradient, gradientTargets, withGradient; ui/kit/panels/color.ts :: GradientPanel.set
- kind: fix (formpath's seventh audit, gradients on fill and stroke)
- logged: unreleased · 2026-12-26

With the stroke active, a fill that held a freeform gradient still took the press, so a drag added a point to the fill. The freeform points now answer only when the fill is active. A drag over a selected group did nothing, because only the group itself was looked at; it now paints the objects in it, leaving out hidden and locked ones, type and the clip shape.

- Along and Across follow the path, so a dragged line means nothing to them: no bar is shown, and a drag turns the gradient to Within, where it has a direction. A stroke of width 0 gets the width in use, or the gradient would not show.
- A linked gradient swatch gives its own stops when drawn, so stops edited on an object that kept the link changed nothing. Moving the gradient keeps the link; changing its stops, kind or method makes it the object's own.
## tools/freehand.ts

### tools/freehand.ts · the Pencil starts where it is pressed
- refers-to: tools/freehand.ts :: startLine
- kind: fix (a FormMorpheus tester's video)
- logged: v0.6.1 · 2026-12-26

The press went through `ctx.snap` when smart guides were on, so the first point could jump to the edge or the middle of another object, and the pink guides that said so were never cleared: they stood across the canvas for the whole stroke. A freehand line has Snap (its ends on other lines) and the grid; alignment to other objects is for placing things, so the Pencil no longer asks for it. `clearOverlay` at the press takes away guides a hover or an earlier tool left.

## tools/blob.ts

### tools/blob.ts · the Blob Brush is a Vector Brush line that becomes a shape
- refers-to: tools/blob.ts (new) :: blobTool, blobOutline, loopOf, inkOf, addBlob, BLOB; extras/vbrush/tool.ts :: LineBrush, lineBrush, addLineBrush, brushInHand; tools/snap-ends.ts :: drawSnap.blob; tools/freehand.ts :: registerTool(blobTool)
- kind: feature (asked for by a FormMorpheus tester)
- logged: v0.9.0 · 2026-12-29

A tester asked for the Vector Brush's options, Auto Close and Auto Fill first of all, on the Blob Brush. The tool in `freehand.ts` had only a size. It now hands the drawing to the code of the Vector Brush (see `extras/HASHOUT_LOG.md`) and keeps what is its own: the finished line becomes a shape and joins the shapes of its color it touches.

- **It starts as it was:** preset Marker (one width), Steadying off, no taper, Auto Close and Auto Fill off, Snap off. Its size stays in `engine.options.blobSize`, the rest is under `formvector.blobBrush`. Snap has a value of its own because the edges of the shapes being painted over would pull at every line.
- **Every point of the way counts.** A plain line is outlined from the pointer's own points, not from the thinned samples a stroke keeps, so the shape is as exact as before.
- **A closed line is one smooth curve** through its start (`loopOf`), outlined on both sides. From the smoothed samples a ring had 1,600 points, with thinned ones it had corners.
- **The fill** goes under the shape, on the same curve, or into it when both have one color. It is not merged with other shapes: only the line is.
- The strings were left where they are, so the file is in `tools/`, whose rows FormPath and FormMorpheus have.

Removed from `freehand.ts`: `replaceNodeOrRemove`, which `updateNodes` does.

## tools/pivot.ts

### tools/pivot.ts · the turning point is a place in the drawing's own box
- refers-to: tools/pivot.ts :: pivotOf, setPivot, place, PAST; tools/select.ts :: endTransform; tools/transform.ts :: T.o
- kind: fix (a FormMorpheus tester's video)
- logged: v0.6.1 · 2026-12-26

The point was kept as a share of the upright box around the selection. That box changes shape as the drawing turns, so the point wandered with every turn and the next turn went round another place. It is a share of `selectionFrame` now, the box that turns with the drawing.

- A turn moves the frame and the point with it, so nothing has to be done after one. A free transform does not keep shares, so `endTransform` carries a point that was set by the matrix of the drag.
- `PAST` holds the shares per document state. Undo brings back an older document, and with it the point as it was then; without it the point stayed at the share of the newer state.
- The Rotate, Reflect, Scale and Shear tools hold the point of the press (`T.o`) until release: read again during the drag it would come from the box of the half-turned drawing.

## tools/select.ts

### tools/select.ts · Direct Selection on a stroke's centre line; the Falloff a host turns on
- refers-to: tools/select.ts :: pathDataOf, withPath, leafPaths, selectedLeaves, directDown, softMove, FALLOFF, setDirectFalloff
- kind: rationale
- logged: v0.2.0 · 2026-12-19

The tester asked that Direct Selection grab the lines between points, as FormPath's does; on a brush stroke in 0.1.0 it would have grabbed the dense outline. `pathDataOf` and `withPath` now go through `editPath`/`withEditPath`, which are FormPath's own path and path-text cases plus the kind module's: for a stroke, the centre line as a polyline (one anchor per sample, pressure kept by index, or from the nearest sample when the count changes). A click on a stroke's body also tries a segment hit, since a stroke hit is a fill hit, so the line between two samples can be dragged. Paths and type on a path take exactly the old branches.

The Falloff is FormMorpheus's `softMoveAnchors` (smoothstep of 1 - d/r from the nearest moved point). It is off and the tool has no option bar until a host calls `setDirectFalloff(true)`, so FormPath's Direct Selection bar and behaviour are the same.

### tools/select.ts · a line is picked with its fill
- refers-to: tools/select.ts :: down, up, dblclick, pickLoop, pickWhole; engine/shape-parts.ts (new) :: registerShapeParts, wholeShapes, shapePairs, shapesAround
- kind: decision
- logged: v0.6.0 · 2026-12-25

The engine and the tools ask `shape-parts.ts` which objects go together, and `extras/fill/shapes.ts` answers; the reasons are in `extras/HASHOUT_LOG.md`. Without the extras every object stands alone. A click, a marquee and a Freehand loop that start a new selection take whole shapes; Shift adds or takes away both parts on a click, and leaves a marquee as it is, so a part can still be let go.

The double-click looked at the turning point first and stopped there, also when it was where it always is, in the middle of the selection. A double-click in the middle of a group did nothing. It stops there only when the point has been moved.

## engine/starter-brushes.ts

### engine/starter-brushes.ts · the brushes a new document starts with, apart from the brush code
- refers-to: engine/starter-brushes.ts (new) :: defaultBrushes; engine/brushes.ts
- kind: decision
- logged: v0.6.0 · 2026-12-25

`engine.newDocument` gives a document these eight brushes; `newDoc` does not, so FormMorpheus, whose drawings are its own, had none. It takes them from here with ids of its own. They were in `brushes.ts`, which draws brushes and so loads `live.ts` and paper.js; FormMorpheus's movie code, which runs in workers and tests without a canvas, must not load that. The definitions are the same text, moved.

## engine/ops/swatch-links.ts

### engine/ops/swatch-links.ts · every use of a swatch, and what is left when it goes
- refers-to: engine/ops/swatch-links.ts :: mapPaints, unlinked; engine/index.ts :: editSwatch, deleteSwatches, ungroupSwatches
- kind: fix (formpath's seventh audit, swatches)
- logged: unreleased · 2026-12-26

Editing a global swatch wrote the new color into the objects' appearance only, not into type, masks, symbols, pattern tiles or the Fill and Stroke in use, which showed the old color in their fields. Deleting one left its uses with the full color and a tint nothing read, so a 50% tint jumped to 100%. `mapPaints` visits every paint and keeps what did not change as it was, so caches hold; `unlinked` writes the color as it looks into each use before the swatch goes.

## engine/swatch-libraries.ts

### engine/swatch-libraries.ts · Form Patterns
- refers-to: engine/swatch-libraries.ts :: SWATCH_LIBRARIES (id form), formPatterns, hash01
- kind: rationale
- logged: v0.3.3 · 2026-12-20

FormMorpheus 0.90.0 had four generated fills of its own, Checker, Stripes, Dots and Noise (`engine/vector-style-fills.ts`), which left with the old vector engine in 0.92.0. A tester asked for them back under Patterns, beside Dots and Grids and Basic Lines, as Form Patterns. They are pattern swatches now, at 0.90.0's defaults: the style's color (black) as the ground and the second color (white) as the marks. Checker is 16-unit squares (a 32 tile); Stripes are 45° bands half the period wide, drawn as the two diagonal pieces of a 34 tile, 24 across the stripes as before; Dots are 0.90.0's 45° grid (spacing 14, dot 45%) as a brick-by-row tile of 20 by 10 with one dot of radius 3.15; Noise is the same 8 by 8 cells of 4 with 0.90.0's hash and seed 1, each cell white at one of three strengths of 70%. A 0.90.0 fill's own parameters (scale, angle, thickness, seed) are not swatch settings; the pattern's own transform does that now.

## engine/width-outline.ts

### engine/width-outline.ts · a line with width points keeps its caps and corners
- refers-to: engine/width-outline.ts (new) :: widthOutline, side, cap, cornerPoints; engine/effects.ts :: strokeOutline; engine/stroke-gradient.ts :: buildArt `ends`
- kind: fix (a FormMorpheus tester's video)
- logged: v0.9.0 · 2026-12-29

The first width point on a stroke turned its Round caps flat, and choosing Round again did nothing: `strokeOutline` joined two offset polylines and knew neither Cap nor Corner. The outline is now built side by side with the stroke's own look.

- **Caps** are as wide as the line is at that end, so a point near the middle leaves them as they were and one at the end makes the cap larger or smaller. They stand straight across the line, also where its width changes steeply.
- **Corners** are only where the path has one (`cornerPoints`); the steps of a flattened curve are not joined. On the outer side Miter is where the two edges really meet, within the miter limit, Round an arc of the width at the corner, Bevel a straight cut. On the inner side the edges meet when both stretches are long enough, else the edge goes by way of the corner.
- **A bend tighter than the line is wide** made the inner edge run backwards, which showed as a white hole or speck under the nonzero rule. The edge goes by way of the line there.
- A closed line whose first and last width differ gets a step at its start, as the profile says.
- **A gradient on the stroke** is painted in pieces that reached the end of the line only; they reach over the caps now.

Removed from `effects.ts`, no longer used:

```ts
function normalAt(sp: Pt[], i: number, closed: boolean): Pt {
  const n = sp.length, a = sp[(i - 1 + n) % n], b = sp[(i + 1) % n];
  const p = closed || (i > 0 && i < n - 1) ? { x: b.x - a.x, y: b.y - a.y } : i === 0 ? { x: sp[1].x - sp[0].x, y: sp[1].y - sp[0].y } : { x: sp[n - 1].x - sp[n - 2].x, y: sp[n - 1].y - sp[n - 2].y };
  const l = Math.hypot(p.x, p.y) || 1;
  return { x: -p.y / l, y: p.x / l };
}
```

## engine/effects.ts

### engine/effects.ts · the warp styles' names written out
- refers-to: engine/effects.ts :: WARP_LABELS, WARP_STYLES, EFFECTS (warp.*)
- kind: rationale
- logged: v0.3.4 · 2026-12-20

The Warp effects' names were made from their ids at run time (`title('arc_lower')`), so no string harvest saw them and FormPath's Effect menu and Keyboard Shortcuts list showed Arc Lower, Bulge, Fisheye and the rest in English in every language. `WARP_LABELS` holds them as words; an id missing from it still falls back to the title-cased id. Their rows are FormPath's for its 25 languages and the hand tables' for Arabic, Greek, Hindi and Serbian.

## engine/filters.ts

### engine/filters.ts · an effect looks the same at every zoom
- refers-to: engine/filters.ts :: nib, sobel, shade, runFilter, gallery.plastic_wrap
- kind: fix (formpath's seventh audit, Effect Gallery)
- logged: unreleased · 2026-12-26

Every size in an effect is in points, but edges and reliefs were measured one pixel apart. At four times the size a one-point edge is spread over four pixels, so Fresco, Neon Glow, Plastic Wrap, Watercolor, Accented Edges, Glowing Edges and the textures faded as one zoomed in, and an export at high resolution did not look like the gallery's preview. `nib` is one point in pixels, and `sobel` and `shade` measure across it. It is a module variable because a filter runs from start to end in one call, and passing it to some twenty call sites would say nothing more. At the 100% view nothing changes.

## engine/kinds.ts

### engine/kinds.ts · Convert to Path may give a group
- refers-to: engine/kinds.ts :: NodeKindModule.toPath, convertToPath; extras/vbrush/node.ts :: vstrokeToPath
- kind: rationale
- logged: v0.3.0 · 2026-12-19

A stroke whose stamp has parts of several colors draws as a group, and Convert to Path should give what is drawn, so `toPath` and `convertToPath` return any node, not only a path. Neither app called `convertToPath` with the narrower type (checked in both trees), so nothing breaks; a caller that needs a path checks `kind`.

### engine/kinds.ts · render and lowerings
- refers-to: engine/kinds.ts :: NodeKindModule.render, registerLowering, Lowering, lowerOther, hasLowerings, lowerNode, lowerTree, lowerDoc; render.ts :: renderNode
- kind: rationale
- logged: v0.2.0 · 2026-12-19

A style on a path's own line and a stamp of several colors (M1's request 8) draw as more than one path. A kind's optional `render(n, doc)` gives the node drawn and exported in its place (a group, say), and `asPath` stays its geometry for hits, bounds and Convert to Path. `registerLowering` does the same for a node of a built-in kind, so a path with a line style stays a `path` for every tool and only drawing and `lowerDoc` see the group. `renderNode` asks the lowerings at its top, for a node of no registered kind, when any is registered (the extras register theirs on import). Each returns null unless the node carries `ext['formvector.lineStyle']` or a 0.1.0 brush path whose style has colored parts, which only a host with the stroke kind on can make, so every node FormPath has takes the old code.

### engine/kinds.ts · the node-kind registry
- refers-to: engine/kinds.ts :: NodeKindModule, registerNodeKind, nodeKind, lowerNode, lowerDoc, editPath, withEditPath, migrateDoc, convertToPath; bounds.ts :: nodePath, computeGeom; hit.ts :: leafHit, anchorHit; transform.ts :: transformNode; render.ts :: renderNode, clipGeometry; doc.ts :: nodeLabel; symbols.ts :: warp
- kind: rationale
- logged: v0.2.0 · 2026-12-19

0.1.0 declined a kind registry because each app's exporter would not know a new kind and because engine switch sites would change FormPath. 0.2.0 adds it so that a switch site that knows a kind keeps its case unchanged and only the `default` branch asks the registry: no FormPath node reaches the new code. A registered node is drawn, hit, bounded, clipped and outlined as the path `asPath` gives, so the many sites that read `nodePath` (marquee, live paint, pathfinder input) work without a case of their own. `renderNode` replaces the node by its path at the top, so effects, masks, opacity and the layer cache act on it as on a path. Exporters outside the library call `lowerDoc` first; FormPath's `io/` does not, which is why the stroke kind is opt-in (extras/HASHOUT_LOG.md): FormPath on 0.2.0 makes no stroke nodes, and a host that turns the kind on must lower before its own writers. `migrate` runs when a document enters a project, which is how 0.1.0 Vector Brush paths become strokes when the kind is on.

## engine/types.ts

### engine/types.ts · the stroke node, point ids, clip below, the commit event
- refers-to: engine/types.ts :: StrokeGeom, StrokeNode, VNode, Anchor.id, LayerNode.clipBelow, EngineEvents.commit
- kind: rationale
- logged: v0.2.0 · 2026-12-19

`StrokeNode` is in the `VNode` union so containers, history, clipboard and the type checker carry it like any node; its fields are FormMorpheus's stroke fields (M1's request) plus `ids`, one per sample. FormPath's own code still typechecks with the wider union (checked in a scratch copy). `Anchor.id` is optional and FormPath never sets it, so its saved files do not change. `clipBelow` is optional and false by default.

### engine/types.ts · ext on nodes and on the document
- refers-to: engine/types.ts :: NodeBase.ext, Doc.ext
- kind: rationale
- logged: v0.1.0 · 2026-12-19

Agent X asked for a place to keep the extras' data: the Vector Brush's centre line on its node and the custom styles on the document. Both are optional and typed only, so nothing in the engine reads them; nodes are spread when cloned and transformed and history keeps the whole document, so the field survives those. Keys are namespaced (`formvector.<extra>`). X's larger request, a registry for new node kinds, was declined for 0.1.0: export to SVG, PDF and AI lives in each app, outside the library, so a new kind could not be saved there, and adding cases in the engine would change FormPath's behaviour.

## engine/geometry.ts

### engine/geometry.ts · a fitted curve never leaves the line it follows
- refers-to: engine/geometry.ts :: generateBezier, maxError
- kind: fix (a FormMorpheus tester's video: black lines shooting out of the Blob Brush)
- logged: v0.6.1 · 2026-12-26

The least squares fit of a curve to points can give handles of any length when its two equations are nearly the same, on short, nearly straight runs with a sharp end. The points still lay on the curve, so the error was small and the curve was taken; between the points it went out thousands of pixels and back.

- A handle longer than the line that was drawn is never right. Such a fit falls back to a third of the distance, as the code already did for handles that are too short or point backward.
- `maxError` also looks at the curve halfway between two points, and counts what lies further off the straight step than a quarter of its length. That finds a loop between two points that the points do not show.
- Checked on 12000 outlines of jittered strokes: the worst was 11441 px off the line before and is 9 px now. The curves have 3 % more points.

## engine/doc.ts

### engine/doc.ts · copies stay linked among each other
- refers-to: engine/doc.ts :: cloneNodes, cloneNode, relink; engine/index.ts :: Engine.paste; engine/ops/objects.ts :: duplicateNodes; engine/intertwine.ts :: reid; engine/effects.ts :: reid
- kind: fix
- logged: v0.8.0 · 2026-12-25

An Interlace keeps which strand is on top by the strand's id, a Shaper Group the source of a merged region the same way, and a text frame the id of the next one. A copy got new ids and kept the old references, so a copied Interlace lost its weave. Copying now follows the new ids in all three, also between several objects copied together, so two threaded frames copied as a pair are a thread of their own. A frame copied alone still points at the original's next frame, and `reflow` drops that link, as before. The two places that rename art for drawing (the overlays of an Interlace, art mapped on a 3D shape) use the same `relink`, so an Interlace inside another one keeps its weave there.

## engine/index.ts

### engine/index.ts · a turn is made in what is seen
- refers-to: engine/index.ts :: shown, setShown, turned, xfOpts, selectionFrame; engine/transform.ts :: XfOpts.shown; ui/kit/stage.ts :: syncView; tools/pivot.ts :: angleSeen
- kind: fix (a FormMorpheus tester's video: a turn widened the drawing)
- logged: v0.6.1 · 2026-12-26

FormMorpheus shows a document through the block it sits in, and that block may be scaled 24 % across and 55 % down. A turn by 90 degrees in the document is then not a turn on the screen: what was wide comes out wide in the other direction as well, 2.3 times as long. The drawing seemed to grow as it was turned.

- `shown` is the part of the host's matrix that is not a turn, with area 1: `R * shown` is the host's own. A turn is made there and brought back (`turned`), so the sides keep the lengths they have on the screen. The host's own turn does not matter to it, and leaving it out keeps the angle of the box the same in a turned block.
- `null` when the host scales evenly and in FormPath, where nothing changes: every path through the code is then the old one.
- The angle of the box around an object (`bbox`) is measured in the same space, and `selectionFrame` gives `to` and `from`, the box's axes both ways. Handles, the pivot, Free Transform and distortions use them instead of a plain turn by the angle.
- What it cannot do: an outline's pen is stretched by the block itself, so a turned line keeps the block's thick and thin directions.

### engine/index.ts · type in several colors keeps them as outlines
- refers-to: engine/index.ts :: Engine.createOutlines, Engine.outlined, OutlineRun; engine/effects.ts :: threeDFaces
- kind: fix
- logged: v0.8.0 · 2026-12-25

Create Outlines painted every letter with the first character's fill and stroke, because the host's `provider` gave one path for the whole text. A provider may now give runs, as `textOutlineRuns` does: the outlines of consecutive characters painted alike, each with its style. One run gives the compound path it always gave; more give a group of compound paths, which carries the name, opacity, blending and effects of the text. Outlines have always stretched a gradient over the whole text, so its line is fixed before the text is split. A provider that gives one path works as before. 3D effects on type had the same fault and now take the runs too.

### engine/doc.ts · default names that are free
- refers-to: engine/doc.ts :: freeName; engine/index.ts :: Engine.addArtboard, Engine.layerName, Engine.addGraphDesign, Engine.captureDataSet, Engine.enterPatternEdit; engine/variables.ts :: variablesFromRows; tools/view.ts (the Artboard tool's copy); extras/palette/panel.ts, extras/styles/panel.ts; ui/kit/style-dialog.ts; ui/kit/panels/stroke.ts, graph-dialogs.ts, brushes.ts, perspective-grid.ts
- kind: fix
- logged: v0.8.0 · 2026-12-25

Default names took their number from the count, so after a delete the next object got a name that was there already: two artboards called "Artboard 3", of which Export for Screens kept one file, and the same for a second copy made with the Artboard tool. A new Linked Palette with a taken name joined the old one, and a width profile or a perspective grid preset saved under the name on offer replaced the one that had it. `freeName` counts on until the name is free. Names a person types are left as they are, repeated or not.

### engine/clipboard.ts · copy follows everything the art needs
- refers-to: engine/clipboard.ts :: docUses, DocUses; engine/index.ts :: Engine.copy, Engine.paste, ClipboardData.designs; extras/styles/clipboard.ts :: used
- kind: fix
- logged: v0.8.0 · 2026-12-25

`copy` looked at the copied nodes and their children only. A symbol came without the pictures and brushes inside it, an opacity mask without the picture in its art, type without its pattern, a 3D object without its map art symbol or the textures of single surfaces, a graph without its column designs. The new document drew them empty, and FormPath's engine would not save it, because it named pictures it did not hold. `docUses` works through a list that grows: the art of every mask, symbol, pattern, brush and design it meets joins the list once, so a symbol that holds itself ends too. Extras get the whole list, so a custom style used only inside a symbol travels, and so does a stamp style on a fill, which was never collected.

### engine/index.ts · the clipboard carries what extras keep in the document
- refers-to: engine/index.ts :: Engine.copy, Engine.paste, ClipboardData.ext; engine/clipboard.ts :: registerClipboardExt, collectClipboardExt, mergeClipboardExt; extras/styles/clipboard.ts
- kind: rationale
- logged: v0.3.0 · 2026-12-19

P2 found that a stroke with a custom style, or a path with a line style, pasted into another document kept its style id but drew unstyled: `copy` carried the symbols, swatches, patterns and brushes the nodes use, but not `doc.ext['formvector.styles']`, which the engine does not know. The engine now asks every registered `ClipboardExt` for its part when copying (kept in `ClipboardData.ext` under its key) and lets each merge its part into the target when pasting, in the same edit, so undo takes it back with the paste. The extras register one for the style store: the styles the copied nodes use, by brush style, line style or tile pattern, added to the target by id when it lacks them, as swatches are. Checked in Chrome: a calligraphic stroke copied from one document and pasted into a new one keeps its style.

### engine/index.ts · the point map on every commit, and the hidden or locked check
- refers-to: engine/index.ts :: Engine.kept, Engine.committed, Engine.commitHook, Engine.asTool, Engine.inTool, Engine.refused, Engine.edit, Engine.dragTo; point-map.ts :: pointCorrespondence; guard.ts :: lockedChange; types.ts :: EngineEvents.commit.points
- kind: rationale
- logged: v0.3.0 · 2026-12-19

FormMorpheus keys points by id, and an edit that adds, drops or resamples points (split, simplify, smooth, weld, erase, Add or Delete Anchor, Convert) left new ids with no key and old keys with no point. `kept` already sees the document before and after every commit, so it is the one place to compute the map: with `pointIds` on it runs `pointCorrespondence` after the ids are carried, passes it to `commitHook` as a fourth argument and keeps it for the `commit` event, which `committed` emits. No tool reports anything itself, so a tool added later is covered too. With `pointIds` off nothing is computed and the event is as in 0.2.0.

Tools edited hidden and locked art: Pencil and Pen drew into a locked or hidden active layer, the transform and liquify tools moved a selection on a layer locked or hidden after it was selected, and so on (the list is in the tools/registry.ts entry). Each tool filtering its own targets had already missed these, so the check is in the engine: while `asTool` runs (the registry wraps every tool's handlers), `edit` and `dragTo` refuse a change that touches a hidden or locked layer or object (`lockedChange`), with one notice per 1.5 s. A refused drag leaves the document as it was, so there is nothing to undo. Menus, panels and dialogs are not wrapped: unlocking, showing and deleting a locked layer from the Layers panel still work, as in Illustrator.

### engine/index.ts · the seams for animating hosts
- refers-to: engine/index.ts :: Engine.replaceDocument, Engine.commitHook, Engine.pointIds, Engine.kept, Engine.edit, Engine.commitDrag, Engine.addProject; history.ts :: History.merged
- kind: rationale
- logged: v0.2.0 · 2026-12-19

FormMorpheus keeps one library document per drawing and frame, and its own undo. `replaceDocument` swaps the document in with no history step. `edit` and `commitDrag` are the only places that push history, so both call `kept`, which applies point ids and then `commitHook`; a hook that throws is reported as an error notice and the unhooked document is kept, so a host bug cannot lose an edit. Live drag frames (`dragTo`) are not hooked: the host sees the gesture once, at its commit. The `commit` event follows the push with `History.merged`, which `push` now records, so a host can fold a gesture's merged steps into one of its own. With no hook, ids off and no listener, both paths do what 0.1.0 did.

## engine/history.ts

### engine/history.ts · edits that merge say what they belong to
- refers-to: engine/history.ts :: History.push, HistoryState.key; engine/index.ts :: Engine.edit (mergeKey), Engine.setTextSpans; tools/paint.ts :: setMeshPoint; extras/styles/panel.ts :: paramSpecs; extras/palette/panel.ts :: options
- kind: fix
- logged: v0.8.0 · 2026-12-25

A step merged into the one before when both had the same name. Typing is always "Typing", so words typed in one text and then in another were one step, and one Undo took back both. An edit that merges can now name what it belongs to (`mergeKey`), and it merges only into a step with the same key: the text for typing, the point for a gradient mesh, the style and setting for the Style Palette, the entry for the Linked Palette. Without a key an edit merges by name as before, and so does everything inside one gesture, so a slider drag stays one step.

## engine/kernel.ts

### engine/kernel.ts · Simplify fits the curve, not the anchors
- refers-to: engine/kernel.ts :: simplifyWith, simplifyPath, trail, turnsAt, fitLoop, simplifyKeepingCorners; engine/ops/paths.ts :: pathOperation (simplify)
- kind: fix
- logged: v0.8.0 · 2026-12-25

Simplify gave the anchors to paper's `simplify`, which reads their positions and not their handles. An arc of two anchors became a straight line, and a rectangle, four points with nothing between them, a blob a fifth larger on every side. The fit now goes through points along the drawn line (`trail`) with the library's own `fitCurve`, so at those points the result is no further from the line than the precision allows (between them, a jittery line went up to 2.2 times as far in 5 of 3,200 random runs); the slider means what it meant (the tolerance is the square of the distance, as paper has it).

- With no Angle Threshold, sharp corners are kept. A corner turns by more than 41 degrees, at the anchor and also seen from twice the tolerance away, so the steps of a traced edge and the jitter of a drawn line are not corners. Regular polygons turn by 45, 40 or 36 degrees and so on, none of them near 41, where rounding would keep some corners and lose others.
- A run between corners is replaced only when it gets fewer anchors. A path that gets none fewer stays as it is, with its live shape, and the history gets no step.
- A closed line without a corner has one tangent where it meets itself. paper's fit of a closed line drops its first and last curve, which is why a noisy circle lost its shape. Outline Stroke, Offset Path and Expand used that fit too: the outline of a circle with a 10 pt radius was half a point off, and that of a very small one vanished. They use `fitLoop` now. `threeUp` splits a curve where a fit leaves a closed line with fewer than three anchors, since Pathfinder and others drop such a line.

## engine/ops/objects.ts

### engine/ops/objects.ts · Draw Inside
- refers-to: engine/ops/objects.ts :: drawInside, addInside, clipsInside; engine/index.ts :: Engine.addNodes, Engine.insideTarget, Engine.insideOf; engine/bounds.ts :: visualBounds
- kind: fix
- logged: v0.8.0 · 2026-12-25

The third drawing mode computed a clip group and threw it away, so what was drawn landed beside the selected shape. New art now goes into a clip group in the shape's place, in the same undo step.

- The shape must look as it did. Make Clipping Mask strips the paint of the top object, so here the shape is split: its fill lies at the bottom of the group, the shape itself clips on top and draws its stroke (every exporter draws a clip shape's stroke), and the group takes its opacity, blending, mask and effects. Compared in Chrome: no pixel of the shape changes. A shape with a distorting or 3D effect or a custom style is drawn as one piece, so it stays whole and the clip group lies over it, cut to the outline as the effect draws it now.
- With `clipStyle` `'under'` the shape is the bottom object of the clip group, as Make Clipping Mask does it there, attributes and all.
- `insideOf` remembers the group, so everything drawn until the mode changes goes into it, although each new object is selected and could be a target itself. A selected clip group, or its clip shape, is drawn into as it is. A line picked together with the fill inside it (0.6.0) counts as one shape: the art goes into the fill, under the line, and with Keep Selected off the fill alone stays selected. A shape that stays whole and stays selected goes on filling the clip group beside it, so later art lies over earlier art.
- A line, a guide, or a part of a live object (its weave, blend or graph refers to its children by id) has no inside; with one of them selected, or with nothing or several objects, the mode draws as Normal does.
- Area or path type made from the selected shape takes the shape's place, so the text editor deselects the shape first; drawn into it, the type would be left as the clip shape when the shape goes.
- `visualBounds` of a clip group with the shape on top left out the shape's stroke, so a layer made for opacity or an effect cut off its outer half.

### engine/ops/objects.ts · Clean Up removes only what nothing rests on
- refers-to: engine/ops/objects.ts :: cleanDoc; engine/ops/paths.ts :: pathOperation (clean_up)
- kind: fix
- logged: v0.8.0 · 2026-12-25

The operation behind Clean Up was a stub that gave the document back and reported success, and `cleanDoc` was called by nobody. As it was, it would have done harm: a clip shape has no paint, so every clipping mask would have lost it. It now leaves clip shapes, the parts of live objects (blends, repeats, graphs and the like), art painted by its group, guides, shapes with an effect or a text wrap, the empty frames of a text thread, objects that a variable or an export asset names (a bound text is empty while a data set with a blank value shows) and hidden or locked art; a fill that is only switched off counts as paint. It works among the ids it is given, so an agent that names three objects gets those three looked at. With nothing to remove, `pathOp` returns false and the history gets no step; the app says so in its own words.

## engine/transform.ts

### engine/transform.ts · a grid repeat moves as one picture
- refers-to: engine/transform.ts :: xfGrid, transformNode (repeat); engine/live.ts :: gridCell, repeatInstances; engine/types.ts :: RepeatSpec (grid, xf)
- kind: fix
- logged: v0.8.0 · 2026-12-25

A grid repeat lays its copies out from the first one, to the right and down, and only the first one was transformed. So the gaps kept their size when the block was scaled, and after a rotation or a reflection the copies still ran right and down from a first copy that had gone elsewhere. The gaps now scale along the grid's own columns and rows, and what is left of the matrix (a turn, a mirror, a shear) stays in the spec as `xf`. The other way, moving the turned copies back into the old box, would have kept the place and not the rotation. A grid without `xf`, so every document made before, draws as it did, and a grid turned back to straight loses the field again. An older version ignores `xf` and draws the grid straight.

The gaps are worked out from the pitch, since the cell of a picture, a symbol or type counts as 1 pt wide (`quickBounds` has no document to measure them with); that is an old choice that saved documents depend on. A radial repeat of less than a full circle now turns its arc over when it is mirrored. Radial and mirror repeats still have no exact form for a scale that is not uniform.

## engine/point-map.ts

### engine/point-map.ts · kept neighbours only when they were neighbours
- refers-to: engine/point-map.ts :: between, adjacent, Slot, pointCorrespondence (oldSlots)
- kind: rationale
- logged: v0.3.1 · 2026-12-19

M3 found that Smooth Lines on a piece the Stroke Eraser had cut gave a sample near the piece's start the sources "first sample 0.91, last sample 0.09", far from where the sample is, and a host replaying keys interpolated it there. Smooth Lines resamples the stroke and keeps only the two end samples' ids (they keep their positions), so the nearest kept neighbours along the new ring were the first and last samples, and `between` interpolated across the whole piece. It was not a closed-ring wrap. `between` now takes its two kept neighbours only when they are next to each other on an old ring (`adjacent`), so the new points between them come from that one old segment, as with Add Anchor; otherwise the point is projected onto the nearest old segment, whose two ends are its real neighbours. Checked in Chrome on FormPath 0.75.0 with this tree: a Vector Brush stroke erased, split, and split then welded, then Smooth Lines; the 0.3.0 map put the replayed point up to 114, 130 and 147 pt from the new sample, this one 2.7, 3.2 and 3.2 pt, which is the distance Smooth Lines moved the samples (each replayed point is on the nearest old segment, the least any choice of sources could give). Pencil paths erased, split with Scissors, and joined, densified with Add Anchor Points, then Simplify and Smooth: Simplify only drops points and Smooth keeps every id, so no added point there. Simplify and Smooth (Object > Path) leave stroke nodes unchanged.

### engine/point-map.ts · which old points each new point comes from
- refers-to: engine/point-map.ts :: pointCorrespondence, PointMap, PointRef, AddedPoint, DroppedPoint, exact, between, project
- kind: rationale
- logged: v0.3.0 · 2026-12-19

Ids kept in the same node need no entry: the host's keys stay on them. Only changed path and stroke nodes are read. A new id is placed by, in order: an old point at the same position in this node or a nearby changed one (weight 1, which covers Scissors, Weld, Split and Join, whose pieces keep the old positions under new ids); else the nearest kept neighbours before and after it in the new ring, weighted by length along the new ring (Add Anchor gives 0.5/0.5 at a midpoint); else its projection onto the old polyline of the source (Smooth, Simplify, Convert, a resample that kept no id). A dropped id is projected onto the new rings of the same node, or of new nodes near it, so its key can fold into the points that replaced it. A node is "near" when the boxes meet within 5% of their size, so an unrelated object edited in the same step is not taken as a source. Anchors are matched on their positions only; handles are left out, which keeps the map the same for paths and for stroke samples. Checked in Chrome on Add Anchor, Delete Anchor, Scissors, Add Anchor Points, Simplify, Smooth, Smooth Lines, Weld, Split, Stroke Eraser, Magnet and Convert to Path and to Stroke: no added point without a source, no dropped point without a target.

## engine/guard.ts

### engine/guard.ts · what counts as a change to hidden or locked art
- refers-to: engine/guard.ts :: lockedChange, changed
- kind: rationale
- logged: v0.3.0 · 2026-12-19

The documents are immutable, so the walk compares by identity and goes down only where a node changed: an unchanged layer costs one comparison, which is cheap enough for every `dragTo`. A change is refused when it replaces, removes or adds inside a node that is hidden or locked before or after, or removes or adds a hidden or locked child. Ancestors count through the walk, so an object in a locked layer is covered without being locked itself.

## engine/canvas.ts

### engine/canvas.ts · the canvas from a host seam
- refers-to: engine/canvas.ts :: setCanvasFactory, makeCanvas, context2d; render.ts :: canvas2d; text.ts :: mctx; hit.ts :: ctx; tools/paint.ts :: ctxHit; extras/fill/fill.ts :: surface
- kind: rationale
- logged: v0.3.0 · 2026-12-19

The engine made its own canvases with `OffscreenCanvas` or, without it, `document.createElement`, and the Shape Crafter's hit test always made a DOM canvas. Every one now comes from `makeCanvas`, which calls the factory a host sets with `setCanvasFactory`; the default is `OffscreenCanvas`, which every browser both apps support has, and it throws a clear error where there is none. No DOM call is left in `engine/`, `tools/` or `extras/`, so the library runs in a worker. The Shape Crafter's hit canvas is now an `OffscreenCanvas` too, whose `isPointInPath` gives the same answers.

## engine/point-ids.ts

### engine/point-ids.ts · ids that survive edits
- refers-to: engine/point-ids.ts :: keepPointIds, carry; geometry.ts :: transformAnchor
- kind: rationale
- logged: v0.2.0 · 2026-12-19

Keys on points need ids that survive edits, but dozens of path ops build anchors anew. Rather than touch each, the ids are carried after the fact: for each changed node, same point count means ids by index (moves, the Magnet, Direct Selection), a different count means ids by equal position (an added or deleted point leaves the others where they were), then new points get fresh ids and duplicates in a node are renamed. `transformAnchor` copies `id` because it builds a fresh anchor. Compound children are handled as the paths they are.

## engine/joints.ts

### engine/joints.ts · how a point's two handles go together
- refers-to: engine/joints.ts (new) :: jointOf, pulled, withJoint, patchJoints, sharedJoint; engine/types.ts :: Anchor.mirror; engine/index.ts :: jointTargets, pickedJoint, setJoint; tools/joints.ts (new) :: jointOptions; tools/select.ts :: directMove, turnJoint; tools/pen.ts
- kind: feature (a FormMorpheus tester's request, after Rive)
- logged: v0.7.0 · 2026-12-27

A joint is read from the point, not stored as a name: no handles is Straight, `smooth: false` or handles out of line is Detached, in line is Asymmetric, and in line with `mirror` and equal lengths is Mirrored. So a document from before has joints already, each one what a drag of its handles did until now, and a file edited by an older version, which moves one handle of a mirrored pair and leaves `mirror`, reads Asymmetric and not wrong.

- A point the Pen pulls out reads Asymmetric although its handles are equal at first: a later drag of one never changed the length of the other, and that is kept for FormPath.
- `transformAnchor`, `reversePath` and the live corners copied `smooth` only when true, so a detached point whose handles happened to lie in line became smooth when its object was moved. They copy false too.
- Missing handles reach a third of the way to the next point. For Detached they lie on the straight sides, so the shape stays as it is until one is pulled.
- A stroke has no handles of its own (its points are samples), so the row is not shown for it.

### tools/util.ts · the size of points and handles
- refers-to: tools/util.ts :: anchorUi, nodeTol, nodeSize, handleRound; ui/kit/stage.ts :: drawAnchors; engine/hit.ts :: anchorHit
- kind: change
- logged: v0.7.0 · 2026-12-27

`tolDoc(ctx, 5)` serves lines and points alike, and a wider reach for lines would have the Pen add points to a path it is only drawn near. Points and handles have a reach of their own, `nodeTol`. The last point of a path that is being drawn keeps the short one, or small details could not be drawn at a low zoom. `anchorHit` returns the nearest hit, since with a wider reach the first in the list is often not the one meant.

## engine/own-paint.ts

### engine/own-paint.ts · a group's own fill and stroke: which one a control changes, and what it runs along
- refers-to: engine/own-paint.ts (new) :: drawsOwn, hasOwn, strokeOf, fillOf, onlyType, ownArt; engine/index.ts :: paintDeep, ownLayer, setFill, setStroke, swapFillStroke, defaultFillStroke, syncPaintFromSelection, setWidthProfile, flipWidthProfile, setStrokeGradientMode; engine/render.ts :: drawGroupItems; engine/svg.ts, io/svg.ts :: node; ui/kit/panels/stroke.ts :: targets, currentStroke, sync; ui/kit/panels/properties.ts :: sync
- kind: fix (two videos of a FormPath tester)
- logged: v0.9.1 · 2027-01-01

A tester gave a group of two lines of type a stroke. It was not drawn, a weight of 100 went back to 1, and Cap, Corner and Align Stroke did nothing. Three causes:

- **Read here, written there.** `setStroke` went through `paintDeep` to the objects inside a group, while the Stroke panel, Properties and the Appearance panel read `firstStroke(group.ap)`. The rule now, in one place: a group or layer that has a fill or stroke of its own, and draws it (`hasOwn`), is what a control changes; without one the objects inside are. `strokeOf` and `fillOf` read by the same rule, the first object inside that is not hidden standing for the rest.
- **Type was not drawn.** `drawGroupItems` collected the points of paths only. `ownArt` adds the outlines of the type, so every stroke option works on it and every exporter that writes a shape can write it. A font that gives no outlines (not loaded yet, or not installed) is drawn as type in each of the group's fills and strokes, with a round corner and no alignment, until the outlines are there; `textEpoch` says when.
- **A width profile made a stroke.** `setWidthProfile` wrote to the group itself, which added a black one of 1 pt where there was none.

Left as it was: a clip group, a Fill Regions, Shaper or Interlace group and a compound shape draw no fill or stroke of their own (`drawsOwn`), so a control changes what is inside. Apply Brush still gives a group a stroke of its own. Overprint still means the objects inside.

Type holds a stroke's color and weight only, so the other options are dimmed while nothing but type would take them. The way to have them on type is a stroke of the group's own.

Verified in FormPath in Chromium, before and after, with real clicks and typing: a group of type with a stroke of its own, one without, a group of shapes, a nested group, a targeted layer, undo, Swap, and the exports. A group's stroke on type gives the same pixels as the same outline drawn as a path.

Removed:

```ts
// engine/render.ts drawGroupItems; io/svg.ts node had the same
const geo: PathData = [];
const collect = (x: VNode): void => { if (x.kind === 'path') geo.push(...x.d); else if (x.kind === 'compound') x.children.forEach((c) => geo.push(...c.d)); else childrenOf(x)?.forEach(collect); };
collect(n);
if (geo.length) drawShapeItems(ctx, rc, n, geo, 'nonzero');
// engine/index.ts syncPaintFromSelection
if (n.kind === 'text') { const st = n.spans[0]?.style; if (st) { this.fillPaint = st.fill; this.strokePaint = st.stroke; this.strokeWidth = st.strokeWidth; } }
else { const f = firstFill(n.ap), s = firstStroke(n.ap); this.fillPaint = f ? f.paint : NONE; this.strokePaint = s ? s.paint : NONE; if (s) this.strokeWidth = s.width; }
```

## engine/pen.ts

### engine/pen.ts · a line as wide all round in a stretched view
- refers-to: engine/pen.ts :: penFor, penPath, penInside; engine/render.ts :: strokeInPen, inPen, penNode, penRoom; engine/hit.ts :: lineAt; engine/bounds.ts :: lineReach, penBounds; engine/index.ts :: pen; ui/kit/stage.ts :: renderContext; tools/live-stroke.ts; tools/freehand.ts :: blobOutline; extras/vbrush/tool.ts :: asSeen
- kind: fix (a FormMorpheus tester's video)
- logged: v0.6.2 · 2026-12-26

A FormMorpheus block with unequal scales stretched the lines of its drawing: an oval's line was thick at the top and thin at the sides, and turned over when the oval was turned. The matrix M a drawing is seen with is split into a turn and size times S, a stretch along two square axes with area 1. A path times S, stroked with a round pen under the inverse of S, lies where it did and has an even line. The canvas's own transform and any CSS transform over it stay as they are, so the same code serves the Stage of a host and an overlay that a style stretches.

- Only lines go through it. Fills, images, live corners and effects keep the shape the block gives them, so nothing else in an old drawing moves. Putting the whole node in the even space was considered and dropped: a live corner is a radius, so it would come out round where the outline the tools draw is not.
- A gradient or pattern line keeps its colors where they lie: the even line is the mask of a rectangle painted with them.
- A brush stroke and a line with a style make their own outline, so the node itself is put in the even space (`penNode`) and drawn under the inverse.
- The pen's space inside a symbol instance is the same one seen through the instance's matrix (`penInside`).
- A line can go farther than half its width in the drawing's space (`Pen.reach`), so every layer cut to a box gets that much more room.
- The outline of live text still stretches with the block: letters are drawn by the canvas, not from paths.

## engine/render.ts

### engine/mesh.ts, engine/mesh-raster.ts, engine/render.ts · a gradient mesh drawn pixel by pixel
- refers-to: engine/mesh.ts :: patchField, steepness, sides, handleThrough, addMeshLine, meshRim, strayPatches, meshCovers; engine/mesh-raster.ts :: rasterMesh; engine/render.ts :: drawMesh; engine/bounds.ts, engine/hit.ts, engine/svg.ts :: mesh
- kind: fix (formpath's seventh audit, gradient mesh)
- logged: unreleased · 2026-12-26

A mesh was drawn as flat squares of about 6 px, each grown by 0.6 px to hide the seams. The squares showed, zooming in only made them larger past the cap of 24 a side, and where a point was see-through the overlaps drew a grid. `rasterMesh` writes every pixel once from triangles whose corners take the patch's color, so nothing overlaps and any opacity is right.

- The edge is cut by the mesh's own outline as a path, so it is as smooth as any other shape's. Colors are spread two pixels past the edge first, or the cut would leave the paper showing through. A patch dragged past the outline (`strayPatches`) is added to what is kept.
- The picture is kept per mesh and per transform, so a pan by whole pixels or a repaint costs one `drawImage`. `invalidateLayers` drops it, as a new color setting must.
- Colors used a cardinal spline over equal steps, clamped, which left creases where lines are not evenly spaced. `patchField` takes the slope at each point from the distances to its neighbors (the weighted harmonic mean of Fritsch and Butland), so colors never pass the ones they join and there is no crease across a line. The PDF export reads `patchColor` and `patchEval`, so it follows.
- A handle was the chord to a third of the way along the edge, so a mesh made from a circle came out as a polygon and each added line changed the shape. `handleThrough` is the cubic through the points at 0, 1/3, 2/3 and 1, which is exact for a cubic. Lines are spaced by length along the outline, and a sharp corner takes the nearest line, so a pentagon keeps its corners.
- Add Mesh Line looked at 17 places a side and ignored a click more than 6 pt from all of them, so on a large mesh most clicks did nothing. It now closes in on the point clicked.

### engine/render.ts · radial aspect, dithered strokes and patterns that follow their swatches
- refers-to: engine/render.ts :: squashedPattern, paintStyle (pad), patternStyle, patternTiles; engine/svg.ts :: paint
- kind: fix
- logged: unreleased · 2026-12-26

The Gradient panel's Aspect changed the SVG export and nothing on the canvas: a canvas gradient takes no transform. `squashedPattern` draws it through one into a picture no larger than 1024 px, enough for a gradient, and uses that as a pattern. A dithered gradient is a pattern of the object's bounds, so a stroke, which reaches past them, showed the pattern starting over; `pad` widens it by the stroke's reach.

A pattern's tile was kept until its definition changed, so a global swatch edited, a picture loaded late or a separation shown left the old tile. The key now has the swatches, the layer epoch and the plate. `docSvg` left meshes out, ignored aspect, midpoints and the perceptual method, and wrote every pattern as a plain grid at the wrong origin.

### engine/hit.ts · picking follows the order a clip is drawn in
- refers-to: engine/hit.ts :: deepHit, clipLineHit, strokeReach, onLayerBelow; engine/render.ts :: drawClipped, drawClippedUnder, renderNodes
- kind: fix (FormMorpheus tester's video)
- logged: v0.3.7 · 2026-12-22

The tester clipped a tongue in a mouth with a thick lip. The lip is drawn over the tongue, but `deepHit` tested the clipped children first inside the bare path, and outside it only the click tolerance around the path. So the inner half of the lip picked the hidden tongue, the outer half picked nothing, and only a few pixels along the centre line picked the mouth. Now the clip shape's line is tested first, at its drawn width and side (`align`), in both kinds of clip; then the clipped art; then, when the shape is under the art, its fill. A clip shape on top is drawn as its line only, so a fill it kept no longer catches clicks. A locked or excluded clip shape is passed through, so Select Behind still reaches the art. A layer clipped to the layer below is picked only where that layer has something. The quick bounds test reaches as far as the stroke does; it stopped 40 pt out, so the outer part of a thicker line could not be picked. Opacity masks are not looked at: what they hide depends on lightness, not on a shape.

### engine/render.ts · clipping masks the Rive way
- refers-to: engine/render.ts :: drawClipped, drawClippedUnder; engine/doc.ts :: clipIndexOf, clipParts; engine/index.ts :: clipStyle; engine/ops/objects.ts :: makeClip; engine/types.ts :: GroupNode.clipUnder, LayerNode.clipUnder; bounds.ts, flow.ts, svg.ts, hit.ts, intertwine.ts, groupfx.ts, ops/layers.ts
- kind: rationale
- logged: v0.3.5 · 2026-12-21

A FormMorpheus tester showed Rive's clipping beside FormMorpheus 0.94.0's: in Rive the bottom shape clips the shapes above it, its fill drawn under them and its stroke over them. FormPath's clip group is Illustrator's: the top child clips, and Make strips its paint. `clipUnder` on a clip group or clipping layer turns on Rive's way: the clipper is the first child, `drawClippedUnder` draws its non-stroke paint, clips to its outline, draws the others, then draws its strokes, and Make keeps its paint, so Release gives every object back whole. Every place that picks the clipper (bounds, outlines, hit test, SVG, intertwine, group effects) asks `clipIndexOf` instead of taking the last child. `engine.clipStyle = 'under'` makes Make Clipping Mask and the Layers panel's button use it; the default `'top'` keeps FormPath as it was. A group made the old way in an older document keeps its stripped clipper.

### engine/render.ts · layers clipped to the one below, guides
- refers-to: engine/render.ts :: renderNodes, renderDocument, drawKids, withLayer maskAlpha, RenderContext.guides
- kind: rationale
- logged: v0.2.0 · 2026-12-19

FormMorpheus 0.83.0 has object layers that draw only where the layer below draws, by alpha. `renderNodes` draws a run of `clipBelow` layers into one offscreen layer and keeps it where the base layer below the run has alpha (`withLayer` with `maskAlpha`, which skips the luminance step of opacity masks). With no `clipBelow` in a list it is the old loop. `guides` lets a host draw gap lines faint; printing never draws them.

## engine/svg.ts

### engine/svg.ts · text in docSvg
- refers-to: engine/svg.ts :: Writer.text, Writer.fillOf, Writer.node
- kind: rationale
- logged: v0.3.0 · 2026-12-19

FormMorpheus's Copy as SVG and Save Drawing as SVG dropped every text object. `Writer.text` is FormPath's own SVG text writer (`io/svg.ts`), moved here with the engine's layout: a point or area text is one `<text>` with a `<tspan>` per run and line at the laid-out glyph positions, with font family, weight, style, stretch, features and axes; vertical text and text on a path are written glyph by glyph, and text on a path keeps FormPath's `data-formpath-textpath` hint. So FormPath's SVG import reads it back as text (point and path text as they were, area text as point text with its lines, as FormPath's own export does), and FormMorpheus's import, which turns `<text>` into a picture, shows it as drawn. Glyphs with outlines from the host's shaper are written as paths, as in FormPath. Checked in Chrome by importing the output with FormPath's `importSvg` and FormMorpheus's `parseSvgParts`.

### engine/svg.ts · docSvg
- refers-to: engine/svg.ts :: docSvg, Writer
- kind: rationale
- logged: v0.2.0 · 2026-12-19

M1 needs Copy as SVG and Save Drawing as SVG without FormPath's `io/svg.ts`, which depends on its fonts, project format and filters. `docSvg` is a small writer for the vector art: it lowers the document first, so strokes are their outlines and guides are left out. Inside and outside strokes use a clip path and a mask with a doubled width, width profiles use the engine's outline, gradients take the engine's own geometry. A run of `clipBelow` layers is wrapped in a group masked by the layer below (`mask-type="alpha"`, sized to the run's visual bounds), as FormMorpheus 0.91.0's Drawing as SVG did and as `renderNodes` draws it (M1's request 7). Text and raster effects are not written; text needs the host's fonts.

## i18n

### i18n · lists in the language's own form
- refers-to: i18n/text.ts :: vlist, vhas; ui/kit/coherence.ts :: WORDS, named, fitOf; ui/kit/rail.ts :: EditToolbar; engine/document-info.ts :: documentInfoText (names); engine/paint.ts :: describePaint; i18n/own.json; i18n/ignore.json
- kind: rationale
- logged: v0.3.2 · 2026-12-19

The lead asked that no list in the library be joined with English punctuation or "and" or "or". `vlist(items, type)` joins with `Intl.ListFormat` in the current language: `conjunction` ("a, b and c"), `disjunction`, or `unit` (commas only, for names in parentheses). Every visible join was searched for: the dimmed tool's kinds (see ui/kit/HASHOUT_LOG.md), the Edit Toolbar's tool names, and the names after the Document Info counts now use it. `describePaint` (FormPath's Info panel) wrote "linear gradient (perceptual method) #a to #b (along the stroke)" in English; it now writes "Linear gradient: #a → #b" and the qualifiers as their own templates, the stops joined by an arrow, which reads the same in every language; "none" is the `None` row. Rows for the new words and sentences are in `own.json` for all 29 languages. `graphSummary` stays English: only an agent reads it. Other joins in the library build CSS values, keys or ids, or put two readouts side by side with spaces.

### i18n · swatch kinds, default names and the kit's own lowercase words
- refers-to: strings.py :: CALL; i18n/own.json; i18n/ignore.json; ui/kit/panels/color.ts :: swatchName, SwatchesPanel.fill; ui/kit/panels/libraries.ts :: kindLabel; ui/kit/ase.ts :: readAse; ui/kit/panels/graph-dialogs.ts :: appliesNote, markersNote; ui/kit/coherence.ts
- kind: rationale
- logged: v0.3.1 · 2026-12-19

M3 found `process`, `global process`, `spot`, `[None]` and `[Registration]` English in FormMorpheus in every language. FormPath's harvester skips all-lowercase strings and strings that start with a bracket as code, so they never became keys. `strings.py` now also harvests the literal of every `t`, `tf` and `tn` call (the kit's), which brought in those and four more the kit showed in English: `gradient` and `pattern` (Swatch Libraries tooltips), `units` (Graph Column) and `the selection` and `this drawing` (the fit hint, whose rows FormPath has). The swatch kinds and the two built-in swatch names take FormMorpheus 0.93.0's own rows (265bb83, its Studio pack, es-MX and fr-CA from es and fr), copied into `own.json` since the pinned FormMorpheus export predates them; `gradient`, `pattern` and `units` are translated here. `[None]` and `[Registration]` stay English in the document, since inks and exports look for them, and are shown translated (`swatchName`). An ASE file's unnamed groups and swatches and a library with no name are named in the current language. "Applies to the selected series." and the Graph Marker note are whole sentences now, so no language has to fit "the selected series" into a sentence's case. `Mod`, a key name the formatter replaces, is in `ignore.json`.

### i18n · the canvas readouts
- refers-to: tools/util.ts :: sizeLines, distLine, axisLine, hud; tools/view.ts, tools/draw.ts, tools/graph.ts, tools/select.ts, tools/paint.ts, tools/perspective.ts; strings.py :: READOUTS, harvest; i18n/own.json
- kind: rationale
- logged: v0.3.1 · 2026-12-19

The W:, H: and D: readouts the Artboard, shape, graph, selection, Measure and Perspective Selection tools draw on the canvas were English text with no rows. They now come from `sizeLines`, `distLine` and `axisLine`, which fill the templates `W: {v}`, `H: {v}`, `D: {v}`, `X: {v}` and `Y: {v}`. W and H take the letters FormPath 0.75.0 gives its single-letter W and H labels in each language (P2's choice, corrected from the old `W: {0} pt` rows for ru, pl, cs, it, nl and da), with W and H kept in Chinese, Japanese, Korean and Thai; Greek, Serbian (Latin), Arabic and Hindi take the letters their hand tables already used. D is the language's own word for distance (each table's `Distance: {0}` row), except in Chinese, Japanese, Korean and Thai, which keep D as they keep W and H. X and Y are X and Y everywhere, with each language's colon spacing (French puts a no-break space before it). The Perspective Selection tool's size readout used the `W: {0} pt` rows, whose letters were wrong in six languages; it now uses the same templates, so those two keys are gone. The templates have no two-letter word, so `strings.py` lets the five through by name (`READOUTS`); the rows are in `own.json` for all 29 languages. On a right-to-left page the canvas took `start` as its right edge, so the readout text hung outside its box and a negative angle read "21.8°-"; `hud` now sets each line's direction itself: an Arabic or Hebrew line reads from the box's right edge, any other from its left. Checked in Chrome on FormPath 0.75.0 with this tree in German, Russian, French and Japanese, and in Arabic with the library's table and the page right to left; left-to-right pages draw exactly as before.

### i18n · strings at run time, templates and plural forms
- refers-to: i18n/text.ts :: vt, vtx, vf, vn, templateKey, setVectorText, useVectorLanguage, onVectorText; engine/doc.ts, engine/index.ts, engine/document-info.ts, tools/transform.ts, tools/liquify-detail.ts, tools/type.ts, tools/perspective.ts, tools/select.ts, tools/view.ts, extras/palette/*
- kind: rationale
- logged: v0.3.0 · 2026-12-19

Hosts translate the library's English by exact lookup (FormMorpheus) or by matching `{0}` patterns in the page (FormPath), so a string the library composed, such as "Layer 3", "Into left plane" or "drag to rotate", stayed English in FormMorpheus and put an English verb into a translated sentence in FormPath. Every composed string is now `vf(template, vars)` with named placeholders; its table key is the template with the names numbered in order of first appearance, FormPath's own harvester rule, so the rows FormPath already had (`Layer {0}`, `Add Symbol {0}`) apply unchanged and a row may put the placeholders in any order. A sentence that had a verb or noun slot ("drag to {0}", "Drag over objects to {0} them", "Click to type a {0}") is now one whole sentence per tool, translated in all 29 languages from the row FormPath had. Counts go through `vn(n, one, other)`, which picks the form with `Intl.PluralRules`; a language with more categories has rows under `<other key>#few`, `#many`, `#two` and `#zero`, as FormMorpheus's `tn` does, and `strings.py` requires them for Russian, Ukrainian, Polish, Czech, Serbian and Arabic. `useVectorLanguage(code, more)` loads the core and extras tables into the formatter, `setVectorText` sets one directly, and English stays the default, so a host that sets nothing sees exactly 0.2.0's text. Default names (layers, artboards, data sets, patterns, brushes, copies) are made in the current language, as Illustrator names them; history step names stay English, since hosts compare them, and `vtx` translates such a composed English string by its template for display.

### i18n · every language complete, checked
- refers-to: strings.py :: main, harvest, CALL, PLURALS, FM_CODE, FM_PARENT, numbered, morpheus_rows, slots; i18n/hand/<lang>.json; i18n/own.json; i18n/ignore.json; extras/i18n/locales/*.json
- kind: rationale
- logged: v0.3.0 · 2026-12-19

Greek, Serbian (Latin), Arabic and Hindi had no rows for 752 engine-only strings (filters, brush, swatch and graph library names, effect labels), which fell back to English; they are translated by hand in the hand tables with the terms the tools' rows already use there. `strings.py --check` now fails on any key with no row in any of the 29 languages (engine-only strings included), on a row whose `{n}` placeholders differ from its key's, on a missing plural row, and on any gap or placeholder difference in the extras' tables, whose keys it now harvests and writes too. The calls `vt`, `vf` and `vn` are harvested as keys even where FormPath's harvester would skip them (a template that starts with a placeholder). FormMorpheus's rows are read for all 29 languages, after FormPath's and before `own.json`, with its named placeholders numbered the same way and es-MX and fr-CA falling back to es and fr as FormMorpheus does, so its terms come first where FormPath has no row. `--formmorpheus` is now required, since the tables depend on it. `i18n/ignore.json` lists literals that are not shown to users (CSS values, developer errors), next to FormPath's own ignore list.

### i18n · names the registry composes
- refers-to: i18n/composed.json; strings.py :: composed, fill_composed, tool_keys; tools/registry.ts :: toolList
- kind: rationale
- logged: v0.2.0 · 2026-12-19

M2 found that FormMorpheus shows `Symbol Shifter Tool` in English: the registry composes some names (`${name} Tool` for the Symbolism family, `${type} Graph Tool` for the graphs), and the harvester sees only the literal parts. M2 preferred rows to composing from translated parts, since word order differs. `composed.json` lists each composed name. The seven Symbolism names point at their base key, whose FormPath row already names the tool (German "Symbolverschieben-Werkzeug"), so they share it; the nine graph names are null and are translated by hand in `own.json` for the 25 languages and in the hand tables for the other four. `strings.py` adds them to the keys and fails `--check` when any language has no row.

### i18n · Greek, Serbian (Latin), Arabic and Hindi
- refers-to: strings.py :: MORE_LANGS, morpheus_rows, --formmorpheus; i18n/hand/<lang>.json; i18n/index.ts :: VECTOR_LANGUAGES, LANGUAGE_ALIASES
- kind: rationale
- logged: v0.2.0 · 2026-12-19

The lead asked for every string the tools, panels and extras use in FormMorpheus's four languages FormPath lacks. `--formmorpheus` reads FormMorpheus's own tables (`frontend/src/ui/i18n/**/<lang>.ts`, the quoted pairs) and takes a row it has for a key first, unedited; `i18n/hand/<lang>.json` holds the rest, translated by hand: 388 rows, the strings of `tools/` and `ui/` with the composed names and `duplicate panel: {0}`. Each of the four tables has 654 of the 1406 keys; the 752 strings only the engine uses (filter, brush and swatch library names, menu labels FormPath's own UI shows) have no row in those four and fall back to English; `--check` requires every `tools/` and `ui/` key and every composed name in each. Arabic rows carry no direction marks and keep Latin key names (Shift, Alt, Delete) as FormMorpheus's do, so its right-to-left layout handles them.

### i18n · language aliases, the Falloff row
- refers-to: i18n/index.ts :: LANGUAGE_ALIASES, vectorLanguage, vectorStrings; extras/i18n/index.ts :: extraStrings; i18n/own.json
- kind: rationale
- logged: v0.2.0 · 2026-12-19

FormMorpheus names Chinese `zh-CN` and `zh-TW`; the tables use FormPath's `zh-Hans` and `zh-Hant`. `vectorLanguage` maps those and a few other common codes. `Falloff` has no FormPath row, so it is in `own.json`, with FormMorpheus's own words for it. `sr` and `sr-Latn-RS` map to `sr-Latn`.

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

## fx

### fx/mirror.ts · the Mirror effect reaches past the picture
- refers-to: fx/mirror.ts :: pad; fx/registry.ts :: applyFxCpu
- kind: fix
- logged: v0.6.2 · 2026-12-26

`applyFxCpu` works on the box of the pixels with alpha, grown by the effect's `pad`. Mirror gave 0, so the mirrored half was cut at the edge of the picture it came from; the shader has no such box and drew it whole. It gives the size of the Stage now, as Kaleidoscope and Radial Blur do.
