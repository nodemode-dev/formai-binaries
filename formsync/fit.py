"""A straight line through measured lags that a few wrong ones cannot bend."""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np


@dataclass
class Fit:
    middle: float
    lag: float
    slope: float
    slope_error: float
    inside: np.ndarray


def straight(t: np.ndarray, lag: np.ndarray, floor: float, loosest: float = 2e-3) -> Fit:
    """Median of the pairwise slopes, then least squares over the points near that line. `floor` is the smallest
    scatter believed and `loosest` the largest accepted, both in seconds."""
    if len(t) < 3:
        middle = float(t.mean())
        return Fit(middle, float(np.median(lag)), 0.0, float("inf"), np.ones(len(t), bool))
    i, j = np.triu_indices(len(t), 1)
    apart = t[j] - t[i]
    far = np.abs(apart) > 0.2 * np.ptp(t)
    slope = float(np.median((lag[j] - lag[i])[far] / apart[far]))
    level = float(np.median(lag - slope * t))
    inside = np.ones(len(t), bool)
    for _ in range(4):
        rest = np.abs(lag - slope * t - level)
        limit = min(loosest, max(3 * floor, 4 * 1.4826 * float(np.median(rest))))
        now = rest <= limit
        if now.sum() < 3:
            break
        inside = now
        middle = float(t[inside].mean())
        x, y = t[inside] - middle, lag[inside]
        slope = float((x * y).sum() / (x * x).sum())
        level = float(y.mean()) - slope * middle
    middle = float(t[inside].mean())
    x = t[inside] - middle
    rest = lag[inside] - slope * t[inside] - level
    scatter = max(floor, float(np.sqrt((rest**2).sum() / max(1, len(x) - 2))))
    return Fit(middle, level + slope * middle, slope, scatter / float(np.sqrt((x * x).sum())), inside)
