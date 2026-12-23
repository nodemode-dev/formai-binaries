# form3d-groom changes

## v0.2.1 · 2026-12-22

- 24 hairstyles. Five of 0.2.0's 29 are taken out until they can be made convincing: two braids, curly top with faded sides, shoulder-length waves, A-line bob and the layered shag.
- Short cuts (buzz, crew, textured crop, undercut, side-part taper) carry 200 to 240 strands per square centimetre with wider preview fibres and little clumping, so the scalp is evenly covered.
- Slicked back falls straight down the back of the head with a short nape; long and shoulder-length styles lie flatter at the root (less volume and lift), and long curls start their coil further from the scalp.
- The rounded afro is even all round, without the crown whorl that bunched it, at 160 strands per square centimetre (its tight coils need 128 points a strand, so 300 took too much memory).
- The blunt bob's fringe reaches the temples.
- Near-black long straight hair and the low ponytail are a shade lighter, and the high ponytail is brown, so their strands show.
- Needs form3d 0.16.0's `frg-groom`. The 12 brow and 8 lash styles are unchanged as data.
- Every kept style was rendered front and back on the MPFB2 head (the low ponytail before its pigment changed), and a sample of them on the MHR head, with form3d-view 0.16.0 and looked at.

## v0.2.0 · 2026-12-21

- The library redone for form3d 0.16.0's `frg-groom` (still `.fgroom` format 1; the styles need frg-groom 0.16.0 to read as intended): every hairstyle sets its strand density per square centimetre at the scalp (160 to 300, the render target), its clumps, clump profile and sub-clumps, and curly and wavy styles where the curl starts and how flat it is; curls keep their length, so curly lengths grew.
- 29 hairstyles: new long layers, high bun, two braids and two-strand twists; locs as plied ropes; a rounder afro; top knot replaced by the high bun. Every style the round's quality bar names is here: buzz, crew, textured crop, side-part taper, slicked back, blunt bob, wavy lob, shoulder-length straight, shoulder-length waves, long straight, long layers, long curls, high ponytail, high bun, low bun, two braids, rounded afro, short coils, two-strand twists, shoulder locs, pixie, undercut, mid-length curtain bangs and mullet, with A-line bob, curly top with faded sides, long waves, layered shag and low ponytail.
- The 12 brow and 8 lash styles are unchanged as data; with frg-groom 0.16.0 they also grow as strands and are darker at the same melanin.
- Every hairstyle rendered front, side and back on the MHR and MPFB2 heads with form3d-view 0.16.0 and looked at.

## v0.1.0 · 2026-12-21

- The first style library for form3d's `frg-groom` (form3d 0.10.0), `.fgroom` format 1.
- 26 hairstyles as recipes across length and texture: buzz cut, crew cut, side-part taper, pixie with swept fringe, textured crop, slicked back, curly top with faded sides, undercut, short coils, blunt bob with bangs, A-line bob, mid-length curtain bangs, rounded afro, mullet, wavy lob, shoulder-length straight, shoulder-length waves, layered shag with curtain bangs, shoulder locs, long straight, long waves, long curls, high ponytail, low ponytail, low bun and top knot. Each grows on any MHR or MPFB2 head, with its edit records (trim stagger on four styles).
- 12 brow styles (natural, straight, soft arch, high arch, bold, thin, feathered, angular, rounded, tapered, sparse, bushy) and 8 lash styles (natural, long, short, curled, dramatic, sparse, wispy, straight).
- `hair.json`, `brows.json` and `lashes.json` (the styles as text), `groom.json` (version, format, reader), `pack.py` (checks every style, writes one `.fgroom` per style and `library.json`, packs reproducibly, writes the record; `--check`), `NOTICE.md`, `LICENSE`, and the `form3d-groom` workflow that checks pull requests and publishes the tag.
