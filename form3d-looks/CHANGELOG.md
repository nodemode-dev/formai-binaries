# form3d-looks changes

## v0.1.0 · 2026-12-20

- The first look data pack, baked by form3d's `frg-look` (form3d 0.11.0) from `looks.json`: six seamless skin detail tiles (`face-fine`, `face-coarse`, `nose-oily`, `body`, `aged`, `dry`; height, normal, cavity and roughness, 512 pixels across 40 to 60 mm), three pore sets and three fine-line sets, eleven makeup masks on the face chart, the pigment table (melanin, eumelanin share, epidermis, blood and oxygenation to linear sRGB and ACEScg), the spectral table, the curvature lookup for raster skin preview and the iris palette, with `catalogue.json` describing every file.
- `pack.py` (runs frg-look's bake example, packs reproducibly, writes the record; `--check`), `NOTICE.md` with the published methods cited and the hemoglobin table that is not used, and the `form3d-looks` workflow that checks pull requests and publishes the tag.
