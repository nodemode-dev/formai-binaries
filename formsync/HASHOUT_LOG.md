# HASHOUT_LOG · formsync

Living context log for `formsync/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
formsync/
├── __init__.py          the public names, FORMSYNC_VERSION
├── clips.py             Clip, Options, Match, Report, Cancelled, REASONS
├── engine.py            the whole job: groups, order, confidence, drift
├── features.py          loudness changes in eight bands on one grid; reads of short windows
├── coarse.py            pieces against every lag, then a vote for a line
├── sweep.py             six lively seconds along the whole of the other sound
├── fine.py              the phase transform, between samples
├── fit.py               the straight line that outliers do not bend
├── install/formsync.py  the setup script an app copies to setup/formsync.py
├── pack.py              the archive, the record, SHA256SUMS, release notes
├── records/             formsync-<version>.json
├── LICENSE, THIRD-PARTY-NOTICES.txt, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the library as a whole · what the two older engines gave; what was measured
- clips.py · speed is 1 + ppm, not its inverse; reasons are keys
- engine.py · one line for a group; the ladder of evidence; what confidence is; matching outwards; when drift is not reported
- features.py · changes of loudness, not loudness; reads on the sample grid
- coarse.py · a vote over sparse peaks
- sweep.py · why loudness is not enough for a short clip
- fine.py · one loud event is not a match; faint frequencies; between samples
- pack.py · modules at the top of the folder

## the library as a whole

### what the two older engines gave
- refers-to: coarse.py; fine.py
- kind: decision
- logged: v0.1.0 · 2026-12-26

FormCut's `multicam_sync.py` correlated loudness envelopes over the first 120 seconds and moved whole tracks; FormWav's `sync.py` was a port with GCC-PHAT behind it, two seconds of reach and 120 seconds of listening. Kept: the two stages, the phase transform, and the rule that among equal places the nearest wins, since recorders were started within moments of each other. Changed: every clip by itself, its whole length, windows spread along it, and a line through the windows. The weighting is the phase transform of Knapp and Carter (IEEE Transactions on Acoustics, Speech and Signal Processing 24(4), 1976).

### what was measured
- refers-to: engine.py
- kind: proof
- logged: v0.1.0 · 2026-12-26

With throwaway scripts on generated speech-like sound (syllables of voice and noise, silence between) and programmed music, at 48 kHz. The recorders' clocks were simulated by a windowed sinc, the microphones by random filters, 200 to 6,000 Hz limits, a reverberant tail and white noise.

| Case | Result |
| --- | --- |
| Clean clips of 1 to 40 seconds, one with its polarity turned over | offset within 0.01 microseconds |
| 20 minutes, clocks of 40, -23.18, 416 and 0 ppm, different microphones, noise 10 to 0 dB under the sound | offset within 3 microseconds, drift within 0.007 ppm |
| An hour, -55 ppm, a different microphone, noise 6 dB under | 4 microseconds, -55.002 ppm; with an unrelated hour beside it 49 seconds and 214 MB at the most, SciPy and the test itself included |
| Speech in a room, 20 seconds in 240, noise 10 dB under to 6 dB over | 36 of 36 |
| The same, 6 seconds; 2 seconds | 36 of 36; 21 of 36, the rest left alone |
| Programmed music, 20 and 40 seconds in 240 | 23 of 24, one put on another bar at 0.41 |
| The same, 2 and 6 seconds | 2 of 24, the rest left alone |
| 960 clips of unrelated speech, 200 of unrelated speech and music | none matched |
| Silence, dither, noise | none matched |
| A chain of three clips, a cut take in a group at 100 ppm, starts between samples, several reference clips | offset within 0.01 microseconds |

Not measured: real recordings, sound over 50 metres apart, a recorder that drops samples in the middle.

## clips.py

### speed is 1 + ppm, not its inverse
- refers-to: Match.speed
- kind: decision
- logged: v0.1.0 · 2026-12-26

The plan's contract C1 says that `drift_ppm` is how much faster the clip's clock ran and that the app sets its speed to `1 / (1 + drift_ppm / 1e6)`. The two do not go together where speed 2 plays a clip in half its time, as in FormCut and FormWav: a fast clock writes too many samples, the file is too long, and it has to play faster. `drift_ppm` keeps the contract's meaning, `1 / (1 + ppm / 1e6)` is the factor on its length, and `Match.speed` gives the speed, so that no app has to work out the sign.

### reasons are keys
- refers-to: REASONS
- kind: decision
- logged: v0.1.0 · 2026-12-26

Both apps are translated, so `reason` is a key and `REASONS` its English. A failed `decode` leaves its message in `detail` and that clip unmatched; the others go on.

## engine.py

### one line for a group
- refers-to: _Job.item, Unit
- kind: decision
- logged: v0.1.0 · 2026-12-26

A group is one recorder: a cut take, or a picture with its sound. Its clips are heard as one unit, so a short or silent piece moves with the rest. With drift reported each clip's start is read from the same line and the offsets differ slightly, because the pieces get shorter by their speed: with one offset for all, pieces that touched would come apart by 24 ms after ten minutes at 40 ppm. Without drift the offset is the same for all.

### the ladder of evidence
- refers-to: _Job.compare, _Job.agree, _Job.certain, _Job.loudness
- kind: decision
- logged: v0.1.0 · 2026-12-26

A place is accepted on waveforms when several windows agree on a lag within what a clock could do, or one window stands far out, and the more the coarse pass or the sweep already says, the less is asked of the windows. The numbers come from pairs of unrelated clips: the loudness score of an unrelated pair stayed under 4.5, with a second place at 0.79 of the best or more in 95 of 100, while 10 seconds at 10 dB under the noise scored 6 and more with a second place under half. When a room or a microphone has scrambled the phases, loudness alone places a clip only above 6.5 and only if no second place comes near; it says `loudness-only`, never above 0.6.

### what confidence is
- refers-to: _Job.measure
- kind: decision
- logged: v0.1.0 · 2026-12-26

A scale, not a probability: 0.3 for a place whose windows only just stand out, rising to 1 with the share of windows that agree and how far their peaks stand out. A single window is worth 0.9 at most and is taken down when the sweep found another place nearly as good. Exact repeats halve it. So a clean match reads 0.8 to 1 and a true match under heavy noise 0.4 to 0.6, both over the default floor of 0.25.

### matching outwards
- refers-to: _Job.place
- kind: decision
- logged: v0.1.0 · 2026-12-26

Every clip is compared with the reference first, those left over with the clips just placed, and so on, so a direct match always wins over one through another clip. The chain multiplies the clocks and takes the lower confidence. It reports a drift only when every link has one, since otherwise it would be the drift against the clip between.

### when drift is not reported
- refers-to: _Job.measure, Options.drift_min_seconds
- kind: decision
- logged: v0.1.0 · 2026-12-26

At least three windows, first to last over `drift_min_seconds`, and a slope known to a few ppm. Recorders differ by some tens of ppm: the LibriWASN set measured its devices within 24 ppm of a sound card and cites a range of -40 to 416 ppm for phones and audio devices (arXiv 2308.10682). At 20 ppm a two minute clip slips by 2.4 ms, so for shorter ones the place in the middle is what counts and that is what `offset` gives.

## features.py

### changes of loudness, not loudness
- refers-to: _changes
- kind: decision
- logged: v0.1.0 · 2026-12-26

The logarithm of each band's energy, less its mean over two seconds, scaled band by band. A steady hum, a microphone's colour and a level drop out; what is left is the rhythm of the event, which both recorders share. The score divides by the energy that met at that lag, so a short overlap is not favoured.

### reads on the sample grid
- refers-to: Unit.read
- kind: decision
- logged: v0.1.0 · 2026-12-26

A clip may start between samples. The window is read from a whole sample of its source and the true time of its first sample is kept, so an app's rounding of `at` never reaches the result.

## coarse.py

### a vote over sparse peaks
- refers-to: candidates
- kind: decision
- logged: v0.1.0 · 2026-12-26

One correlation of two whole hours would smear by 1.5 seconds at 416 ppm. Pieces of about 60 seconds smear by less than two steps. Keeping only the 48 best lags of each piece and voting for lines keeps the memory small: the full table of an hour would be 64 rows of 360,000 lags. At most 64 pieces, spread evenly.

## sweep.py

### why loudness is not enough for a short clip
- refers-to: sweep, Piece
- kind: decision
- logged: v0.1.0 · 2026-12-26

The rhythm of two seconds occurs by chance somewhere in four minutes; its waveform does not. So the liveliest 6 seconds of any clip that is short, or that loudness leaves in doubt, go through the whole of the other sound at 8 kHz. All such clips share one read. The level is evened over 0.1 seconds first, or the loudest moments of a 65 second block would decide.

## fine.py

### one loud event is not a match
- refers-to: carried
- kind: decision
- logged: v0.1.0 · 2026-12-26

Of 960 unrelated clips about a dozen were matched on a peak 8 to 15 deviations high before this: one syllable in each window that happened to resemble the other. Phase weighting makes this likelier, as it lets the loudest moment set every frequency. `carried` splits the window into 30 ms moments and asks whether they agree: in unrelated pairs the figure stayed at 4.0 or less, in 8 seconds of shared sound it is 6.3 and more in 95 of 100, with noise up to twice the level. The peak is scaled by it below 4.5.

### faint frequencies
- refers-to: flattened
- kind: decision
- logged: v0.1.0 · 2026-12-26

Pure phase weighting gives a band that a codec or a microphone has emptied the same say as the voice. Anything 60 dB under the window's mean power fades out.

### between samples
- refers-to: phase_lag, stretched
- kind: decision
- logged: v0.1.0 · 2026-12-26

A parabola over three samples of a whitened peak is off by up to a twentieth of a sample, so the peak is rebuilt at 65 points from 49 samples first. At 416 ppm the sound slides 54 samples within one window, which would wipe out the treble; the window is therefore read through a 32 point sinc at the drift found by the pass before.

## pack.py

### modules at the top of the folder
- refers-to: packed
- kind: decision
- logged: v0.1.0 · 2026-12-26

The setup script unpacks the archive's top folder as `backend/vendor/formsync`, so that folder has to be the package itself. `pack.py` therefore names what stays out, and the modules avoid the names of the standard library, since `python3 formsync/pack.py` puts this folder first on the path.
