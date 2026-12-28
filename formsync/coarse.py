"""Where one unit may lie against another: 60 s pieces matched over every lag, then a vote for the line through them."""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from .features import BANDS, HOP, Unit

PIECE_FRAMES = 3000
MOST_PIECES = 64
PEAKS = 48
LEAST_FRAMES = 75
STEEPEST = 6e-4
APART = 0.3


@dataclass
class Line:
    """The other unit's time is t + lag + slope * (t - middle)."""

    lag: float
    slope: float
    middle: float
    score: float
    swept: bool = False
    unique: bool = False
    rival: float = 0.5

    def at(self, t: float) -> float:
        return self.lag + self.slope * (t - self.middle)


class Listener:
    """The fixed side of many comparisons; keeps its transforms."""

    def __init__(self, unit: Unit):
        self.unit = unit
        self.size = 0

    def prepare(self, frames: int) -> None:
        size = 1 << (len(self.unit.mask) + frames).bit_length()
        if size == self.size:
            return
        self.size = size
        self.rows = [np.fft.rfft(row, size) for row in self.unit.rows]
        self.energy = np.fft.rfft(self.unit.energy, size)
        self.mask = np.fft.rfft(self.unit.mask, size)

    def scores(self, rows: np.ndarray, energy: np.ndarray) -> np.ndarray:
        """One standard score per lag: element i puts the piece's first frame on this unit's frame i - len + 1."""
        frames = rows.shape[1]
        self.prepare(frames)
        total = sum(mine * np.conj(np.fft.rfft(row, self.size)) for mine, row in zip(self.rows, rows))
        product = np.fft.irfft(total, self.size)
        spread = np.fft.irfft(self.energy * np.conj(np.fft.rfft(energy, self.size)), self.size)
        shared = np.fft.irfft(self.mask * np.conj(np.fft.rfft(np.ones(frames, np.float32), self.size)), self.size)
        order = np.arange(-frames + 1, len(self.unit.mask)) % self.size
        product, spread, shared = product[order], spread[order], shared[order]
        enough = shared >= min(LEAST_FRAMES, 0.8 * frames) - 0.5
        found = np.zeros(len(order))
        if not enough.any():
            return found
        floor = 1e-3 * float(spread.max()) + 1e-9
        found[enough] = product[enough] / np.sqrt(np.maximum(spread[enough], floor) * BANDS)
        usual = 1.4826 * float(np.median(np.abs(found[enough])))
        return found / max(usual, 1.0)


def _pieces(unit: Unit) -> list[tuple[int, int]]:
    found = []
    for sound in unit.heard:
        parts = max(1, round(sound.count / PIECE_FRAMES))
        cuts = np.linspace(0, sound.count, parts + 1).astype(int) + sound.first - unit.first
        found += [(int(a), int(b)) for a, b in zip(cuts[:-1], cuts[1:]) if unit.energy[a:b].any()]
    if len(found) > MOST_PIECES:
        found = [found[i] for i in np.linspace(0, len(found) - 1, MOST_PIECES).round().astype(int)]
    return found


def _peaks(scores: np.ndarray) -> np.ndarray:
    inner = scores[1:-1]
    tops = np.flatnonzero((inner > 2.0) & (inner >= scores[:-2]) & (inner > scores[2:])) + 1
    if len(tops) > PEAKS:
        tops = tops[np.argpartition(scores[tops], -PEAKS)[-PEAKS:]]
    return tops


def candidates(listener: Listener, unit: Unit, low: float, high: float, check, most: int = 6) -> list[Line]:
    """The likeliest lines, best first, no two within 0.3 s; lags outside low..high seconds are not considered."""
    fixed = listener.unit
    middles, lags, weights, owners, spans = [], [], [], [], []
    for a, b in _pieces(unit):
        check()
        scores = np.concatenate([[0.0], listener.scores(unit.rows[:, a:b], unit.energy[a:b]), [0.0]])
        tops = _peaks(scores)
        lag = (tops - 1 - (b - a) + 1 + fixed.first - a - unit.first) * HOP
        keep = (lag >= low - HOP) & (lag <= high + HOP)
        lags.append(lag[keep])
        weights.append(scores[tops[keep]])
        owners.append(np.full(int(keep.sum()), len(spans)))
        spans.append((a + unit.first, b + unit.first))
        middles.append((a + b) / 2 * HOP + unit.first * HOP)
    if not spans or not sum(len(x) for x in lags):
        return []
    lag, weight, owner = np.concatenate(lags), np.concatenate(weights), np.concatenate(owners)
    centre = np.array(middles)
    middle = float(centre.mean())
    arm = centre - middle
    span = float(np.ptp(centre))
    slopes = np.arange(-1, 2) * 0.0 if span == 0 else np.linspace(-STEEPEST, STEEPEST, 2 * int(np.ceil(STEEPEST * span / (2 * HOP))) + 1)
    slopes = np.unique(slopes)
    base = float(lag.min()) - STEEPEST * span - 2 * HOP
    bins = int((float(lag.max()) + STEEPEST * span + 2 * HOP - base) / HOP) + 3
    rough = []
    for slope in slopes:
        votes = np.bincount(((lag - slope * arm[owner] - base) / HOP).round().astype(int), weight, bins)
        votes[1:-1] = votes[:-2] + votes[1:-1] + votes[2:]
        best = np.argpartition(votes, -min(16, bins))[-min(16, bins):]
        rough += [(float(votes[i]), base + i * HOP, float(slope)) for i in best if votes[i] > 0]
    covered = np.concatenate([[0.0], np.cumsum(fixed.mask)])
    lines = []
    for _, at, slope in sorted(rough, reverse=True)[:256]:
        away = np.abs(lag - at - slope * arm[owner])
        near = np.flatnonzero(away <= 1.6 * HOP)
        if not len(near):
            continue
        order = near[np.argsort(-weight[near])]
        _, first = np.unique(owner[order], return_index=True)
        chosen = order[first]
        heard = 0
        for index, (a, b) in enumerate(spans):
            shift = round((at + slope * arm[index]) / HOP) - fixed.first
            left, right = np.clip([a + shift, b + shift], 0, len(fixed.mask))
            heard += covered[right] - covered[left] >= 0.5 * (b - a)
        heard = max(1, heard, len(chosen) if len(chosen) < 3 else 0)
        score = float(weight[chosen].sum()) / heard**0.5
        x, w = arm[owner[chosen]], weight[chosen]
        x0, y0 = np.average(x, weights=w), np.average(lag[chosen], weights=w)
        spread = float((w * (x - x0) ** 2).sum())
        tilt = float((w * (x - x0) * (lag[chosen] - y0)).sum() / spread) if len(chosen) >= 4 and spread else slope
        tilt = float(np.clip(tilt, -STEEPEST, STEEPEST)) if len(chosen) >= 4 else 0.0
        lines.append(Line(float(y0 - tilt * x0), tilt, middle, score))
    kept: list[Line] = []
    for line in sorted(lines, key=lambda one: -one.score):
        if all(abs(line.lag - other.lag) > APART for other in kept):
            kept.append(line)
        if len(kept) == most:
            break
    return kept
