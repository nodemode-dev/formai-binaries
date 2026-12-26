"""The lag between two short windows to a fraction of a sample: cross-correlation with the phase transform."""

from __future__ import annotations

import numpy as np

SIDE = 24
RIVALS = 0.1
NEAR = 0.003


def spectrum_band(size: int, rate: int) -> np.ndarray:
    f = np.fft.rfftfreq(size, 1 / rate)
    top = 0.46 * rate
    rise = np.clip((f - 80) / 80, 0, 1)
    fall = np.clip((top - f) / (0.06 * rate), 0, 1)
    return (np.sin(np.pi / 2 * rise) * np.sin(np.pi / 2 * fall)) ** 2


def taper(x: np.ndarray) -> np.ndarray:
    edge = max(1, len(x) // 20)
    ramp = np.sin(np.linspace(0, np.pi / 2, edge)) ** 2
    y = (x - x.mean()).astype(np.float64)
    y[:edge] *= ramp
    y[-edge:] *= ramp[::-1]
    return y


def phase_lag(a: np.ndarray, b: np.ndarray, rate: int, search: float) -> tuple[float, float, float]:
    """(lag in seconds, how far its peak stands out, the peak's height 0..1): a at t + lag sounds like b at t. How far is
    in standard deviations, taken down when another place within a tenth of a second is nearly as good. Either polarity
    counts, since a microphone can be wired the other way round."""
    if not np.any(a) or not np.any(b):
        return 0.0, 0.0, 0.0
    size = 1 << (2 * len(a) - 1).bit_length()
    band = spectrum_band(size, rate)
    cross = np.fft.rfft(taper(a), size) * np.conj(np.fft.rfft(taper(b), size))
    magnitude = np.abs(cross)
    cross = band * cross / (magnitude + 1e-6 * float(magnitude.mean()) + 1e-30)
    whole = np.fft.irfft(cross, size) * size / (2 * float(band.sum()))
    limit = max(SIDE + 2, round(search * rate))
    wide = np.arange(-max(limit, len(a) // 4), max(limit, len(a) // 4) + 1)
    usual = 1.4826 * float(np.median(np.abs(whole[wide])))
    lags = np.arange(-limit, limit + 1)
    values = whole[lags]
    top = int(lags[np.argmax(np.abs(values))])
    height = float(whole[top])
    if usual <= 0 or height == 0:
        return 0.0, 0.0, 0.0
    rivals = np.arange(-max(limit, round(RIVALS * rate)), max(limit, round(RIVALS * rate)) + 1)
    rivals = rivals[(np.abs(rivals - top) > NEAR * rate) & (np.abs(rivals) < size // 2)]
    if len(rivals):
        usual = max(usual, float(np.abs(whole[rivals]).max()) / 3.6)
    around = np.arange(top - SIDE, top + SIDE + 1)
    fractions = np.linspace(-1, 1, 65)
    apart = top + fractions[:, None] - around[None, :]
    kernel = np.sinc(apart) * np.cos(np.clip(np.pi * apart / (2 * (SIDE + 2)), -np.pi / 2, np.pi / 2)) ** 2
    curve = kernel @ whole[around] * np.sign(height)
    i = int(np.clip(np.argmax(curve), 1, len(curve) - 2))
    y0, y1, y2 = curve[i - 1], curve[i], curve[i + 1]
    bend = y0 - 2 * y1 + y2
    place = fractions[i] + (0.5 * (y0 - y2) / bend if bend < 0 else 0.0) * (fractions[1] - fractions[0])
    return float((top + place) / rate), abs(height) / usual, min(1.0, abs(height))


def stretched(x: np.ndarray, factor: float, count: int) -> np.ndarray:
    """`count` samples of x read `factor` samples apart, centred on x's centre, through a 32 point windowed sinc."""
    at = (len(x) - 1) / 2 + (np.arange(count) - (count - 1) / 2) * factor
    whole = np.floor(at).astype(np.int64)
    part = at - whole
    out = np.zeros(count)
    for tap in range(-15, 17):
        apart = part - tap
        out += np.take(x, whole + tap, mode="clip") * np.sinc(apart) * np.cos(np.pi * apart / 34) ** 2
    return out
