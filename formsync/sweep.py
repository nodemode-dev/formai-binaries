"""One short piece looked for along the whole of another unit's sound, for clips whose loudness alone says too little."""

from __future__ import annotations

import numpy as np

from .features import HOP, RATE, STEP, Unit
from .fine import spectrum_band, taper

BLOCK = 1 << 19
EVEN = 800
APART = 2400
TOPS = 4


def _evened(x: np.ndarray) -> np.ndarray:
    total = np.concatenate([[0.0], np.cumsum(np.square(x, dtype=np.float64))])
    at = np.arange(len(x))
    low, high = np.maximum(at - EVEN, 0), np.minimum(at + EVEN, len(x))
    level = np.sqrt((total[high] - total[low]) / (high - low))
    return x / (level + 0.05 * np.sqrt(total[-1] / len(x)) + 1e-9)


class Piece:
    def __init__(self, sound: np.ndarray, start: float):
        self.start = start
        self.count = len(sound)
        band = spectrum_band(BLOCK, RATE)
        shape = np.conj(np.fft.rfft(taper(_evened(sound)), BLOCK))
        size = np.abs(shape)
        self.shape = band * shape / (size + 1e-6 * float(size.mean()) + 1e-30)
        self.found: list[tuple[float, float]] = []

    def meet(self, spectrum: np.ndarray, at: float, there: np.ndarray, low: float, high: float) -> None:
        hop = len(there) * STEP
        values = np.fft.irfft(spectrum * self.shape, BLOCK)[:hop]
        usual = 1.4826 * float(np.median(np.abs(values[::STEP][there])))
        if usual <= 0:
            return
        lag = at - self.start
        first = max(0, int(np.ceil((low - lag) * RATE)))
        last = min(hop, int(np.floor((high - lag) * RATE)) + 1)
        part = np.abs(values[first:last]) / usual
        for _ in range(TOPS):
            if not len(part):
                break
            top = int(np.argmax(part))
            if part[top] <= 0:
                break
            self.found.append((float(part[top]), lag + (first + top) / RATE))
            part[max(0, top - APART) : top + APART] = 0

    def best(self) -> list[tuple[float, float]]:
        kept: list[tuple[float, float]] = []
        for height, lag in sorted(self.found, reverse=True):
            if all(abs(lag - other) > APART / RATE for _, other in kept):
                kept.append((height, lag))
        return kept[:TOPS]


def sweep(unit: Unit, pieces: list[Piece], limits: list[tuple[float, float]], decode, check) -> None:
    """Every piece against the whole unit, block by block; piece.best() then holds (height, lag) pairs."""
    if not pieces:
        return
    longest = max(piece.count for piece in pieces)
    hop = (BLOCK - longest) // STEP * STEP
    start = unit.first * HOP - longest / RATE
    end = (unit.first + len(unit.mask)) * HOP
    for index in range(int(np.ceil((end - start) * RATE / hop))):
        check()
        at = start + index * hop / RATE
        frames = round(at / HOP) - unit.first + np.arange(hop // STEP)
        inside = (frames >= 0) & (frames < len(unit.mask))
        there = np.zeros(len(frames), bool)
        there[inside] = unit.mask[frames[inside]] > 0
        if there.sum() < 25:
            continue
        x, exact = unit.gathered(decode, at, BLOCK, RATE)
        if not x.any():
            continue
        spectrum = np.fft.rfft(_evened(x), BLOCK)
        size = np.abs(spectrum)
        spectrum /= size + 1e-6 * float(size.mean()) + 1e-30
        for piece, (low, high) in zip(pieces, limits):
            piece.meet(spectrum, exact, there, low, high)
