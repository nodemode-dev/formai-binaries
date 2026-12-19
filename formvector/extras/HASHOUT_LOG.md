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
│   ├── node.ts         a stroke as a path node with its centre line in ext, Convert to Path
│   └── tool.ts         the Vector Brush tool
├── magnet/
│   ├── magnet.ts       weights, grab and pull, pure
│   └── tool.ts         the Magnet tool
├── styles/
│   ├── kinds.ts        custom style kinds: brush profiles, stamps, tiles
│   ├── list.ts         the styles stored in doc.ext['formvector.styles']
│   └── store.ts        add, edit, delete, apply; linked redraw
├── palette/
│   ├── ops.ts          linked palettes on FormPath's global swatches
│   └── panel.ts        the Linked Palette panel module
└── i18n/               keys.json, locales/<lang>.json (25 languages), index.ts :: extraStrings
```

## vbrush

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

## magnet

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

A `PanelModule` whose body is option descriptors, so the host draws it with the option bar renderer and no DOM lives here. Shortcut Alt+Mod+L (free in FormPath). The parameter rows of every style kind are listed once and shown with `when`, because the option bar builds a tool's rows once.

## i18n

### i18n · the extras' strings
- refers-to: i18n/keys.json, i18n/locales/*.json, i18n/index.ts :: extraStrings
- kind: rationale
- logged: v0.1.0 · 2026-12-19

97 English keys in FormPath's 25 languages. Rows FormMorpheus's vector studio already had for the same English (its own hand translations of these features) were taken first, then FormPath's rows, and the 33 strings neither had were translated by hand, with FormPath's terms for swatch, path, stamp and stroke. Spanish (Mexico) and French (Canada) take the Spain and France rows where their own tables have none.
