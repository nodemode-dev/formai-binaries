# formvector changes

## v0.2.0 · 2026-12-19

- A node-kind registry: a new kind of node renders, hit-tests, bounds, clips, transforms, warps and exports as the path its module gives, and Direct Selection edits the path the module names.
- The `stroke` node kind: a brush stroke is a centre line of samples (x, y, pressure) with a size, a thinning, tapers and a brush style, not a dense outline. The Vector Brush draws strokes, the Magnet pulls their samples and adds none, Direct Selection edits their centre line and the segments between its points, and Convert to Path gives the same outline as 0.1.0. A 0.1.0 path that carries `ext['formvector.vbrush']` opens as a stroke. Guide strokes are gap lines, drawn only when the host asks.
- Seams for animating hosts: `replaceDocument`, `commitHook` and the `commit` event, stable point ids (`Anchor.id`, `StrokeNode.ids`, `pointIds`, `keepPointIds`), `LayerNode.clipBelow`, `lowerDoc`, `docSvg`, `migrateDoc`, `convertToPath`.
- Ported from FormMorpheus 0.91.0: the Fill tool that closes gaps between strokes and paths, the Close Gap tool, the Stroke Eraser with its five modes, the Vector Brush's Snap reach, the Brush Strokes panel (Smooth Lines, Thicker, Thinner, Weld, Split, Merge, Convert to Path, Convert to Stroke), and Direct Selection's Falloff, which a host turns on.
- `vectorStrings` and `extraStrings` accept `zh-CN`, `zh-SG`, `zh-TW`, `zh-HK`, `pt` and `no`.
- New strings in all 25 languages.

## v0.1.0 · 2026-12-19

- FormPath 0.73.0's engine, tools, cursors, tool icons and strings as one library, with the kinds each tool acts on, a panel registry, `ext` records on nodes and documents, and the extras from FormMorpheus: the Vector Brush, the Magnet and Linked Palettes with Custom Styles.
