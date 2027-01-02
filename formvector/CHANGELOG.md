# formvector changes

## v0.10.0 · 2027-01-02

No name or signature an app uses has changed; what is new is optional.

- **A ruler guide moves where it is pressed, also over an object.** Before, the Selection and Direct Selection tools took the object under the guide. The handles of the selection still come first, a click on a guide without a drag selects the object under it, and a guide that has not moved leaves no step to undo.
- **One click of the Eyedropper takes the color of a picture.** The same for a gradient mesh and for an object with no fill and stroke of its own. Before, only a press and drag did; a click gave the selection an empty fill.
- **The Gradient panel is laid out anew:** Fill and Stroke with Swap, the type and the stroke mode as icons, Edit Gradient, presets, Method, Angle and Aspect, and for the chosen stop its Location, Opacity, color and hex value. A click on the ramp applies a gradient where there is none.
- **An eyedropper beside the color of a gradient stop,** and of a freeform point, takes a color from anywhere in the window.
- For hosts: `pickFromWindow()` gives the color of the next click, `sampleThrough(element)` keeps an overlay out of color samples, `PropertiesHost.sections` adds an app's own parts to Properties, `newDocument` takes `background`, `bleed` and `rasterPpi` (`NewDocOptions`), and a tool may have `grips(ctx, p)`, which says that a press takes one of its handles.

## v0.9.1 · 2027-01-01

- **The stroke of a group can be changed.** Weight, Cap, Corner, Align Stroke, Dashed Line, Arrowheads and Profile change the group's own stroke where it has one, and the strokes inside it where it has none, and the Stroke panel and Properties show what they change. Before, they read one and changed the other, so a value went back at once. The same for the fill, Swap, Default, width profiles, the gradient on a stroke, and a targeted layer.
- **A group's own fill and stroke are drawn on type too,** along the outlines of the letters, on the canvas and in SVG. Before, only paths took them, so a group of text looked as if it had none. Saved documents with such a group show it now.
- Choosing a width profile for a group no longer adds a black stroke of 1 pt to it.
- Stroke options that type cannot take (all but its weight and color) are dimmed while only type is selected.
- **Number fields in the panels follow the arrow keys.** Before, the object changed while the field kept its old number, and leaving the field could bring the old value back. Steps start from a number just typed, and quick ones are all counted.
- `docSvg` writes a group's own fills and strokes.
- For hosts: `strokeOf(node)` and `fillOf(node)` give what an object shows, `hasOwn(node, kind)` and `drawsOwn(node)` say whether a group has a fill or stroke of its own and draws it, `ownArt(node)` is what those run along, and `onlyType(node)` is true where only type would take a stroke (`engine/own-paint.ts`).

## v0.9.0 · 2026-12-29

- **A fill reaches the middle of its lines.** The Fill tool ends an area on the path each line runs along. Before, it ended just inside the ink, and a gap opened between line and fill when the two were stretched, squashed or drawn thinner. Two areas that share a line meet on it. Fills in saved documents keep the edge they have.
- The Fill tool also fills a shape that runs over the edge of the artboard, counts the shapes the Blob Brush paints as lines, and takes a line with width points as wide as it is drawn.
- **The Blob Brush has the options of the Vector Brush:** Preset, Brush Style, New Style, Steadying, Smoothing, Taper, Auto Close, Auto Fill and Snap. It keeps its own settings and starts as it always painted, with one width and the rest off. The fill of Auto Fill goes under the line, or becomes one with it when both have the same color.
- Auto Fill turns Auto Close on, and turning Auto Close off turns Auto Fill off, since only a closed line has an inside.
- A line that is a painted shape (the Blob Brush, Draw as Paths, Convert to Path) and the fill inside it are picked together by the Selection tool, as a brush stroke and its fill are.
- **A stroke with width points keeps its Cap and Corner.** Round, Square and Butt caps and Miter, Round and Bevel corners hold wherever the Width tool adds a point, in exports, with a gradient on the stroke, and with Outline Stroke. Before, every cap became flat and every corner narrow. A sharp turn no longer cuts a hole in the line.
- For hosts: `lineBrush` and `addLineBrush` in `extras/vbrush/tool.ts` make a tool with the Vector Brush's options, and `brushInHand(engine)` is the one whose options show. A painted line is marked with `ext['formvector.ink']`, which older versions ignore. `saveBrushSettings` is gone; no app used it.

## v0.8.0 · 2026-12-28

No name or signature an app uses has changed; what is new is optional.

- Undo after typing in two texts takes back only the last one; before, it emptied both. The same for the colors of two gradient mesh points, two settings of the Style Palette and two entries of the Linked Palette.
- Art pasted into another document brings the pictures inside symbols and masks, the patterns of type, the textures and map art of 3D objects, graph designs and custom styles along. Before, they were missing, and FormPath could not save the document.
- Simplify keeps arcs curved and corners sharp, and changes a path only when that takes anchors away. Before, an arc of two anchors became a straight line and a rectangle a blob.
- Outline Stroke and Offset Path keep circles and other round shapes in place, within about a tenth of a point where the offset is no larger than the shape. Before, the outline of a circle could be more than a point off, and that of a very small one could vanish.
- Clean Up removes stray points, unpainted objects and empty type, among the objects it is given. Clip shapes, parts of live objects, guides, text wrap shapes, threaded frames, objects that a variable or an export asset names, and hidden or locked art stay. Before, it did nothing and reported success.
- The Inside drawing mode draws inside the selected shape, which keeps its look; everything drawn until the mode changes goes into the same clip group. A line picked with the fill inside it counts as one shape. Before, new art landed beside the shape.
- New artboards and their copies, layers, patterns, brushes, brush styles, graph designs, data sets, linked palettes, width profiles and perspective presets are offered a name that is free. Before, it could be one that was taken after a delete, and Export for Screens then left an artboard out.
- A copied Interlace keeps its weave, a copied Shaper Group its colors, and text frames that are threaded and copied together stay threaded.
- 3D effects on type keep every color of the text, and so does Create Outlines when the app hands over its outlines in runs; before, every letter took the first color.
- A Repeat Grid scales its gaps and turns, mirrors and shears in place; before, the gaps kept their size and a rotated block jumped away. A part-circle radial repeat keeps its arc when it is mirrored. Grids in saved documents draw as before.
- A clip group with a stroked clip shape keeps the outer half of that stroke when it has opacity or an effect, and its preview bounds include it.
- For hosts: `engine.createOutlines` also takes runs `{ d, style }` (`OutlineRun`, what `textOutlineRuns` gives), and more than one run becomes a group with a compound path for each. `engine.edit` takes a `mergeKey`, so an edit merges only into a step for the same thing. `cleanDoc(doc, ids?)`, `cloneNodes`, `relink`, `freeName`, `docUses` and `drawInside` are there to use. `ClipboardData` may hold `designs`, and `registerClipboardExt`'s `collect` gets the art the copied nodes use beside the nodes. A turned grid has an `xf` in its spec, which older versions ignore and draw straight.
- **A whole editor in one call.** `openVectorEditor` opens the tools, the option bar, the Stage, Layers and color in a host's own element, with SVG in and out, so an app that is not a vector app can edit vector artwork. FormVis and FormDesign use it.
- FormPath's SVG reader and writer are in the library, in `io/`. A gradient that mirrors or repeats keeps doing so when an SVG is opened, and a mesh in an SVG has no white lines in other readers.
- **Gradient meshes are smooth** at any zoom and opacity. Round shapes stay round and corners stay sharp. The library's SVG includes meshes, and Add Mesh Line works anywhere on a large mesh.
- The Gradient tool paints a stroke even over a freeform fill, reaches into groups, and has a hint of its own for strokes. A radial gradient's Aspect shows on the canvas, and dithered gradients no longer repeat on wide strokes.
- Editing a global swatch reaches type, masks, symbols and patterns, and deleting one keeps the tints. Changing the stops of a linked gradient swatch takes effect.
- Pattern swatches show the pattern's own layout and spacing.
- Fresco, Glowing Edges, Plastic Wrap and other gallery effects look the same at every zoom and export size.
- Make Interlace weaves at once where objects cross more than once.
- Smooth reaches every corner of a closed path.
- Alt with a click on a layer's row selects its art. Locking an object in Layers deselects it.

## v0.7.0 · 2026-12-27

- **Handles that go together.** With points picked, the option bar of Direct Selection, the Lasso and the Anchor Point tool has **Handles**: **Straight** takes both handles off, **Mirrored** keeps them opposite and as long as each other, **Asymmetric** keeps them in one line with lengths of their own, and **Detached** lets each go where it likes. It works on several points at once, and a point that had no handles gets some to pull.
- A double-click on a point with Direct Selection takes its handles off, or gives a straight one mirrored handles.
- What is set stays: a drag of a handle or of a curve, a move, a turn, Reverse and a saved document all keep it. Alt-drag still parts the two handles.
- **Points and handles are larger** and easier to take: a point is 9 pixels wide where it was 6, a handle 8 where it was 5 and with a light edge, and a press within 9 pixels takes one where it had to be within 5. Where points lie close together on the screen their squares are smaller, so they do not run into each other. A host's own `anchorUi.scale` still multiplies all of it.
- A press takes the point or handle nearest to it. It took the first one in reach, so a short handle could keep its own point from being picked.
- A handle no longer jumps to the pointer when a drag begins beside its middle.
- A drag of a curve keeps smooth ends smooth. Before, it broke the line at both of its points; Alt does that now.
- For hosts: `Anchor.mirror`, with `smooth`, marks mirrored handles; `jointOf(anchor)` names a point's joint, `engine.pickedJoint()` that of the picked points and `engine.setJoint(joint)` sets it. `nodeTol` in `tools/util.ts` is the reach of a press. `transformAnchor` and `reversePath` keep `smooth: false`.

## v0.6.2 · 2026-12-26

- **A line is as wide all round** in an app that shows the drawing stretched, as FormMorpheus does inside a block with unequal scales. The line was stretched with the drawing: an oval's was thick at the top and thin at the sides, and it changed as the oval was turned. This holds for plain, dashed, tapered, gradient and brush lines, Vector Brush strokes, onion skins of the host, and the line while it is drawn.
- The Blob Brush, the Path Eraser, and Draw as Paths and Convert to Path of the Vector Brush keep the width you see in such a view. The ring at the pointer is round for every tool that draws a line, and keeps the stretched shape for the erasers that cut an area.
- A click on a line in such a view hits the line you see.
- **The Mirror effect** draws the whole mirrored half in exports and wherever the picture is drawn without the graphics card. It was cut off at the edge of the original.
- For hosts: `RenderContext.pen` and `HitOpts.pen`, from `penFor(matrix)` in `engine/pen.ts`; `Engine.pen` has it for the view given to `setShown`. `penBounds` is the box of what an object paints with it.

## v0.6.1 · 2026-12-26

- **The Blob Brush, Pencil and Paintbrush no longer shoot lines across the canvas.** On a short, nearly straight stretch with a sharp end, the smoothing could give a curve that went out far and came back between two points.
- **The Pencil starts where you press.** It jumped to the edge or the middle of another object, and pink guides stood on the canvas while the line was drawn.
- **A turn keeps the size and the shape** in an app that shows the drawing stretched, as FormMorpheus does inside a block with unequal scales. Rotate, Reflect, the corner handles and Free Transform work in what you see there. Before, a drawing got wider or narrower as it was turned.
- **The turning point stays where it is** while a drawing is turned, sized or slanted, and with Undo and Redo. It moved a little with every turn.
- Rotate and Shear in Properties go round the turning point when you have moved it.
- The ring at the pointer that shows a line's width has the line's shape in a stretched view.
- For hosts: `Engine.setShown` takes the matrix the document is shown with; the kit's Stage calls it. `selectionFrame` also gives `to` and `from`, the axes of the turned box.

## v0.6.0 · 2026-12-25

- **Brushes of your own.** The Paintbrush's option bar has **New Brush** and **Brush Options**. Both show a picture of the brush that follows every setting. A scatter, art or pattern brush is made from the selected artwork, and a Vector Brush stroke counts as artwork now.
- **My Brushes** keeps a brush for every document: the Paintbrush's Brush list has it from then on. Keep in My Brushes, in both forms, puts a brush there and takes it out.
- The Vector Brush's option bar has **New Style**: a kind, its settings beside a picture of the line, and a name. It starts from the style in use. Selection stamp makes a brush of the selected artwork.
- **My Styles** keeps a brush style for every document. The Brush Style list has them, and the Style Palette shows them and has Keep in My Styles.
- **A line and the fill inside it are picked and moved together.** The Selection tool picked them one at a time, so moving a filled brush shape left half of it behind. Direct Selection and Group Selection still pick one part. A color then goes to the right part, and Properties shows both as one Shape. A double-click on a fill that several lines enclose picks it with those lines.
- The Fill tool gives a Pencil, Paintbrush or Pen line that runs all round the area the fill as its own, so the two are one object.
- **Close Gap** finds the ends of Pencil, Paintbrush and Pen lines. It found those of the Vector Brush alone, and not the two ends of one line close to each other.
- **Fill gaps** closes openings that look small on the screen when the view is zoomed out. On a 4K canvas even Large gaps closed next to nothing. An area that is closed already fills as before.
- The Fill tool says so when no fill color is chosen; it did nothing.
- The Vector Brush's **Brush Style** list has the built-in styles from the start: Tapered, Rough, Calligraphic, Dashed, Zigzag, Wavy, Dots along, Stars, Hearts, Leaves, Diamonds, Flowers, Drops and Mixed shapes. It held only Plain until a style was made in the Style Palette, so two apps, or two documents, could show very different lists. The first stroke adds its style to the document, in the same undo step.
- The Vector Brush shows the chosen style while the line is drawn, and **Draw as Paths** keeps it; both used the plain line.
- The Paintbrush's Brush list shows Basic, not an empty box, in a document that does not have the brush chosen in another.
- A double-click in the middle of a selected group opens the group; it went to the turning point there.
- For hosts, in the kit: `BrushesPanel`, FormPath's Brushes panel; `BrushLibraryMenu`, the Brush Libraries menu, given how to read and write a brush file; Delete Brush in the Brush Libraries panel for libraries of the person's own; and a `picture` field for `askForm`. `hostToolCommands` runs `brush-new`, `brush-options` and `brush-style-new`. A host with a `toolHost.run` of its own has to give those three commands.
- For hosts, in `motion/keys`: a key may carry `loop`, and `evalChannel` then plays the stretch before it again until the next key: `repeat`, `add` (every pass starts where the last one ended) or `pingpong`, from the first key, from `back` frames before the key or from the fixed frame `from`. `loopAt` and `loopStart` read a loop for keys that hold something else than a number. A key without `loop` is read as before.
- For hosts: `addNodes` takes `first`, a change to the document made ahead of the nodes in the same undo step. `defaultBrushes` is in `engine/starter-brushes.ts`, which loads no path engine, so an app that makes its documents itself can start them with the same brushes; `engine/brushes.ts` still exports it. `brushFrom` and `brushWith` give a brush without adding it.

## v0.5.0 · 2026-12-24

- Pencil, Paintbrush and Blob Brush show the line as it will be while it is drawn: its width, its color, its brush and its smoothing. Before, a thin line stood in for it until release. A ring of the line's width shows at the pointer.
- A small box shows where a line will start or end on another line. One **Snap** setting (Off, Low, Medium, High) is shared by the Vector Brush, Pencil, Paintbrush, Eraser and Stroke Eraser and starts at Low. It replaces the Vector Brush's Snap reach, which started at Off and whose choice is not carried over. With Off, no box shows and nothing is pulled.
- The Eraser and the Stroke Eraser erase while the pointer drags, with a ring of their size at the pointer. One drag is one undo step, and Escape puts the drawing back.
- The Eraser cuts brush strokes too; before, it cut paths and shapes only. With nothing selected it leaves nothing selected, so the next drag erases everything it crosses again.
- Every drag is quicker in a drawing with many paths.
- The Path Eraser skips nothing on a quick move, and goes on into the pieces it has just made.
- **Select by** Rectangle or Freehand on the Selection and Direct Selection tools. Freehand draws a loop: Shift adds and Alt takes away. **Include Intersection**, on the Selection tool, also picks what the loop only touches.
- A selected Vector Brush stroke shows its centre line on the canvas, and its points when Direct Selection picks them.
- Shift with a second Lasso loop on the same path keeps the points picked before.
- A closed Pencil or Paintbrush line is no longer dented beside its start.
- The Paintbrush's Brush list shows Basic when no brush is chosen; it was empty.
- The right-click menu of the Layers panel and the canvas has **Delete**, last in the list. A host with a `delete` command of its own runs that.
- With several objects selected, Properties says how many ("3 Objects"); it read "{0} Objects". The same for the name offered for a new width profile and the note after saving one.
- Whole Lines on the Stroke Eraser finds a straight stroke crossed anywhere along its length, not only near its points.
- For hosts: a tool may have `continues(ctx, p)`, which says that a press goes on with work that is there and starts no new mark; `engine.selectWhere(test, mode, deep)` picks by any test; `fitCurve` takes the directions at the two ends; `StrokeItem.brushSeed` keeps a bristle brush's hairs in place.
- `snapEnd` and `snapEnds` are gone from `extras/vbrush/snap.ts`; `nearestEnd` in `tools/snap-ends.ts` takes their place.

## v0.4.0 · 2026-12-22

- `motion/`: the easing curves, keyed values, playback clock and timeline scale FormMorpheus's timelines run on, as a module of their own with no drawing engine, no paper and no DOM behind it.
- `fx/`: FormMorpheus's effect registry with 21 effects (Drop Shadow, Glow, color correction, Vignette, Pixelate, Directional and Radial Blur, Chroma and Luma Key, Chromatic Aberration, Mirror, Ripple, Halftone, Outline, Gradient Map, Glitch, Kaleidoscope, Hue Shift, Unsharp Mask, Gaussian Blur, Color Filter) and the pixel filters under them, for any app. `onEffect` hands an app every effect, so it can give each one a keyframe lane.
- The engine, the tools and the UI kit are as in v0.3.7.

## v0.3.7 · 2026-12-22

- Clicks on a clipping mask pick what is drawn there. The mask's line, which is drawn over the clipped art, is picked across its whole width; before, its inner half picked the hidden art under it and its outer half picked nothing.
- A mask on top of its art no longer catches clicks with a fill that is not drawn.
- A layer clipped to the layer below is picked only where it shows.
- A line more than 80 pt wide is picked out to its edge.
- `setDrawStyles` also takes a function, asked for each object drawn with the style id, the object and where it uses the style (`'line'`, `'fill'` or `'brush'`), so a host can draw two objects that share a style in different ways. A list works as in v0.3.6. `drawStyleById` takes the object and the use after the id.

## v0.3.6 · 2026-12-21

- `setDrawStyles(list)`, `drawStyles()` and `drawStyleById(doc, id)`: a host can draw a document with its own copy of the custom styles, matched by id, without touching the document. FormMorpheus uses it for Line boil keys, where every Start key carries the whole Style Palette.
- With no list set (the default), every stroke, line and fill draws as in v0.3.5.

## v0.3.5 · 2026-12-21

- A Rive-style clipping mask for hosts that set `engine.clipStyle = 'under'`: the bottom object clips the objects above it, its fill draws under them and its stroke over them, and it keeps its paint, so Release gives every object back whole. Make Clipping Mask (Ctrl+7) and the Layers panel's clipping mask button both make it, so the two no longer disagree.
- `clipUnder` on clip groups and clipping layers, and `clipIndexOf` and `clipParts` to find the clipper of either kind. Rendering, bounds, hit testing, outlines, SVG export and group effects all follow it.
- The default `'top'` keeps the Illustrator clipping mask FormPath has always had.

## v0.3.4 · 2026-12-20

The first release after v0.3.2: v0.3.3's changes below were merged but never published, so v0.3.4 carries them too.

- The Style Palette panel (Alt+Mod+Y): the document's brush, stamp and pattern styles as thumbnails, as FormMorpheus 0.90.0's Palette showed them, and every kind under New Style, where a click makes a style and gives it to the selection. Apply to Stroke, Apply to Fill and Remove from Fill; the Linked Palette keeps the swatches.
- Stamp styles get the settings of Moho's Stroke Brushes: Size variation and Variation scale, Angle jitter, Angle drift, Hue drift, Brightness drift, Pressure sets opacity, Merge overlaps, One shape per stamp and Random order, and a Mixed shapes kind. With the new settings at their defaults, every stroke draws as before.
- Line boil and Boil every (frames) on stamp styles, for a host with a timeline (`enableLineBoil`, `setBoilFrame`); a stamp style stays put from frame to frame otherwise.
- A stamp style on a fill covers the shape with its stamps, in the fill's color, clipped to the shape.
- The option bar's `tiles` kind, a grid of thumbnail buttons; a registered panel's hidden rows stay hidden in a kit host, and its checkbox rows start with the box.
- A registered panel's option labels keep one line (Brush Strokes, Linked Palette): the slider gives way instead, so German "Dünnste Stelle" and Russian "Размер штампа" no longer wrap.
- The Layers panel's clipping mask button works on a sublayer, not only on a top-level layer.
- The Warp effects' names are written out (`WARP_LABELS`), so the Effect menu's Warp items and the shortcut lists are translated in all 29 languages.

## v0.3.3 · 2026-12-20 (not published; in v0.3.4)

- Form Patterns, a pattern library under Patterns beside Dots and Grids and Basic Lines: FormMorpheus 0.90.0's Checker, Stripes, Dots and Noise as pattern swatches at their old defaults.
- FormPath's Properties, Transform and Stroke panels are in the kit, so FormMorpheus's Vector Studio has the same ones: `PropertiesPanel`, `TransformPanel`, `ShapeFields`, `StrokePanel` and the added width profiles (kept as `<prefix>widthProfiles`, which is FormPath's own key). `PropertiesHost.has` leaves out Quick Actions an app cannot run, and `document: false` replaces the Document part for an app without documents of its own.
- The moved panels are translated in all 29 languages, including the reference point's nine buttons and the dash and gap fields, which FormPath showed in English.
- The Transform fields fit a 3840-pixel movie's values.

## v0.3.2 · 2026-12-19

- A dimmed tool's hint (its tooltip and the option bar's note) is whole in every language: the kinds it acts on are plural nouns translated in all 29 languages and listed the language's way (`Intl.ListFormat`), after a colon in a whole sentence, so Japanese, Korean and Arabic read naturally.
- `vlist` joins words the way the current language lists them; the Edit Toolbar's tool names and Document Info's name lists use it.
- `describePaint` describes gradients and patterns in the app's language, the stops joined by an arrow.
- The kit fills a template from the library's own row when it has one, so an app's partial pattern match no longer translates a sentence piece by piece.

## v0.3.1 · 2026-12-19

- The canvas readouts (W, H, D, X and Y while drawing, resizing, measuring and in Perspective Selection) in all 29 languages, W and H with the letters FormPath uses in each (German B and H, Russian Ш and В, French L and H), and laid out by each line's direction, so they read right in Arabic.
- The kit's tool flyouts, its hidden-tools menu and the floating rail's dock target follow the rail's side in right-to-left languages and stay inside the window.
- One shortcut formatter, `keyLabel` (exported from the kit): modifier names in the app's language (German Strg and Umschalt) and the symbols on macOS, in every kit tooltip and flyout.
- Segment tabs keep their labels on one line in every language: they tighten, then shorten with an ellipsis, only when the labels do not fit.
- The Layers panel's kind names (Rectangle, Compound Path, Type), the swatch kinds in tooltips, `[None]` and `[Registration]`, ASE files' unnamed groups and swatches and the graph dialogs' notes in the app's language; `strings.py` also harvests the kit's `t` literals.
- The point map no longer interpolates across a whole stroke when a resample keeps only the end points' ids (Smooth Lines on an erased, split or welded stroke): each new point comes from its nearest old segment.
- `iconButton` and `fmtNum` exported from `@formai/vector/ui/kit`.

## v0.3.0 · 2026-12-19

- The UI kit (`ui/kit/`, `@formai/vector/ui/kit`, `kit` on the root): the one DOM layer FormPath and FormMorpheus build their vector UI from. The tool rail with FormPath's one-or-two-columns chevron, families in rows, the menus' more-below fade and pill, and floating as a panel that docks back to its spot; the option bar with the reason and a Convert button when the tool in use cannot act on the drawing; the Stage on its own view (FormPath) or as an overlay on any host matrix (FormMorpheus); the text editor; Color, Swatches, Gradient, Swatch Libraries with ASE in and out, Brush Libraries, Pattern Options, Linked Palette and Brush Strokes with their hints; the form dialog, Color Picker, Width Point Edit, Graph Data, Graph Type, Column, Marker and Design, and the Perspective Grid dialogs; pattern swatches drawn by the library's renderer; and the Layers panel with FormPath's right-click layer menu, so FormMorpheus's Objects panel has it too.
- One host interface, `KitHost` and `installKit`: icons, strings (the library's tables when the app has no row), the storage prefix, the app's dialog shell and popup menu, its dropdown, notices and file saving, fonts, the canvas seam, commands that run ahead of the kit's own, and optional hooks. No kit file imports anything outside the library.
- `ui/kit/kit.css` in the archive, scoped with `:where(.cv-kit)` and built on `--kit-*` tokens that fall back to the design tokens both apps share; z-index only from the host's scale.
- Every string the library makes at run time goes through a template (`vt`, `vf`, `vn`, `vtx`, `useVectorLanguage`), with plural forms by `Intl.PluralRules`; hints that put an English verb into a sentence are whole sentences per tool.
- All 29 languages complete, including the 752 engine-only strings Greek, Serbian (Latin), Arabic and Hindi lacked and every kit string; `strings.py --check` fails on any gap, placeholder difference or missing plural form, in the extras' tables too.
- Every commit reports which points were added and dropped and where they came from (`PointMap`), so hosts keep point keys across split, simplify, smooth, weld, erase, Add and Delete Anchor and Convert.
- Tools no longer edit hidden or locked layers and objects; the Artboard tool leaves such art in place.
- Convert to Path keeps a closed stroke's hole and gives a styled stroke's drawn outline (brush profile, stamps, colored stamps as a group).
- `docSvg` writes text.
- Copy and paste carry the custom styles of the copied strokes and paths (`registerClipboardExt`).
- The engine, tools and extras make no DOM call; canvases come from `setCanvasFactory`.
- New graphs and default names (layers, artboards, data sets, patterns, brushes, copies) are named in the current language.
- The actions in the other workflows are pinned by SHA.

## v0.2.0 · 2026-12-19

- A node-kind registry: a new kind of node renders, hit-tests, bounds, clips, transforms, warps and exports as the path its module gives, and Direct Selection edits the path the module names.
- The `stroke` node kind, opt-in with `registerExtras(icons, { strokeKind: true })` or `setStrokeKind(true)`: a brush stroke is a centre line of samples (x, y, pressure) with a size, a thinning, tapers and a brush style, not a dense outline. With it on, the Vector Brush draws strokes, the Magnet pulls their samples and adds none, Direct Selection edits their centre line and the segments between its points, Convert to Path gives the same outline as 0.1.0, and a 0.1.0 path that carries `ext['formvector.vbrush']` opens as a stroke. Without it, the Vector Brush, Direct Selection and a 0.1.0 document behave exactly as in 0.1.0, and every stroke action works on 0.1.0's brush path (`brushIn`, `brushOut`). Guide strokes are gap lines, drawn only when the host asks.
- Line styles and colored stamps, from FormMorpheus, with the stroke kind on: a brush or stamp style drawn on a plain path's own line (`ext['formvector.lineStyle']`), and stamps made of several shapes that keep each shape's color (`BrushStyle.parts`). `registerLowering` and a kind's `render` draw and export them as groups while the path stays editable.
- Seams for animating hosts: `replaceDocument`, `commitHook` and the `commit` event, stable point ids (`Anchor.id`, `StrokeNode.ids`, `pointIds`, `keepPointIds`), `LayerNode.clipBelow`, `lowerDoc`, `docSvg`, `migrateDoc`, `convertToPath`.
- Ported from FormMorpheus 0.91.0: the Fill tool that closes gaps between strokes and paths, the Close Gap tool, the Stroke Eraser with its five modes, the Vector Brush's Snap reach, the Brush Strokes panel (Smooth Lines, Thicker, Thinner, Weld, Split, Merge, Convert to Path, Convert to Stroke), and Direct Selection's Falloff, which a host turns on.
- `vectorStrings` and `extraStrings` accept `zh-CN`, `zh-SG`, `zh-TW`, `zh-HK`, `pt`, `no`, `sr` and `sr-Latn-RS`.
- Greek, Serbian (Latin), Arabic and Hindi: the tools', panels' and extras' strings, from FormMorpheus's tables and by hand. Engine-only strings in those four fall back to English.
- Rows in all 29 languages for the tool names the registry composes (`Symbol Shifter Tool`, `Bar Graph Tool` and the rest), checked by `strings.py --check`.
- `registerExtras()` with no options registers the 0.1.0 set; `{ set: 'all' }` adds the ported tools and the Brush Strokes panel.
- New strings in all 29 languages.

## v0.1.0 · 2026-12-19

- FormPath 0.73.0's engine, tools, cursors, tool icons and strings as one library, with the kinds each tool acts on, a panel registry, `ext` records on nodes and documents, and the extras from FormMorpheus: the Vector Brush, the Magnet and Linked Palettes with Custom Styles.
