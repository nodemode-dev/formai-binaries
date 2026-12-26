"""What goes in and what comes out."""

from __future__ import annotations

from dataclasses import dataclass, field

REASONS = {
    "matched": "Lined up by its sound",
    "through": "Lined up through another clip that hears both",
    "loudness-only": "Lined up by the rhythm of its loudness, to about ten milliseconds",
    "repeats": "The sound repeats; the nearest of several equal places was taken",
    "with-group": "Moved with the other clips of its group",
    "with-reference": "In a group with the reference, so it stays where it is",
    "weak-match": "A likely place was found, but not surely enough",
    "no-match": "Nothing in the other clips sounds like it",
    "silent": "There is no sound in it",
    "too-short": "It is too short to compare",
    "unreadable": "Its sound could not be read",
    "no-reference": "The reference has no sound to compare with",
}


class Cancelled(Exception):
    """Raised out of analyse when the app's cancelled() answers True."""


@dataclass(frozen=True)
class Clip:
    id: str
    start: float
    duration: float
    source_in: float = 0.0
    group: str = ""


@dataclass(frozen=True)
class Options:
    reach: float | None = None
    min_confidence: float = 0.25
    drift: bool = True
    drift_min_seconds: float = 120.0
    rate: int = 48000


@dataclass(frozen=True)
class Match:
    id: str
    matched: bool
    offset: float
    confidence: float
    drift_ppm: float | None
    drift_confidence: float | None
    reason: str
    through: str = ""
    detail: str = ""

    @property
    def speed(self) -> float:
        """The playback speed that takes the drift out: 2.0 would play the clip in half its time."""
        return 1.0 + (self.drift_ppm or 0.0) * 1e-6


@dataclass(frozen=True)
class Report:
    items: list[Match] = field(default_factory=list)

    def by_id(self) -> dict[str, Match]:
        return {item.id: item for item in self.items}
