# form3d-motion changes

## v0.1.0 · 2026-12-20

- The first motion library for form3d's `frg-motion` (form3d 0.13.0): F3CLIP format 1, F3MAP format 1, F3MIDX format 1.
- `clips/`: the 471 Microsoft Rocketbox animation clips (MIT), 220,611 frames at 30 fps: 326 in place (`clips/static/`), 71 with ground-plane root motion (`clips/xy/`, every walk and run) and 74 with full root motion (`clips/xyz/`, sitting down, standing up, turns, talking on the move), each with its avatar's bind pose and its own bone lengths; the facial bones and the Footsteps dummy left out.
- `maps/rocketbox.f3map`: the Rocketbox skeleton's name map onto frg-motion's slots (pelvis, spine, neck, head, jaw, eyes, clavicles, arms, hands, five fingers, legs, feet and toes).
- `index.f3midx`: every clip's name, file, root motion, category (idle, sit, react, talk, walk, turn, run, pick, gesture, other, stand), performer, frame rate, frames and seconds.
- `convert.py` (standard-library Python, from the neutral JSON intermediate), `pack.py` (checks the intermediate against `motion.json`, converts, packs reproducibly, writes the record; `--check`, `--check --text-only`, `--verify`), `NOTICE.md` with the Rocketbox MIT notice and the change list, the upstream licence file, and the `form3d-motion` workflow that checks pull requests and publishes the tag from a checked draft.
