# formvector changes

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
