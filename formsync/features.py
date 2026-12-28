"""Sound as eight bands of loudness changes on a 20 ms grid shared by the whole timeline, and reads of short windows."""

from __future__ import annotations

import math

import numpy as np

from .clips import Clip

HOP = 0.02
RATE = 8000
STEP = round(HOP * RATE)
FRAME = 2 * STEP
CHUNK_FRAMES = 1500
EDGES = (150, 300, 500, 800, 1200, 1700, 2300, 3000, 3900)
BANDS = len(EDGES) - 1
SILENT = 1e-4
SLOW_FRAMES = 101
FLOOR = 3e-3
CEILING = 4.0
LEAST_FRAMES = 25

_window = np.hanning(FRAME + 1)[:FRAME].astype(np.float32)
_cuts = [round(edge * FRAME / RATE) for edge in EDGES]


def _padded(samples, count: int) -> np.ndarray:
    x = np.asarray(samples, dtype=np.float32).reshape(-1)[:count]
    if not np.isfinite(x).all():
        x = np.nan_to_num(x, nan=0.0, posinf=0.0, neginf=0.0)
    return x if len(x) == count else np.concatenate([x, np.zeros(count - len(x), np.float32)])


class Sound:
    """One clip's features: `first` is the grid index of its first frame."""

    def __init__(self, clip: Clip):
        self.clip = clip
        self.first = math.ceil(clip.start / HOP - 1e-9)
        last = math.floor((clip.start + clip.duration) / HOP + 1e-9) - 1
        self.count = max(0, last - self.first)
        self.rows = np.zeros((BANDS, 0), np.float32)
        self.loudest = 0.0

    @property
    def silent(self) -> bool:
        return self.loudest < SILENT

    def listen(self, decode, tick) -> None:
        clip = self.clip
        power = np.zeros((BANDS, self.count), np.float32)
        origin = clip.source_in + self.first * HOP - clip.start
        for at in range(0, self.count, CHUNK_FRAMES):
            tick(at / max(1, self.count))
            frames = min(CHUNK_FRAMES, self.count - at)
            need = (frames + 1) * STEP
            x = _padded(decode(clip.id, origin + at * HOP, need / RATE, RATE), need)
            view = np.lib.stride_tricks.sliding_window_view(x, FRAME)[::STEP][:frames]
            self.loudest = max(self.loudest, float(np.sqrt(np.square(view).mean(axis=1).max())))
            spectrum = np.fft.rfft(view * _window, axis=1)
            energy = spectrum.real**2 + spectrum.imag**2
            for band in range(BANDS):
                power[band, at : at + frames] = energy[:, _cuts[band] : _cuts[band + 1]].mean(axis=1)
        if self.count and not self.silent:
            self.rows = _changes(power)


def _changes(power: np.ndarray) -> np.ndarray:
    count = power.shape[1]
    half = SLOW_FRAMES // 2
    low = np.maximum(np.arange(count) - half, 0)
    high = np.minimum(np.arange(count) + half + 1, count)
    for row in power:
        mean = float(row.mean())
        if mean <= 0:
            continue
        level = np.log(row / mean + FLOOR)
        total = np.concatenate([[0.0], np.cumsum(level, dtype=np.float64)])
        level = level - (total[high] - total[low]) / (high - low)
        spread = float(level.std())
        row[:] = np.clip(level / spread, -CEILING, CEILING) if spread > 1e-3 else 0.0
    return power


class Unit:
    """Clips that move as one (a group, a single clip, or the reference), with their features on one grid."""

    def __init__(self, sounds: list[Sound]):
        self.sounds = sounds
        self.heard = [s for s in sounds if not s.silent and s.rows.shape[1] >= LEAST_FRAMES]
        self.start = min(s.clip.start for s in sounds)
        self.first = min((s.first for s in self.heard), default=0)
        end = max((s.first + s.count for s in self.heard), default=0)
        if len(self.heard) == 1:
            self.rows = self.heard[0].rows
            self.mask = np.ones(self.rows.shape[1], np.float32)
        else:
            self.rows = np.zeros((BANDS, end - self.first), np.float32)
            self.mask = np.zeros(end - self.first, np.float32)
            for s in self.heard:
                at = slice(s.first - self.first, s.first - self.first + s.count)
                self.rows[:, at] += s.rows
                self.mask[at] += 1
            self.rows /= np.maximum(self.mask, 1)
            self.mask = np.minimum(self.mask, 1)
        self.energy = np.square(self.rows).mean(axis=0) if len(self.mask) else self.mask

    def read(self, decode, at: float, seconds: float, rate: int) -> tuple[np.ndarray, float]:
        """Samples from timeline time `at`, and the exact time of the first one. The clip that covers most of the
        window is read, always on its own sample grid, so an app never has to round a start."""
        count = round(seconds * rate)

        def covered(s: Sound) -> float:
            return min(at + seconds, s.clip.start + s.clip.duration) - max(at, s.clip.start)

        return self._from(max(self.heard, key=covered).clip, decode, at, count, rate)

    def gathered(self, decode, at: float, count: int, rate: int) -> tuple[np.ndarray, float]:
        """Like read, with every clip of the unit that sounds there, for a search rather than a measurement: clips
        that start between samples are off by up to half a sample."""
        out = np.zeros(count, np.float32)
        for sound in self.heard:
            if sound.clip.start < at + count / rate and sound.clip.start + sound.clip.duration > at:
                x, _ = self._from(sound.clip, decode, at, count, rate)
                out += np.where(out == 0, x, 0)
        return out, at

    @staticmethod
    def _from(clip: Clip, decode, at: float, count: int, rate: int) -> tuple[np.ndarray, float]:
        begin = round((clip.source_in + at - clip.start) * rate)
        exact = begin / rate - clip.source_in + clip.start
        low = max(begin, math.ceil(clip.source_in * rate - 1e-6))
        high = min(begin + count, math.floor((clip.source_in + clip.duration) * rate + 1e-6))
        out = np.zeros(count, np.float32)
        if high > low:
            out[low - begin : high - begin] = _padded(decode(clip.id, low / rate, (high - low) / rate, rate), high - low)
        return out, exact
