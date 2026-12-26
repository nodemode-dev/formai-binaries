# formsync

`formsync` lines up separately recorded clips by their sound: two cameras and a recorder at one event, or several people's takes of one session. It looks at every clip by itself over its whole length, gives its place to a fraction of a sample, measures how fast its clock ran against the reference, and says how sure it is. FormCut and FormWav share it. It is a Python package that needs only NumPy (1.26 or later), and it is published like the other sets in this repository, as a release archive each app downloads and checks against a SHA-256 record it carries.

| Tag | Assets |
| --- | --- |
| `formsync-<version>` | `formsync-<version>.tar`, `formsync-<version>.json` (the record), `SHA256SUMS` |

A published tag is never replaced; a change goes out as a new version.

## Use

```python
import formsync

def decode(clip_id, at, seconds, rate):
    """Mono float32 at `rate`, from `at` seconds into the clip's source. A short answer counts as silence after it."""

clips = [
    formsync.Clip("camera-a", start=0.0, duration=3600.0),
    formsync.Clip("camera-b", start=0.0, duration=1200.0, source_in=4.5, group="b"),
    formsync.Clip("recorder", start=10.0, duration=3580.0),
]
report = formsync.analyse(clips, ["camera-a"], decode, formsync.Options(), progress=None, cancelled=lambda: False)
for match in report.items:
    if match.matched:
        ...  # new start = old start + match.offset; speed = match.speed when drift_ppm is not None
```

| In | Meaning |
| --- | --- |
| `Clip(id, start, duration, source_in=0.0, group="")` | Seconds. `start` is the place on the timeline. Clips with the same `group` move together |
| `reference` | The ids that stay where they are. They may be several clips, such as every clip of one track |
| `decode(clip_id, at, seconds, rate)` | `at` is in the clip's source, with `source_in` already added. It is asked for 8,000 and for `Options.rate`. Every `at` falls on a sample of that rate, apart from the first listening pass |
| `Options(reach=None, min_confidence=0.25, drift=True, drift_min_seconds=120, rate=48000)` | `reach` is the furthest a clip may move, in seconds; `None` looks everywhere |
| `progress(done, clip_id)` | `done` runs from 0 to 1 |
| `cancelled()` | Asked often. When it answers True, `analyse` raises `formsync.Cancelled` |

`report.items` holds one `Match` for each clip that is not in `reference`, in the order given; `report.by_id()` has them by id.

| `Match` | Meaning |
| --- | --- |
| `matched` | False leaves the clip where it is, with `offset` 0 |
| `offset` | New start minus old start, in seconds |
| `confidence` | 0 to 1. A clip below `Options.min_confidence` is not matched |
| `drift_ppm` | How much faster the clip's clock ran than the reference's, in parts per million, or None when it was not asked for or could not be measured |
| `drift_confidence` | 0 to 1, from how many of the measured places lie on one straight line and how well they fix its slope |
| `speed` | The playback speed that takes the drift out: `1 + drift_ppm / 1e6` |
| `reason` | One of the keys of `formsync.REASONS`, for the app to translate; `REASONS` has each one in English |
| `through` | The clip it was matched through, when it does not match the reference itself |
| `detail` | What `decode` raised, when it did |

**Speed.** A clock that runs fast writes more samples in the same time, so its file plays too long. It is put right by playing it faster, at `match.speed`, which makes it `1 / speed` as long. With a drift reported, `offset` puts the clip's own start right, so that the rest follows at that speed. Without one, it puts the middle of the shared stretch right.

**Groups.** The clips of a group are heard as one recording and get one place. Without a drift they all get the same offset. With one, each start is taken from the same line, so the pieces of a cut recording still meet after every piece plays at `speed`.

## Reasons

`matched`, `through`, `loudness-only` (its rhythm fits but its waveform does not, so it is right to about 20 ms), `repeats` (several places fit equally; the nearest was taken), `with-group` and `with-reference` go with a matched clip. `weak-match`, `no-match`, `silent`, `too-short`, `unreadable` and `no-reference` go with one that is not.

## How it works

1. **Listening** (`features.py`). Each clip is read once, 30 seconds at a time, at 8 kHz, and kept as the changes of loudness in eight bands, 50 times a second. An hour takes about 6 MB.
2. **The coarse pass** (`coarse.py`). Pieces of about a minute are matched at every lag. A vote then finds the line that the pieces lie on, for clocks up to 600 ppm apart, so a long take that drifts by a second and a half is still found.
3. **The sweep** (`sweep.py`). For a clip under 10 seconds, or one the coarse pass cannot place, the liveliest 6 seconds are looked for along the whole of the other sound.
4. **The fine pass** (`fine.py`). Each likely place is checked with the phase transform in windows that do not share their sound, at 8 kHz and then at `Options.rate`, with the drift found so far taken out. The peak is placed between samples. Either polarity counts.
5. **The line** (`fit.py`). The lags from up to 14 places give the offset and the drift. A few wrong ones do not bend it.

A clip that does not match the reference is then compared with the clips that did, and so on outwards.

## What to expect

Measured on generated sound (`HASHOUT_LOG.md` has the cases): places within 5 microseconds and drift within 0.01 ppm over 20 minutes, with noise as loud as the sound and different microphones. A clip shorter than about 5 seconds in much noise may be left unmatched. Sound that repeats exactly, such as a programmed loop, cannot tell one repeat from the next; a short clip of it is left alone or gets a low confidence, and a longer one can land on another bar. The offset is where the sounds meet, so a microphone 34 metres further away is a tenth of a second late, and that is part of it.

## Layout

| Path | What it is |
| --- | --- |
| `__init__.py` | The public names and `FORMSYNC_VERSION` |
| `clips.py` | `Clip`, `Options`, `Match`, `Report`, `Cancelled`, `REASONS` |
| `engine.py` | The whole job: groups, order, confidence |
| `features.py`, `coarse.py`, `sweep.py`, `fine.py`, `fit.py` | The steps above |
| `install/formsync.py` | The setup script an app copies to `setup/formsync.py` |
| `pack.py` | Packs the archive from a commit and writes the record, `SHA256SUMS` and the release notes |
| `records/formsync-<version>.json` | The record of each version |
| `HASHOUT_LOG.md`, `CHANGELOG.md` | Why things are the way they are; what each version changed |

## In an app

1. Copy `install/formsync.py` to `setup/formsync.py` and the record to `backend/formsync.json`, and add `backend/vendor/formsync/` to `.gitignore`.
2. `python3 setup/formsync.py` downloads the pinned archive, checks its SHA-256 and unpacks it to `backend/vendor/formsync/`. If the hash differs, nothing is installed. `--check` exits 1 unless the installed copy matches the pin. It needs Python 3.12, or an earlier one whose `tarfile` has the `data` filter.
3. `FORMSYNC_ARCHIVE=/path/to/formsync-<version>.tar` uses a local archive instead, still checked against the pin.
4. Put `backend/vendor` on `sys.path`, or import it as a subpackage: the modules import each other relatively.

## Cutting a new version

1. Change the source on a branch, set `FORMSYNC_VERSION` in `__init__.py`, and add a `CHANGELOG.md` and a `HASHOUT_LOG.md` entry.
2. Commit, then run `python3 formsync/pack.py`. It packs the committed tree, writes `records/formsync-<version>.json` and puts the archive in `formsync/dist/`. Commit the record last, as `chore(release): formsync <version>`.
3. Open a pull request. The `formsync` workflow checks the record against a fresh pack.
4. After the merge, push the tag `formsync-<version>` on the merge commit. The workflow publishes the archive, the record and `SHA256SUMS`, and refuses if that release exists.
5. Copy the record into each app (`backend/formsync.json`) through a pull request.

## Licence

Apache-2.0 (`LICENSE`). The first versions of the loudness and fine passes come from FormCut and FormWav, the same owner. NumPy (BSD-3-Clause) is installed by the app and is not inside the archive.
