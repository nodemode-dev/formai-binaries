# HASHOUT_LOG · frg-face

Living context log for `crates/frg-face/`. The crate came from FormRig unchanged (see form3d's own log); this file holds the reasons for what form3d added to it. Newest entry first.

## src/landmarks.rs

### the pieces of a mesh found once
- refers-to: src/landmarks.rs :: geometric_with
- kind: decision
- logged: v0.19.0 · 2027-01-01

For every part that is skin or hair, `geometric_with` worked out the pieces and the world positions of that part's whole mesh. Hair made of hundreds of locks in one mesh is hundreds of parts, so one character of 1.1 million triangles took 11 seconds here. Both are kept for each mesh now: 0.7 seconds, and the same places to the bit.

## src/eyes.rs

### why here, and what it depends on
- refers-to: src/eyes.rs; src/lib.rs :: EyeMotion, EyeSettings, EyeFrame, EyeState, EYE_CHANNELS
- kind: decision
- logged: v0.8.0 · 2026-12-21

The full-scope plan (section 3) puts eye motion in `frg-face`. It is a new module only: no existing function, type or format of the FormRig crate changed (law 7), and it uses glam and serde, which the crate already had. The crate keeps FormRig's version (0.17.1), which `frg-core` reports as `ENGINE_VERSION`; the pack version carries the change. It has no notion of a mesh or a body: it emits angles and channel weights, and `frg-facesolve`'s face rig turns them into MHR expression weights and eye joint rotations.

### determinism without a clock
- refers-to: src/eyes.rs :: Rng, EyeMotion::advance, extend_holds, extend_micros, extend_blinks, trim
- kind: decision
- logged: v0.8.0 · 2026-12-21

The caller advances the generator by elapsed seconds; nothing reads a clock (law 4). The PRNG is SplitMix64 (Steele, Lea and Flood, "Fast splittable pseudorandom number generators", OOPSLA 2014), seeded once and split into three streams (gaze, micro-saccades, blinks) plus the fixed phases of the slow waves, so a change in one stream does not shift the others. Idle motion is a pure function of time given the events: holds (a saccade into a fixation or look-away, then the hold), micro-saccade events and blink events are generated in time order as time passes, and every output is evaluated from them, so the same seed gives the same motion whether the time is advanced in one step or a thousand (checked: 600 s at 1/240 s against irregular 3 to 14 ms steps, zero difference in every channel). The lid lag reads the gaze at an earlier time from the kept history (one second) instead of running a filter, for the same reason, and micro-saccades older than six decay times are left out of the sum exactly (not just trimmed), so trimming never changes a value. Follow mode reacts to the target the app gives at each step, so it depends on those samples; its pursuit is an exact exponential step, which does not depend on the step size for a still target.

### the constants and where they come from
- refers-to: src/eyes.rs :: SACCADE_BASE_S, SACCADE_PER_DEG_S, profile, blink_closure, EyeSettings::default
- kind: decision
- logged: v0.8.0 · 2026-12-21

Ours, chosen from the published physiology and tuned by reading the numbers of 600 s runs. Saccade duration is linear in amplitude (the main sequence: Bahill, Clark and Stark, "The main sequence, a tool for studying human eye movements", Math. Biosci. 1975; Carpenter, "Movements of the Eyes", 1988, about 2 to 3 ms per degree plus 20 to 30 ms): 25 ms plus 2.7 ms per degree, which gave peak velocities near 500 deg/s for the largest look-aways, inside the published range. The position profile is the minimum-jerk polynomial (Flash and Hogan 1985) on a time warp that moves the velocity peak earlier for large saccades (skew 0.6 at 40 degrees), as recorded saccades do. Fixations last 1.0 to 3.2 s and look-aways 0.4 to 1.4 s with a 25 % chance after a fixation, at 6 to 18 degrees (vertical part 0.6 of the horizontal), and fixation points scatter 1.2 degrees (0.84 vertically) about the authored direction; conversational gaze studies (for example Lee, Badler and Badler, "Eyes Alive", SIGGRAPH 2002) report holds of this order. Micro-saccades every 0.3 to 1.1 s, 0.08 to 0.35 degrees, a 20 ms rise and an exponential return with a 0.3 s time constant, each biased back toward the fixation by the offset still standing (Martinez-Conde, Macknik and Hubel, Nat. Rev. Neurosci. 2004, for rate and size). Drift is three sines per axis at 0.05 to 0.5 Hz summing to 0.15 degrees. Blinks: a gap of 1.8 s plus an exponential with mean 2.4 s, capped at 7.5 s (13.9 full blinks per minute in the check run, inside the 12 to 20 of spontaneous blink rates), 9 % doubles 0.16 to 0.28 s apart, 20 % partial at 0.45 to 0.8 closure, and a blink with 45 % chance at the start of any saccade over 20 degrees (gaze-evoked blinks, Evinger and others, Exp. Brain Res. 1994). The lid closes in 90 ms on a decelerating curve, holds 30 ms and opens over 220 ms on a long tail ((1 - r)^2.2), after Evinger, Manning and Sibony, "Eyelid movements", IOVS 1991. The lower lid's squeeze is 0.28 of the blink 40 ms late. The upper lid follows the vertical gaze 20 ms late and the lower lid 50 ms late (lid-eye coordination, Becker and Fuchs, Exp. Brain Res. 1988). The pupil oscillates by two sines (hippus, 0.08 to 0.4 Hz) of 0.025 and narrows by up to 0.06 for a near target, clamped to the eye material's dilation range 0.85 to 1.2. Follow mode: a catch-up saccade when either eye is more than 1.5 degrees off the target, otherwise pursuit with an 80 ms time constant; micro-saccades and drift at half size.

### lid_relax fades out in a blink (P-017)
- refers-to: src/eyes.rs :: EyeMotion::frame
- kind: fix
- logged: v0.15.0 · 2026-12-21

`lid_widen` and `upper_lid_up` were already scaled by (1 - blink), `lid_relax` was not, so a fully closed lid still carried about 0.1 of the relax shape on top of the closing shape (round 4's replay, unit eye-motion, cases 1 to 8: 0.09 to 0.11 at lid_close 1). Now relax is scaled the same way: 0.000 at every full blink of the eight replayed runs, with blink statistics unchanged (same draws, the channel is only an output).

### the twelve channels
- refers-to: src/eyes.rs :: EYE_CHANNELS, EyeMotion::frame
- kind: decision
- logged: v0.8.0 · 2026-12-21

Our ids, in a fixed order: look_left, look_right, look_up, look_down (the gaze as a fraction of the range, 35 degrees sideways, 25 up, 30 down), lid_close (the blink plus 0.3 of the downward gaze), lid_widen, lid_relax, lower_lid_up (the lagged squeeze, squint, cheek and upward gaze), lower_lid_down (0.35 of the downward gaze), cheek_lift, squint_inner, upper_lid_up (0.55 of the upward gaze, closed by the blink). Left is the character's left (+X), matching frg-body. The four slow channels (widen, relax, squint, cheek) are the settings' levels with a 15 % slow wobble, so an app sets a mood and the generator keeps it alive. The yaw and pitch of each eye and the pupil scale ride beside the channels, for eye geometry on joints and for the eye material.

### patent note
- refers-to: src/eyes.rs :: EyeMotion::follow
- kind: decision
- logged: v0.8.0 · 2026-12-21

Not one of the plan's section 6 areas, checked anyway on Google Patents on 21 December 2026. US 9,786,082 ("Avatar eye control in a multi-user animation environment", priority 2007, shown active to 2028) claims autonomous gaze control that identifies a moving object in a modelled scene, tests whether it is in the avatar's field of view, changes the probability of looking at it, and sets how long that holds from the object's size. This generator does none of that: the app names the one target to follow, there is no scene, no field-of-view test, and no probability or duration tied to an object. The idle model is built from the physiology papers above. This is an engineering record, not legal clearance.
