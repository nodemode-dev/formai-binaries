# HASHOUT_LOG · formvector/extras

Living context log for `formvector/extras/`, the features ported from FormMorpheus 0.91.0 (origin/main ee76eac). In-code comments stay near zero; the reasons and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
extras/
├── index.ts            EXTRA_TOOLS, EXTRA_PANELS, EXTRA_ICONS, registerExtras(icons?)
├── core.ts             the one place extras import the core from
├── icons.ts            xVectorBrush, xToPath, xMagnet, xPalette, xStyle (currentColor, FormPath's 24px 1.5 stroke style)
├── settings.ts         tool settings kept in localStorage
├── vbrush/
│   ├── outline.ts      FormMorpheus's brush geometry: smoothing, outline, taper, finish, steadying
│   ├── node.ts         the stroke node kind, its outline, centre line, migration from 0.1.0, Convert to Path
│   ├── snap.ts         the levels of the drawing tools' Snap; tools/snap-ends.ts finds the place
│   └── tool.ts         the Vector Brush tool, and what the Blob Brush (tools/blob.ts) shares with it
├── strokes/
│   ├── ops.ts          smooth, widen, weld, split, Convert to Stroke, gap lines, pure
│   └── panel.ts        the Brush Strokes panel module
├── fill/
│   ├── centre.ts       the paths the lines run along, and an area's edge moved onto them
│   ├── fill.ts         the closed area under a click, gaps bridged, pure apart from a canvas
│   ├── shapes.ts       which fill belongs to which line; the engine's shape-parts seam filled in
│   └── tool.ts         the Fill and Close Gap tools
├── erase/
│   ├── erase.ts        a stroke cut along the eraser's trail, pure
│   ├── live.ts         an eraser drag shown while it is made, for the Stroke Eraser and the Eraser
│   └── tool.ts         the Stroke Eraser
├── magnet/
│   ├── magnet.ts       weights, grab and pull, pure
│   └── tool.ts         the Magnet tool
├── styles/
│   ├── line.ts         a brush or stamp style on a plain path's own line or fill, colored stamp parts, as a lowering
│   ├── kinds.ts        custom style kinds: brush profiles, stamps (with Moho's Stroke Brush settings and Line boil), tiles
│   ├── list.ts         the styles stored in doc.ext['formvector.styles']
│   ├── mine.ts         My Styles: styles kept on this computer for every document
│   ├── ready.ts        what the Vector Brush's Brush Style offers: the document's styles, My Styles, the built-in kinds
│   ├── store.ts        add, edit, delete, apply to a line or a fill; linked redraw
│   ├── thumb.ts        a style's thumbnail as SVG
│   └── panel.ts        the Style Palette panel module
├── palette/
│   ├── ops.ts          linked palettes on FormPath's global swatches
│   └── panel.ts        the Linked Palette panel module
└── i18n/               keys.json, locales/<lang>.json (29 languages), index.ts :: extraStrings
```

## vbrush

### vbrush/tool.ts · one way to hold a brush, two tools
- refers-to: vbrush/tool.ts :: LineBrush, Drawn, lineBrush, VECTOR, addStroke, areaIn, asSeen, paintedBase, linePaint, addLineBrush, brushInHand; ../tools/blob.ts :: BLOB; ../ui/kit/style-dialog.ts :: newLineStyle
- kind: rationale
- logged: v0.9.0 · 2026-12-29

The Blob Brush got the Vector Brush's options, and with a copy of the handlers the two would drift. `lineBrush(b)` gives a tool its options, press, move, release, keys and overlay; a `LineBrush` says where the settings and the size are kept, what becomes of the finished line (`add`), which options follow the shared ones (`more`) and, if it has one, a preview of its own (`show`). `Drawn.raw` is the way the pointer went, which the Blob Brush outlines.

- New Style works for the brush whose options show (`brushInHand`), so a style made with the Blob Brush in hand is the Blob Brush's.
- Auto Fill ticks Auto Close and unticking Auto Close unticks Auto Fill: Auto Fill alone did nothing on a line that stayed open.
- Draw as Paths and Convert to Path mark their path as ink (`asInk`), so it still pairs with its fill.
- `saveBrushSettings` went; only the dialog used it.

### vbrush/node.ts · Convert to Path keeps holes and styles
- refers-to: vbrush/node.ts :: ringsToAnchors, strokeToAnchors, styledOutline, vstrokeToPath, autoSmooth, coloredStamps; vbrush/tool.ts :: convertSelected
- kind: rationale
- logged: v0.3.0 · 2026-12-19

The todo below is done. Every ring of the outline is converted, so a closed stroke keeps its inner ring as a hole (nonzero, the rings run opposite ways, as the outline is drawn). A stroke with a custom style converts to what it draws: a brush profile's rings, the stamps' shapes as they are placed, or, for a stamp of several colors, a group of one path per color with the stroke's appearance; `vstrokeToPath` takes the document for the style. A tile style is a fill pattern, kept with the appearance. The handles at each point now lie along the same tangent as before but are a third of the length of their own side, not a sixth of the span between the neighbours, and a ring's last kept point is dropped when it sits within four tolerances of its first: the seam of a closed ring, where both were kept a pixel apart, drew a bump. Checked in Chrome against the render for a plain closed stroke, a calligraphic one, a stamp style and a two-color stamp: 153, 130, 0 and 0 pixels of 93,600 differ, all on edges (/tmp/r3/l3a/convert-to-path.png). The Vector Brush's Draw as Paths uses the same conversion, so a closed shape drawn that way keeps its hole too.

### vbrush/node.ts · the stroke kind is opt-in
- refers-to: vbrush/node.ts :: strokeMode, setStrokeKind, brushIn, brushOut, BrushNode, restroke, makeVStroke, legacyRestroke, REF, refOf, vstrokeToPath; index.ts :: registerExtras opts.strokeKind
- kind: rationale
- logged: v0.2.0 · 2026-12-19

The lead's review: a host whose save, SVG export and reopen know only 0.1.0's nodes would drop a `stroke` node, or keep it only through `lowerDoc`, which turns it into a path that is no longer a brush stroke. FormPath 0.74.0 is such a host. So the kind is registered always (a document that has strokes still draws) but the Vector Brush makes strokes, and a 0.1.0 document migrates, only when the host asks: `registerExtras(icons, { strokeKind: true })` or `setStrokeKind(true)`; FormMorpheus asks. Off, `makeVStroke` and `restroke` write 0.1.0's path with `ext['formvector.vbrush']`, with 0.1.0's REF and sums (`legacyRestroke`, `refOf` restored from 0.1.0), `migrate` returns the node as it is, and `vstrokeToPath` takes 0.1.0's branch. Every stroke action reads either form through `brushIn` (a `StrokeNode` view, legacy read by `fitXf`) and writes through `brushOut(s, doc, like)` in the form of `like`, so a document holding both forms works in both modes. Measured with FormPath 0.74.0 itself in Chrome (its `registerExtras(ICONS)`, the Vector Brush, a turn, the Magnet, then its serializer, `docFromManifest`, `addProject` and `exportSvg`): the manifest, the reopened document, the SVG and the SVG after reopening are byte-identical between the 0.1.0 and 0.2.0 packs.

### vbrush/node.ts · a stroke is a stroke node
- refers-to: vbrush/node.ts :: registerNodeKind('stroke'), strokePath, strokeOutline, centreLine, withCentreLine, withSamples, restroke, makeVStroke, strokeFromLegacy, legacyStroke, vstrokeToPath
- kind: rationale
- logged: v0.2.0 · 2026-12-19

0.2.0 has a node-kind registry, so with the stroke kind on (see above) a Vector Brush stroke is a `stroke` node and the 0.1.0 path-with-ext form below is read to migrate. The kind module is registered when this file loads (the root entry imports the extras, so every app that imports `@formai/vector` has it). Its path is the same outline as before (`vstrokeOutline` with the linked style), cached per node object and style object, so a style edit, which makes a new style object, redraws. Transforms map the samples and scale the size by the square root of the determinant, as `transformGeom` did. Direct Selection gets the centre line, one corner anchor per sample with the sample's id; writing it back keeps each sample's pressure when the count is the same, else takes the nearest old sample's. `strokeFromLegacy` reads a 0.1.0 path with `fitXf`, so a stroke moved or turned in 0.1.0 opens where it was; one edited point by point in 0.1.0 stays the plain path it had become. Measured against 0.1.0 in Chrome on the same pen samples: the same samples, the same outline, Convert to Path the same 51 anchors (within 3e-13 after a turn, where 0.1.0 read the turn back from the outline), and a 0.1.0 document migrates to samples equal to 0.1.0's reading of them.

### vbrush/tool.ts, vbrush/snap.ts · Snap reach is the shared Snap
- refers-to: vbrush/tool.ts :: release, finish, vectorBrushTool; vbrush/snap.ts :: SNAP_LEVELS, SNAP_REACH
- kind: decision
- logged: v0.5.0 · 2026-12-24

The Vector Brush had the only snap for line ends, applied after release and never shown. It now uses `tools/snap-ends.ts` with the Pencil, the Paintbrush and the erasers: one setting, a box where the line starts and ends, and Low as its first value. `snapEnd` and `snapEnds` had no other user and are gone; `snap.ts` keeps the levels and their reach. The entry below is how it was up to 0.4.0.

### vbrush/snap.ts · Snap reach
- refers-to: vbrush/snap.ts :: snapEnd, snapEnds, SNAP_REACH; vbrush/tool.ts :: finish
- kind: rationale
- logged: v0.2.0 · 2026-12-19

FormMorpheus's `snapOnFrame` with its reach of 6, 12 or 20 screen pixels: an end within reach of a path point or another stroke end joins it, else it joins the nearest line, and a point wins over a line half a reach nearer. Only the two ends of an open stroke move, after the stroke is finished. Off by default, so a FormPath user sees the new field but nothing changes until it is set.

### vbrush/node.ts · a stroke is a path with its centre line in ext
- refers-to: vbrush/node.ts :: VBRUSH, vstrokeOf, restroke, makeVStroke, fitXf, sumsOf
- kind: rationale
- logged: v0.1.0 · 2026-12-19

FormPath has no brush-stroke object, and L declined a node kind registry for 0.1.0 (export lives in each app). So a Vector Brush stroke is a `path` node whose `d` is its filled outline (nonzero), and `ext['formvector.vbrush']` keeps the pen samples (x, y, pressure), the size, thinning, taper, closed and the linked custom style. Every core tool, every export and every hit test sees an ordinary filled path. `ref` (eight outline points with their indices) and `sum` (two weighted sums of every point and handle) are taken when the outline is made. On read, `fitXf` solves the affine map from the ref points to where they are now; a move, scale, turn or reflect made by any core tool is then applied to the centre line, so the stroke stays a stroke. If the point count changed or the sums disagree with that map, the outline was edited point by point and the node is a plain path from then on (`vstrokeOf` gives null), so no later redraw throws a hand edit away. A non-uniform scale is read back exactly onto the samples but the width uses the square root of the determinant, so a squashed stroke drawn again is not squashed in width.

### vbrush/node.ts · Convert to Path is FormMorpheus's
- refers-to: vbrush/node.ts :: strokeToAnchors, vstrokeToPath, autoSmooth
- kind: rationale
- logged: v0.1.0 · 2026-12-19

FormMorpheus `strokeToPath` (engine/vector-path-ops.ts): the first ring of the plain outline, Ramer-Douglas-Peucker at 1.5 screen pixels, then every point smooth with handles a sixth of the way to its neighbours. Ported line for line and compared on the same samples: the same 23 points, no coordinate differs. As in FormMorpheus it uses the plain outline (a custom style's profile or stamps are not converted) and only the first ring, so a closed stroke loses its hole. Kept the same on purpose; see the todo below.

### vbrush/tool.ts · the Vector Brush tool
- refers-to: vbrush/tool.ts :: vectorBrushTool, brushSettings, convertSelected
- kind: rationale
- logged: v0.1.0 · 2026-12-19

Sampling, steadying (Smooth, Rope, Off), the mouse speed stand-in for pressure, `finishStroke` (thinned samples, auto close), the presets and the Taper slider that scales the preset's two ends are FormMorpheus's. Group `brush` beside Paintbrush and Blob Brush, order 46, shortcut Shift+F (free in FormPath's tool and command tables). The stroke takes the Stroke color, or the Fill color when the Stroke is none, as its fill, so a global swatch links it to a palette entry. Auto Fill puts a fill path from the centre ring under a closed stroke. Draw as Paths converts at once; Convert to Path converts the selected strokes. FormPath gives a mouse a pressure of 1, which the tool takes for a mouse.

### vbrush/node.ts · todo
- kind: todo
- logged: v0.1.0 · 2026-12-19

Convert to Path of a closed stroke keeps only the outside ring, and a styled stroke converts to its plain outline. Both are FormMorpheus 0.91.0 behaviour kept for parity; changing them is the owner's call.

## strokes, fill and erase

### index.ts · the 0.2.0 extras are opt-in
- refers-to: index.ts :: registerExtras, EXTRA_TOOLS, EXTRA_PANELS, ALL_EXTRA_TOOLS, ALL_EXTRA_PANELS
- kind: rationale
- logged: v0.2.0 · 2026-12-19

FormPath 0.74.0 calls `registerExtras(ICONS)` and builds its extra panel tabs from `EXTRA_PANELS`. Installed with a first 0.2.0 pack, its panel rail gained a Brush Strokes tab (the only difference in the screenshot comparison). FormPath must behave the same on 0.2.0, so `EXTRA_TOOLS` and `EXTRA_PANELS` keep the 0.1.0 set and the plain call registers only that; `ALL_EXTRA_TOOLS`, `ALL_EXTRA_PANELS` and `{ set: 'all' }` add the Stroke Eraser, Fill, Close Gap and the Brush Strokes panel. Registration is per id, so the two calls can follow each other.

### strokes/ops.ts, strokes/panel.ts · the Brush Strokes panel
- refers-to: strokes/ops.ts :: smoothStroke, widthScaled, weldStrokes, splitStroke, pathToStroke; strokes/panel.ts :: strokeActionsPanel, weldSelected, splitSelected, mergeSelected, convertToStrokes
- kind: rationale
- logged: v0.2.0 · 2026-12-19

FormMorpheus 0.91.0's stroke actions (vector-xform.ts `smoothStrokes`, `scaleWidth`; vector-shape-ops.ts `weldStrokes`, `splitStroke`, `mergeShapes`) on stroke nodes, gathered in one panel because they act on a selection, not by dragging. Thicker is a quarter wider and Thinner a fifth narrower, as in FormMorpheus. Weld joins the two nearest ends. Split takes the sample picked with Direct Selection, the library's way to pick a point. Merge turns the selected strokes into their outlines and unites them with the selected fills in one history step. Convert to Stroke is new (M2 asked for a conversion both ways): the first subpath flattened at half a point, resampled every half stroke width so straight runs keep their corners through the outline's smoothing, with the stroke width as size and the stroke color as the fill. Alt+Mod+K is free in FormPath (Alt+Mod+B is Make Blend).

### fill/centre.ts, fill/fill.ts · a fill ends on the path of its lines
- refers-to: fill/centre.ts (new) :: centresOf, followLines, Centre; fill/fill.ts :: wallMask, spread, areaRings; fill/tool.ts :: regions, tries
- kind: fix (a FormMorpheus tester's video)
- logged: v0.9.0 · 2026-12-29

A fill was the empty area grown by a pixel or two under the ink. Stretching the two moves a line's points and leaves its width alone, so the edge of the fill, which was half a line away from the path, came out from under the line. A fill has to end on the path.

- **Spreading:** the area grows through the ink until it meets the path of a line or the front coming from the other side, so two areas that share a line meet on it. Ink that no path runs through (a blob) is shared half and half.
- **Following:** the traced edge is a staircase of mask pixels. Each of its points goes to the nearest place on a line, and between two of them on one line all of that line's own points are taken over, so the edge has the line's bends exactly. Only edges beside no line are rounded as before.
- Specks of less than 6 mask pixels, left where lines cross, are dropped.
- **Walls** are also the shapes the Blob Brush paints and, for a stroke with width points, the outline it is drawn with.
- **Over the page's edge:** the search was held to the artboard, so a shape that ran over it was never closed. Where the artboard gives nothing, the box of all artwork is searched, first with the setting's gap, then with the gap as large as it looks.

A click takes 60 to 120 ms on a page of 3840 by 2160. Fills in saved documents keep their old edge: which of them came from a click and which were drawn that way cannot be told.

### fill/shapes.ts · the outline of a drawn line is a line too
- refers-to: fill/shapes.ts :: asInk, isInk, lineOf, isFill
- kind: feature
- logged: v0.9.0 · 2026-12-29

What the Blob Brush paints, and a brush line drawn as a path, is a filled shape, so it was taken for a fill and never paired with the fill inside it. It carries the mark `formvector.ink`; a shape of the Blob Brush from before is known by its name, Blob, the only thing it has. An ink shape counts as the line; a point of a fill's edge lies on it when it is inside the shape or within reach of its edge.

### fill/shapes.ts · a line and the fill inside it are one shape to a person
- refers-to: fill/shapes.ts (new) :: edgeOf, shareOf, outlineOf, ownerOf, whole, pairs, around, asArea; ../engine/shape-parts.ts (new); fill/tool.ts :: addFills; vbrush/tool.ts :: finish; ../tools/select.ts :: down, up, pickLoop, dblclick; ../engine/index.ts :: pickedShapes, pickedShape, setFill, setStroke, syncPaintFromSelection; ../ui/kit/panels/properties.ts :: sync
- kind: decision (a tester's report)
- logged: v0.6.0 · 2026-12-25

A tester filled a brush shape and could move only the line or only the fill; a marquee was the one way to take both. Three ways to join them were weighed:

- **A group** changes the tree. FormMorpheus pairs objects of two drawings for its in-betweens by kind and place, and does not look inside groups, so every filled shape would have stopped moving between drawings.
- **An id kept on both** goes wrong with every copy: both copies would carry the same one, or each of the many places that copy would have to give new ones.
- **Told from where they lie**, which is what this does. The fill's outer edge is put on 96 points; a line that covers 80% of them is its outline. Lines are looked for in the same layer or group only, so an ink layer over a paint layer stays apart, as animators want it. A pair is found for a brush stroke's fill in any document; a path with a stroke needs the mark `formvector.area` on the fill, since a plain shape under an outline of the same size is ordinary artwork in FormPath.

Where the line is a path and nothing is drawn under it there, the Fill tool puts the color on the path itself (`ownerOf`): one object, and the fill follows when its points are edited. A brush stroke's one fill is its ink, so it cannot take a second.

A fill that several lines enclose is not picked with them on a click, since those lines may border the next area too. A double-click takes them (`around`, 3% of the edge each).

### fill/tool.ts, strokes/ops.ts · openings on a large canvas, and the ends of every line
- refers-to: fill/tool.ts :: gapOnScreen, fillClick; strokes/ops.ts :: lineEnds, gapLine
- kind: fix (found while a tester's question was answered)
- logged: v0.6.0 · 2026-12-25

- The gap sizes are 3, 8 and 16 units. On a 4K drawing shown at 16% the largest is five pixels, so no setting closed an opening a person could see. Where the setting's own size finds no closed area, the same size on the screen is tried. It is not tried first, because a wide gap cuts the sharp corners of an area.
- `lineEnds` read brush strokes only, so Close Gap said "No two line ends near that line" over a Pencil or Paintbrush line. Open paths with a stroke count now, each part of a path as a line of its own.
- A line's own two ends were passed over when they were nearer than half the reach, which is the opening most worth closing. They are passed over now only where the line is not twice as long as the distance between them: a nearly straight line.

### fill/fill.ts, fill/tool.ts · the Fill and Close Gap tools
- refers-to: fill/fill.ts :: fillAt, fillAllIn, wallNodes, wallMask; fill/tool.ts :: fillTool, closeGapTool, region, addFills; strokes/ops.ts :: gapLine, makeGap
- kind: rationale
- logged: v0.2.0 · 2026-12-19

FormMorpheus's fill (ui/vector-fill.ts) line for line: the walls are drawn into a mask grown by the gap, the click is flooded, the area is grown to tuck under the lines, traced, simplified and rounded once. The walls are every visible stroke (its outline and its centre line, so a thin gap line is a wall) and every path or compound with a visible stroke; filled shapes are not walls, as fills were not in FormMorpheus. The region is the artboard under the click (8 pt margin) or the art's bounds, at up to 4 mask pixels per point and at most 2048 a side. The new fill goes to the bottom of the active layer, under the lines, as FormMorpheus put fills under strokes. A click on a filled shape recolors it, a click on a line recolors the stroke. Close Gap draws a guide stroke between the two nearest line ends near the drag (FormMorpheus's `gapLine`, reach 24 screen pixels). Both sit in the Shape Crafter group after the Fill Regions Bucket, so FormPath's rail still shows Shape Crafter there; Shift+Y and Shift+U were free in FormPath.

### erase/live.ts · the picture is erased while the pointer drags
- refers-to: erase/live.ts (new) :: LiveErase, eraseStart, trailRegion; erase/erase.ts :: strokeCut, denseLine, cutStroke, strokeTouched; erase/tool.ts :: strokeEraserTool, eraseAlong; ../tools/freehand.ts :: the Eraser and the Path Eraser; ../engine/bounds.ts :: boxOfPath
- kind: rationale (a tester's wish, with Tahoma2D as the reference)
- logged: v0.5.0 · 2026-12-24

Both erasers drew a see-through trail and cut at release. They now cut the new stretch of the trail once per animation frame, inside a library drag, so a host still writes one step at release and Escape, a cancel or a change of tool puts the drawing back.

- **Brush strokes:** `strokeCut` keeps which samples are gone, so the preview is the result.
- **Shapes** get at most 7 ms of a frame, one shape at least; the rest waits, the one furthest behind first. A filled closed shape is cut stretch by stretch for the preview and at release once, by the whole trail, from the shape as it was at the press, so no extra points stay. A trail with more than 200 points near one shape is thinned by 0.4 percent of the eraser's size.
- **Lines without a fill** are cut by a trail as wide as the eraser and the line together. Widening the cut a second time was the slow part.
- **Whole Lines** looks at the drawn curve. A straight stroke crossed between its two samples used to stay.
- **The Eraser tool** cuts brush strokes too, with the Alt rectangle as well. With nothing selected it no longer selects the pieces it leaves, or the next drag would erase only those.
- **The snap box** shows only on what this eraser and its mode would cut, and nothing pulls during the drag. A box at the end of a drag is the one for the next press.
- **The Path Eraser** takes the whole way between two pointer places, goes on into the pieces it has just made and leaves them selected.
- `boxOfPath` keeps the box of each path's data. Every step of any library drag measured all paths again, more than half the time of a drag over 400 objects.
- Cut Lines and Whole Lines still take brush strokes only, not a path's line; Cut Everything, Cut Fills and Cut Picked cut paths.

Measured in the browser with 300 strokes, 40 fills and 60 pencil lines: a median of 17 ms a frame and 60 to 100 ms at release; at a quarter of the speed 33 ms, about 0.55 s at release.

### erase/erase.ts, erase/tool.ts · the Stroke Eraser
- refers-to: erase/erase.ts :: cutStroke, strokeTouched, ERASE_MODES; erase/tool.ts :: strokeEraserTool, eraseAlong
- kind: rationale
- logged: v0.2.0 · 2026-12-19

FormMorpheus's `cutStroke`: the stroke is resampled, every sample within the eraser's reach of the trail goes, and each kept run becomes a stroke, keeping an original end's taper. Fills and paths are cut by the library's own `eraseRegion` (the Eraser tool's), so they behave as FormPath's Eraser cuts them. The modes are FormMorpheus's; Whole Lines deletes each stroke the trail touches. It is a separate tool, not modes on FormPath's Eraser, so FormPath's Eraser bar and behaviour stay the same; it sits after the Eraser in its group. Shift+Z was free.

## magnet

### magnet/magnet.ts · strokes are stroke nodes
- refers-to: magnet/magnet.ts :: magnetTargets, magnetGrab, magnetNode
- kind: rationale
- logged: v0.2.0 · 2026-12-19

The Magnet holds a stroke node's samples, as it held the centre line kept in ext in 0.1.0, and writes them back with `restroke`; the sample count and their ids are unchanged, so no point is added and keys stay on their points. Checked in Chrome: 33 samples before and after a pull, 28 of them moved, ids the same, undo restores the samples exactly.

### magnet/magnet.ts · no added points
- refers-to: magnet/magnet.ts :: magnetWeight, magnetGrab, magnetNode, MAGNET_HALF
- kind: rationale
- logged: v0.1.0 · 2026-12-19

The tester asked for a Magnet that pushes the existing points and adds none, unlike Warp, Bloat and the rest of that group, which refine before they move. So FormMorpheus's 0.91.0 press-time densify (`magnetDensify`, `pathPlan`, `splitByPlan`) is not ported. Kept: weights taken once at the press, w = (1-(d/r)^2)^3, each anchor's two handles moving with the anchor's weight (so a smooth point stays smooth), the half-strength ring at r * sqrt(1 - cbrt(0.5)). Live shapes become plain paths when pulled, as Direct Selection does. A Vector Brush stroke is pulled by its centre-line samples and its outline is drawn again from them. Measured: a smooth five-point wave pulled 110 pt with radius 120 keeps 5 points and 0 degree turns at every anchor; a polyline with corner points 40 pt apart keeps 15 points and shows corners of 25, 30, 16, 79, 16, 30 and 25 degrees across the pull; a two-point line 400 pt long pressed in its middle holds no point and does not move.

### magnet/tool.ts · the Magnet tool
- refers-to: magnet/tool.ts :: magnetTool, magnetSettings, setMagnetRadius
- kind: rationale
- logged: v0.1.0 · 2026-12-19

Group `warp`, order 61 (after Bloat, so the group's default slot stays Warp), shortcut Shift+K (Shift+G is FormPath's Column Graph tool, and `toolForShortcut` takes the first tool by order, so it would have taken that key from FormPath). With a selection it pulls only the selected objects, else every shown, unlocked path. One undo step per drag through beginDrag, dragTo from the press-time document, commitDrag. Radius in document points, 2 to 4000, kept in localStorage (`formvector.magnet`); the option bar field, [ and ] (a twentieth), and Alt-drag (one point per screen pixel at 100%) change it.

## styles and palette

### styles/ready.ts · the built-in styles are offered before the document has them
- refers-to: styles/ready.ts (new) :: lineStyleChoices, lineStyleId, lineStyleFor, lineStyleAdded; vbrush/tool.ts :: finish, options, overlay; ../engine/index.ts :: addNodes `first`; ../tools/freehand.ts :: the Paintbrush's Brush list, brushNode
- kind: decision (a tester's report)
- logged: v0.6.0 · 2026-12-25

A tester compared Brush Style in the two apps: fifteen entries in a FormMorpheus drawing whose styles he had made, Plain alone in FormPath. The list held the document's styles only, so an empty one looked like a missing feature. It now goes on with the styles of My Styles and every built-in brush and stamp kind, the latter under a value of its own (`ready:<kind>`).

- Choosing one changes nothing in the document. The first stroke adds the style and itself in one undo step (`addNodes` `first`), so an Undo leaves no unused style behind.
- `ready:<kind>` stays the setting: in the next document, or the next Vector block, it stands for that document's style of the kind with the kind's own name, or a new one. A style someone made of the kind has another name, so the built-in one stays in the list beside it.
- The style's id is made when the line begins and kept for the stroke, since stamps take their scatter from it; the line while it is drawn is the line after.
- Selection stamp is left out. Without a stamp taken from the selection it only draws dots.
- The names go through `vt` here, so the option bar does not put English back over a translated entry at each refresh. The Paintbrush's list does the same.

### styles/mine.ts, styles/panel.ts · My Styles
- refers-to: styles/mine.ts (new) :: myStyles, keepMyStyle, dropMyStyle, withMyStyle; styles/store.ts :: addStyle `id`; styles/panel.ts :: change, start, options; styles/thumb.ts :: styleLine; ../ui/kit/style-dialog.ts (new) :: newLineStyle
- kind: decision (the owner's request: brushes of one's own)
- logged: v0.6.0 · 2026-12-25

A style lived in one document, so a brush someone made was gone in the next. My Styles keeps copies in localStorage (`formvector.myStyles`), read again whenever the stored text changes and cleaned as it is read. A style goes into a document under the id it has there, which is how the lists tell that a document has it already; `addStyle` takes an id for this. An edit in the Style Palette changes the kept copy as well, and an Undo does not take that back.

New Style (`toolHost.run('brush-style-new')`) starts from the style in use, so changing a built-in brush a little is the short way to one of your own. Selection stamp is offered while something is selected.

### styles/panel.ts, styles/thumb.ts · the Style Palette panel
- refers-to: styles/panel.ts :: stylesPanel, stroked, paramSpecs; styles/thumb.ts :: styleThumb, kindThumb; palette/panel.ts :: linkedPalettePanel, stampFromSelection; ../tools/registry.ts :: OptionSpec 'tiles'; ../ui/kit/options.ts :: OptionsBar.build; ../ui/kit/kit.css :: .cv-tiles
- kind: rationale
- logged: v0.3.4 · 2026-12-20

A FormMorpheus tester could not find 0.90.0's Dynamic Palettes on 0.93.0: every kind was there, but behind two selects in the Linked Palette panel. The styles now have their own panel, Style Palette (Alt+Mod+Y), with thumbnails as 0.90.0's Palette showed them: the document's styles on top (a click picks one and shows its settings; a second click lets go), and every kind under New Style, where a click makes a style of that kind and gives it to the selection at once. A new stamp style goes on the line of objects that draw one (a Vector Brush stroke, or an object with a visible stroke) and on the fill of the others. Apply to Stroke, Apply to Fill and Remove from Fill stay for a choice. The Linked Palette keeps the swatches only. The option bar gained a `tiles` kind (a grid of thumbnail buttons, kept in place by id, so a repaint does not rebuild the grid). Thumbnails are plain SVG strings in currentColor, made once per style object: a sample wave run through the kind, or a patch of a tile's pattern. A registered panel's rows that `when` hides now stay hidden in a kit host: the kit's `.cv-opt { display: flex }` had beaten `[hidden]`, so FormMorpheus's Studio showed the rows of every kind at once.

### styles/list.ts · draw styles asked for each object
- refers-to: styles/list.ts :: setDrawStyles, DrawStyleOf, StyleUse, drawStyleById; styles/line.ts :: styledLine; vbrush/node.ts :: strokePath, strokeLook
- kind: rationale
- logged: v0.3.7 · 2026-12-22

The v0.3.6 list is one look for the whole drawing. The tester then asked for Line boil keys on single objects: two objects with the same style can be at different places of their own keys, one boiling and one still. A list by style id cannot say that, so `setDrawStyles` also takes a function that gets the object. It gets where the style is used too, since an object can have one style on its line and another on its fill, and a key can remember each. A function that answers undefined leaves the document style. A call without an object (no caller in the library) does not ask the function.

### styles/list.ts · a host's own styles for drawing
- refers-to: styles/list.ts :: setDrawStyles, drawStyles, drawStyleById; styles/line.ts :: styledLine; vbrush/node.ts :: strokePath, strokeLook
- kind: rationale
- logged: v0.3.6 · 2026-12-21

A FormMorpheus tester asked for Line boil Start and Stop keys, each Start with its own copy of the whole Style Palette. The same drawing is then drawn with different styles on different frames, and writing them into the document would change it, its undo and its caches on every frame. So drawing looks a style up through `drawStyleById`: the list the host set first, then the document's. Only drawing reads it; panels, edits, thumbnails and `styleUse` keep `styleById`. The outline caches compare the style object, so a host that passes the same objects for the same key keeps the cache. The list is module state, as `setBoilFrame` is: a host sets it before a synchronous draw and puts it back after.

### styles/kinds.ts, styles/line.ts, vbrush/node.ts · stamps as Moho's Stroke Brushes, stamps on fills, Line boil
- refers-to: styles/kinds.ts :: stampParams, vary, placesOf, areaPlaces, looksOf, stampKind, StampLook, setBoilFrame, enableLineBoil, boilKey, BOIL_PARAMS, MIXED; styles/line.ts :: FILL_STYLE, fillStyleOf, isFillStyle, stampedFill, styledLine; styles/store.ts :: applyFillStyle, fillsWith, withFillStyle, applyStyle; vbrush/node.ts :: lookItem, coloredStamps, strokeLook, strokePath
- kind: rationale
- logged: v0.3.4 · 2026-12-20

The tester's request: the stamp styles of 0.90.0 made close to Moho's Stroke (Outline) Brushes. A stamp style now has Size variation and Variation scale (smooth noise along the line), Angle jitter (per stamp) and Angle drift (smooth noise), Hue drift and Brightness drift, Pressure sets opacity, Merge overlaps, One shape per stamp and Random order (for a stamp of several shapes; Mixed shapes is every built-in shape, one per stamp at random), and Line boil with Boil every (frames). With every new setting at its default a stroke draws exactly as before; a check on all 18 old kinds compared the shapes with the previous code. Stamps that differ in color or opacity are drawn as separate looks (`StampLook`, quantized to a few steps each, so a stroke stays a handful of shapes); Merge overlaps off keeps each stamp its own shape, so semi-transparent stamps darken where they cross, up to 1500 stamps. A fill linked to a stamp style (`ext['formvector.fillStyle']`, on a path or compound path) is covered with the stamps on a staggered grid as far apart as Spacing, nudged by Scatter, in the fill's color, clipped to the shape: a clip group, whose clipper is its last child (a first try put it first and drew nothing). Line boil needs a frame the library does not have: a host with a timeline calls `enableLineBoil()` once and `setBoilFrame(frame)` before it draws, and the step of the boil is part of the key the drawn shapes are kept under. FormPath never enables it, so it shows no boil settings. Every stamp is seeded by the style's id, so a stamp stays put from frame to frame unless it boils.

### styles/line.ts, vbrush/node.ts · styles on a path's own line, stamps that keep their colors
- refers-to: styles/line.ts :: LINE_STYLE, lineStyleOf, isLineStyle, styledLine, lineGeoms; styles/store.ts :: applyStyle, withLineStyle, styleUse, redrawLinked; styles/kinds.ts :: StampPart, BrushStyle.parts, StyleKind.parts; vbrush/node.ts :: coloredStamps, strokeLook; palette/panel.ts :: partsFromSelection
- kind: rationale
- logged: v0.2.0 · 2026-12-19

M1's request 8: FormMorpheus applies a brush or stamp style to a path's own line and keeps each shape's color in a stamp from the selection; on the library FormMorpheus would lose both. With the stroke kind on, Apply Custom Style on a plain path or compound sets `ext['formvector.lineStyle']` (cleared with no style) and keeps the path: it stays the same editable path, with its fill, for every tool. The engine's new `registerLowering` draws and `lowerDoc` exports it as a group: the path without its stroke items, then the line, as the style's outline along the path or its stamps placed along it. The line is the path flattened at half a point and resampled every half stroke width, so the outline's smoothing does not round a rectangle's corners or push the line out (a first try on the raw anchors did both). Stamp from Selection also stores each shape as a part with its own color (`parts`); a stamp with parts draws each part in its color, on a stroke through the kind's new `render` and on a line through the lowering, and a part without a color takes the line's. Use counts, Select Styled, a style edit and deleting a style include line styles. Off, `applyStyle` and Stamp from Selection do what 0.1.0 did, and a 0.1.0 document has no parts, so FormPath sees no change. Checked in Chrome with the opt-in: hearts follow a rectangle's line, a two-color stamp draws red and blue parts, `docSvg` writes both colors and the line's, clearing the style removes the ext.

### palette/ops.ts · linked palettes extend FormPath's swatches
- refers-to: palette/ops.ts :: paletteFromArt, linkSelection, editLinkedSwatch, deleteSwatchRelink, swatchUse, nodesUsingSwatch
- kind: rationale
- logged: v0.1.0 · 2026-12-19

FormPath already links colors: a global swatch, and `Paint.swatch` on a fill or stroke that uses it, resolved at render. Rather than a second palette, a FormMorpheus palette maps onto that: a linked palette is a color group of global swatches, an entry is one global color or gradient swatch, and an item linked to the entry carries its id. Added what FormPath lacked: a palette made from the selection's own colors with every matching paint linked at once (FormPath's Add Used Colors makes unlinked swatches), linking a selection's fill or stroke to an entry, use counts, Select Linked, editing a gradient entry through to its items, and delete with a choice of what linked items become (keep their color, or link to another entry), as FormMorpheus's Delete Style asks.

### styles/store.ts · custom styles live in the document
- refers-to: styles/store.ts :: addStyle, patchStyle, deleteStyle, applyStyle, styleUse; styles/list.ts :: STYLES_KEY
- kind: rationale
- logged: v0.1.0 · 2026-12-19

FormMorpheus's palette styles beyond a plain color are kinds: brush profiles (Tapered, Rough, Calligraphic, Dashed, Zigzag, Wavy), stamps along the line (Dots along, Stars, Hearts, Leaves, Diamonds, Flowers, Drops, and a stamp taken from the selection) and generated tiles (Checker, Stripes, Dots, Noise). They are kept in `doc.ext['formvector.styles']`, so they save with the document and undo with it. A stroke links to a style by id; editing the style draws every linked stroke again in the same step. A tile style owns a FormPath pattern and its swatch; fills link to it through the pattern, editing the style rewrites the pattern in place and turns the linked paints' angle. FormMorpheus's linear and radial gradient kinds are FormPath's global gradient swatches. FormMorpheus's Sparkles stamp is left out because of FormPath's rule against sparkle star glyphs. A stamp taken from the selection uses the stroke's own color for every shape (FormMorpheus keeps each shape's color), since the stroke is one path.

### palette/panel.ts · the Linked Palette panel
- refers-to: palette/panel.ts :: linkedPalettePanel
- kind: rationale
- logged: v0.1.0 · 2026-12-19

A `PanelModule` whose body is option descriptors, so the host draws it with the option bar renderer and no DOM lives here. Shortcut Alt+Mod+L (free in FormPath). The parameter rows of every style kind are listed once and shown with `when`, because the option bar builds a tool's rows once. Since 0.3.4 the custom styles are in the Style Palette panel (styles/panel.ts); this panel keeps the swatches.

## i18n

### i18n · the palette's names, and the check
- refers-to: palette/panel.ts :: options; palette/ops.ts :: paletteFromArt; i18n/locales/*.json; ../strings.py
- kind: rationale
- logged: v0.3.0 · 2026-12-19

`Palette {0}` and `Gradient {0}` were composed with no row, so a new palette and its gradient swatches were named in English in every language; they are templates now (`vf`) with rows in all 29 tables, and a new custom style's default name uses its kind's translated label. The tables are still kept by hand, but `strings.py --check` now harvests `extras/` and fails on any key missing from a table, a placeholder difference or a missing plural row.

### i18n · Greek, Serbian (Latin), Arabic and Hindi
- refers-to: i18n/locales/el.json, sr-Latn.json, ar.json, hi.json
- kind: rationale
- logged: v0.2.0 · 2026-12-19

FormMorpheus has these four and FormPath does not. Of the 140 keys, FormMorpheus's tables had 94 in each, taken unedited; the other 46 (the tools' full names, the new hints, the Brush Strokes panel and the palette's menu items) were translated by hand with FormMorpheus's terms for brush, stroke, stamp and fill. Every file has every key.

### i18n · the extras' strings
- refers-to: i18n/keys.json, i18n/locales/*.json, i18n/index.ts :: extraStrings
- kind: rationale
- logged: v0.1.0 · 2026-12-19

97 English keys in FormPath's 25 languages. Rows FormMorpheus's vector studio already had for the same English (its own hand translations of these features) were taken first, then FormPath's rows, and the 33 strings neither had were translated by hand, with FormPath's terms for swatch, path, stamp and stroke. Spanish (Mexico) and French (Canada) take the Spain and France rows where their own tables have none.
