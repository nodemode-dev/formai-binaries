# form3d-groom changes

## v0.1.0 · 2026-12-21

- The first style library for form3d's `frg-groom` (form3d 0.10.0), `.fgroom` format 1.
- 26 hairstyles as recipes across length and texture: buzz cut, crew cut, side-part taper, pixie with swept fringe, textured crop, slicked back, curly top with faded sides, undercut, short coils, blunt bob with bangs, A-line bob, mid-length curtain bangs, rounded afro, mullet, wavy lob, shoulder-length straight, shoulder-length waves, layered shag with curtain bangs, shoulder locs, long straight, long waves, long curls, high ponytail, low ponytail, low bun and top knot. Each grows on any MHR or MPFB2 head, with its edit records (trim stagger on four styles).
- 12 brow styles (natural, straight, soft arch, high arch, bold, thin, feathered, angular, rounded, tapered, sparse, bushy) and 8 lash styles (natural, long, short, curled, dramatic, sparse, wispy, straight).
- `hair.json`, `brows.json` and `lashes.json` (the styles as text), `groom.json` (version, format, reader), `pack.py` (checks every style, writes one `.fgroom` per style and `library.json`, packs reproducibly, writes the record; `--check`), `NOTICE.md`, `LICENSE`, and the `form3d-groom` workflow that checks pull requests and publishes the tag.
