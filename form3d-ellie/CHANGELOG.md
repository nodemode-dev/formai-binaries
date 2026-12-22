# form3d-ellie changes

## v0.1.0 · 2026-12-21

- Ellie from Blender Studio's Sprite Fright (CC-BY) as two rigged GLB files, with her ponytail and with short hair: 504 bones, 39 clips, baked textures, from the owner's conversion.
- Her clothes are separate named parts an app may hide, swap, edit or replace. Under them her body mesh has a plain, closed bodysuit surface, which the original lacks; her look with the clothes on is unchanged.
- `index.json`: credit, garments with their body regions, parts, clips with categories, height, and a bone map onto frg-motion's slots.
- Materials whose textures are solid are drawn solid; the conversion had marked all of them blended.
- Every clip sets all it must: a full pose or the idle can follow any clip without a reset. The conversion had left out what stays at the default, so Waving played after Scared kept its bent chest.
