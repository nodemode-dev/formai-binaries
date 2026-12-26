"""The whole job: listen to every clip, find each one's place against the reference or through another clip, measure."""

from __future__ import annotations

from dataclasses import dataclass, replace

import numpy as np

from .clips import Cancelled, Clip, Match, Options, Report
from .coarse import Line, Listener, candidates
from .features import HOP, LEAST_FRAMES, RATE, Sound, Unit
from .fine import phase_lag, stretched
from .fit import straight
from .sweep import Piece, sweep

ROUGH_SECONDS = 8.0
ROUGH_PLACES = 6
ROUGH_SEARCH = 0.1
SHARP_SAMPLES = 131072
SHARP_PLACES = 14
SHARP_SEARCH = 0.003
CLEAR = 8.0
FAIR = 5.5
FAIR_BACKED = 4.5
CLEAR_UNIQUE = 6.0
FAIR_CERTAIN = 3.8
BEYOND_DOUBT = 12.0
BACKED = 4.0
ALONE = 0.85
SHORT = 10.0
PIECE = 6.0
UNIQUE = 0.4
SAME = 2e-3
STEEPEST = 1e-3
UNRELATED = 6.5
CERTAIN = 16.0


@dataclass
class Place:
    """A unit on the reference's clock: reference time = level + rate * the unit's timeline time."""

    level: float
    rate: float
    middle: float
    confidence: float
    steady: float | None
    reason: str
    through: str = ""

    def at(self, t: float) -> float:
        return self.level + self.rate * t


@dataclass
class Found:
    line: Line
    confidence: float
    steady: float | None
    reason: str


def analyse(clips, reference, decode, options=Options(), progress=None, cancelled=lambda: False) -> Report:
    """Where each clip that is not in `reference` belongs. decode(clip_id, at, seconds, rate) gives mono float32 from
    `at` seconds into the clip's source (its source_in is already in `at`). progress(done, clip_id) gets 0..1."""
    clips = list(clips)
    known = {clip.id for clip in clips}
    if len(known) != len(clips):
        raise ValueError("two clips have the same id")
    missing = [name for name in reference if name not in known]
    if missing:
        raise ValueError(f"the reference names clips that are not there: {', '.join(missing)}")
    return _Job(clips, set(reference), decode, options, progress, cancelled).run()


class _Job:
    def __init__(self, clips: list[Clip], reference: set[str], decode, options: Options, progress, cancelled):
        self.clips, self.reference, self.decode, self.options = clips, reference, decode, options
        self.progress, self.cancelled = progress, cancelled
        self.done = 0.0
        self.errors: dict[str, str] = {}

    def check(self) -> None:
        if self.cancelled():
            raise Cancelled()

    def tell(self, done: float, name: str = "") -> None:
        self.check()
        self.done = max(self.done, min(1.0, done))
        if self.progress:
            self.progress(self.done, name)

    def run(self) -> Report:
        sounds = self.listen()
        fixed_groups = {c.group for c in self.clips if c.id in self.reference and c.group}
        fixed, loose = [], {}
        for clip in self.clips:
            if clip.id in self.reference or clip.group in fixed_groups:
                fixed.append(sounds[clip.id])
            else:
                loose.setdefault(("group", clip.group) if clip.group else ("clip", clip.id), []).append(sounds[clip.id])
        base = Unit(fixed) if fixed else None
        units = {key: Unit(members) for key, members in loose.items()}
        places = self.place(base, units) if base and base.heard else {}
        items = []
        for clip in self.clips:
            if clip.id in self.reference:
                continue
            if clip.group in fixed_groups:
                items.append(Match(clip.id, True, 0.0, 1.0, None, None, "with-reference", detail=self.errors.get(clip.id, "")))
                continue
            key = ("group", clip.group) if clip.group else ("clip", clip.id)
            items.append(self.item(clip, sounds[clip.id], units[key], places.get(key), bool(base and base.heard)))
        self.tell(1.0)
        return Report(items)

    def listen(self) -> dict[str, Sound]:
        total = sum(max(0.0, clip.duration) for clip in self.clips) or 1.0
        before, sounds = 0.0, {}
        for clip in self.clips:
            sound = sounds[clip.id] = Sound(clip)
            try:
                sound.listen(self.decode, lambda part, clip=clip, before=before: self.tell(0.6 * (before + part * clip.duration) / total, clip.id))
            except Cancelled:
                raise
            except Exception as error:
                self.errors[clip.id] = str(error) or type(error).__name__
                sound.rows = sound.rows[:, :0]
            before += max(0.0, clip.duration)
        return sounds

    def place(self, base: Unit, units: dict) -> dict:
        waiting = [key for key, unit in units.items() if unit.heard]
        places: dict = {}
        self.guesses: dict = {}
        origin = Place(0.0, 1.0, 0.0, 1.0, 1.0, "matched")
        step, steps = 0, max(1, len(waiting))
        fresh = [(None, base, origin)]
        while fresh and waiting:
            offers: dict = {}
            for parent, unit, place in fresh:
                listener = Listener(unit)
                found, unsure = {}, []
                for key in waiting:
                    self.tell(0.6 + 0.4 * step / (step + steps), units[key].heard[0].clip.id)
                    step += 1
                    lines = candidates(listener, units[key], *self.limits(unit, units[key], place), self.check)
                    second = lines[1].score if len(lines) > 1 else 0.0
                    settled = bool(lines) and self.certain(lines[0], second) and len(units[key].mask) * HOP >= SHORT
                    found[key] = self.compare(unit, units[key], place, lines) if settled else None
                    if found[key] is None:
                        unsure.append((key, [] if settled else lines))
                for key, lines in self.swept(unit, unsure, units, place):
                    found[key] = self.compare(unit, units[key], place, lines)
                for key, one in found.items():
                    if one is None:
                        continue
                    offer = self.joined(one, place, unit if parent else None)
                    self.guesses[key] = max(offer.confidence, self.guesses.get(key, 0.0))
                    if offer.confidence >= self.options.min_confidence and offer.confidence > (offers[key].confidence if key in offers else 0.0):
                        offers[key] = offer
            places.update(offers)
            waiting = [key for key in waiting if key not in offers]
            fresh = [(key, units[key], offer) for key, offer in offers.items()]
        return places

    def joined(self, found: Found, place: Place, via: Unit | None) -> Place:
        line = found.line
        level = place.level + place.rate * (line.lag - line.slope * line.middle)
        rate = place.rate * (1 + line.slope)
        steady = min(found.steady, place.steady) if found.steady is not None and place.steady is not None else None
        reason = "through" if via and found.reason == "matched" else found.reason
        return Place(level, rate, line.middle, min(found.confidence, place.confidence), steady, reason, via.heard[0].clip.id if via else "")

    def item(self, clip: Clip, sound: Sound, unit: Unit, place: Place | None, heard: bool) -> Match:
        detail = self.errors.get(clip.id, "")
        quiet = "unreadable" if detail else "too-short" if sound.count < LEAST_FRAMES else "silent" if sound.silent else ""
        if place is None:
            key = ("group", clip.group) if clip.group else ("clip", clip.id)
            guess = getattr(self, "guesses", {}).get(key, 0.0)
            reason = quiet or ("no-reference" if not heard else "weak-match" if guess > 0 else "no-match")
            return Match(clip.id, False, 0.0, round(guess, 3), None, None, reason, detail=detail)
        ppm = None
        offset = place.at(place.middle) - place.middle
        if self.options.drift and place.steady is not None:
            ppm = (1 / place.rate - 1) * 1e6
            offset = place.at(clip.start) - clip.start
        return Match(
            clip.id, True, float(offset), round(place.confidence, 3),
            None if ppm is None else round(ppm, 3), None if ppm is None else round(place.steady, 3),
            "with-group" if quiet else place.reason, place.through, detail,
        )

    def limits(self, fixed: Unit, unit: Unit, place: Place) -> tuple[float, float]:
        low = (fixed.first - unit.first - len(unit.mask)) * HOP
        high = (fixed.first + len(fixed.mask) - unit.first) * HOP
        if self.options.reach is not None:
            here = place.at(place.middle) - place.middle
            low, high = max(low, -self.options.reach - here), min(high, self.options.reach - here)
        return low, high

    def swept(self, fixed: Unit, unsure: list, units: dict, place: Place):
        """The units that loudness could not place, with the places where their liveliest seconds were found as well."""
        pieces, limits = [], []
        for key, _ in unsure:
            unit = units[key]
            width = min(round(PIECE / HOP), len(unit.mask))
            total = np.concatenate([[0.0], np.cumsum(np.minimum(unit.energy, 3.0), dtype=np.float64)])
            start = (int(np.argmax(total[width:] - total[:-width])) + unit.first) * HOP
            sound, exact = unit.read(self.decode, start, width * HOP, RATE)
            pieces.append(Piece(sound, exact))
            limits.append(self.limits(fixed, unit, place))
        sweep(fixed, pieces, limits, self.decode, self.check)
        for (key, lines), piece in zip(unsure, pieces):
            tops = piece.best()
            middle = piece.start + piece.count / RATE / 2
            rival = tops[1][0] / tops[0][0] if len(tops) > 1 else 0.0
            swept = [Line(lag, 0.0, middle, height, True, i == 0 and rival <= UNIQUE, 1.0 if i else rival) for i, (height, lag) in enumerate(tops)]
            others = [replace(line, rival=rival) for line in lines if all(abs(line.lag - one.lag) > 0.05 for one in swept)]
            yield key, swept + others

    def compare(self, fixed: Unit, unit: Unit, place: Place, lines: list[Line]) -> Found | None:
        if not lines:
            return None
        heard = [line for line in lines if not line.swept]
        second = heard[1].score if len(heard) > 1 else 0.0
        backed = bool(heard) and heard[0].score >= BACKED and second <= ALONE * heard[0].score
        tried = []
        for line in lines:
            if not line.swept and (heard.index(line) > 2 and not backed or line.score < 0.7 * heard[0].score):
                continue
            sure = line.unique or backed and not line.swept
            points = self.rough(fixed, unit, line, 3, sure)
            good = self.agree(points, sure, CLEAR_UNIQUE, pair=2 * CLEAR_UNIQUE) if line.unique else self.agree(points, sure)
            if good is None and self.certain(line, second):
                good = self.agree(points, True, CLEAR, True)
            tried.append((line, good, points))
        sure = [entry for entry in tried if entry[1] is not None]
        if not sure:
            return self.loudness(heard) if heard else None
        height = {id(line): float(np.median([p[3] for p in good])) for line, good, _ in sure}
        most = max(height.values())
        equal = [entry for entry in sure if height[id(entry[0])] >= 0.85 * most and len(entry[1]) >= 0.6 * len(entry[2])] or [max(sure, key=lambda entry: height[id(entry[0])])]
        here = place.at(place.middle) - place.middle
        line = min(equal, key=lambda entry: abs(entry[0].lag + here))[0]
        return self.measure(fixed, unit, line, len(equal) > 1, self.certain(line, second))

    @staticmethod
    def certain(line: Line, second: float) -> bool:
        """Loudness alone has settled the place, so that faint peaks that agree closely may measure it."""
        return not line.swept and line.score >= UNRELATED and second <= 0.6 * line.score

    def loudness(self, lines: list[Line]) -> Found | None:
        best = lines[0]
        second = lines[1].score if len(lines) > 1 else 0.0
        strong = np.clip((best.score - UNRELATED) / (CERTAIN - UNRELATED), 0, 1)
        alone = np.clip((1 - second / best.score) / 0.3, 0, 1)
        confidence = float(0.6 * strong * alone)
        if confidence <= 0:
            return None
        return Found(Line(best.lag, 0.0, best.middle, best.score), confidence, None, "loudness-only")

    def spots(self, fixed: Unit, unit: Unit, line: Line, seconds: float, most: int) -> list[float]:
        """Middles of the windows, on the unit's clock: spread over the shared stretch, each where both are liveliest."""
        shift = round(line.lag / HOP) + unit.first - fixed.first
        a, b = max(0, -shift), min(len(unit.mask), len(fixed.mask) - shift)
        if b - a < 10:
            return []
        lively = np.sqrt(unit.energy[a:b] * fixed.energy[a + shift : b + shift])
        width = min(round(seconds / HOP), b - a)
        total = np.concatenate([[0.0], np.cumsum(lively, dtype=np.float64)])
        sums = total[width:] - total[:-width]
        parts = max(1, min(most, 1 + int((b - a - width) / (0.75 * width))))
        cuts = np.linspace(0, len(sums), parts + 1).astype(int)
        found = []
        last = -width
        for left, right in zip(cuts[:-1], cuts[1:]):
            left = max(left, last + int(0.75 * width))
            if right > left:
                best = left + int(np.argmax(sums[left:right]))
                if sums[best] > 0.1 * width:
                    last = best
                    found.append((a + best + width / 2 + unit.first) * HOP)
        return found

    def window(self, fixed: Unit, unit: Unit, line: Line, t: float, seconds: float, rate: int, search: float) -> tuple:
        self.check()
        lag = line.at(t)
        b, tb = unit.read(self.decode, t - seconds / 2, seconds, rate)
        if abs(line.slope) * seconds * rate > 0.05:
            wide = seconds * (1 + abs(line.slope)) + 40 / rate
            a, ta = fixed.read(self.decode, t + lag - wide / 2, wide, rate)
            count = len(b)
            centre_a, centre_b = ta + (len(a) - 1) / 2 / rate, tb + (count - 1) / 2 / rate
            a = stretched(a, 1 + line.slope, count)
            known = centre_a - centre_b
            t = centre_b
        else:
            a, ta = fixed.read(self.decode, t + lag - seconds / 2, seconds, rate)
            known = ta - tb
        extra, clear, height = phase_lag(a, b, rate, search)
        return t, known + extra, clear, height

    def rough(self, fixed: Unit, unit: Unit, line: Line, most: int, backed: bool) -> list[tuple]:
        shared = min(len(unit.mask), len(fixed.mask)) * HOP
        seconds = min(ROUGH_SECONDS, shared)
        spots = self.spots(fixed, unit, line, seconds, most)
        points = [self.window(fixed, unit, line, t, seconds, RATE, ROUGH_SEARCH) for t in spots]
        if backed and spots and self.agree(points, backed) is None:
            for slope in np.arange(-5, 6) * 1e-4:
                tilted = Line(line.at(spots[0]), float(slope), spots[0], line.score)
                first = self.window(fixed, unit, tilted, spots[0], seconds, RATE, ROUGH_SEARCH)
                if first[2] >= CLEAR:
                    return [first] + [self.window(fixed, unit, Line(line.at(t), float(slope), t, line.score), t, seconds, RATE, ROUGH_SEARCH) for t in spots[1:]]
        return points

    @staticmethod
    def agree(points: list[tuple], backed: bool, clear: float = CLEAR, certain: bool = False, pair: float = 0.0) -> list[tuple] | None:
        """The windows whose peaks are real: two or more that one steady clock could give, or a single one that stands
        clear and has the loudness behind it. One shared click is enough for a tall peak, so a lone peak needs more."""
        fair = [p for p in points if p[2] >= (FAIR_CERTAIN if certain else FAIR_BACKED if backed else FAIR)]
        same = SAME / 4 if certain else SAME
        best: list[tuple] = []
        for p in fair:
            near = [q for q in fair if abs(q[1] - p[1]) <= same + STEEPEST * abs(q[0] - p[0])]
            if len(near) > len(best) or (len(near) == len(best) and sum(q[2] for q in near) > sum(q[2] for q in best)):
                best = near
        total = sum(p[2] for p in best)
        if len(best) >= 2 and total >= (pair if backed else FAIR + CLEAR):
            return best
        return best if len(best) == 1 and total >= (clear if backed else BEYOND_DOUBT) else None

    def measure(self, fixed: Unit, unit: Unit, line: Line, repeats: bool, certain: bool) -> Found:
        rate = self.options.rate
        points = self.rough(fixed, unit, line, ROUGH_PLACES, True)
        good = self.agree(points, True, CLEAR_UNIQUE, certain) or self.agree(points, True, CLEAR_UNIQUE) or []
        if not good:
            return Found(line, 0.0, None, "matched")
        line = self.through(good, 0.25 / RATE, line)[0]
        shared = min(len(unit.mask), len(fixed.mask)) * HOP
        seconds = min(SHARP_SAMPLES / rate, shared)
        search = SHARP_SEARCH if len(good) > 1 else 2 * SHARP_SEARCH
        sharp = [self.window(fixed, unit, line, t, seconds, rate, search) for t in self.spots(fixed, unit, line, seconds, SHARP_PLACES)]
        fine = [p for p in sharp if p[2] >= (FAIR_CERTAIN if certain else FAIR_BACKED)]
        tried = points
        if len(fine) >= max(1, 0.4 * len(sharp)):
            good, tried = fine, sharp
        line, fit = self.through(good, 0.1 / rate, line)
        inside = int(fit.inside.sum())
        share = inside / max(1, len(tried))
        clear = float(np.median([p[2] for p, ok in zip(good, fit.inside) if ok]))
        confidence = 0.3 + 0.7 * share * float(np.clip((clear - 4) / 12, 0, 1))
        reason = "matched"
        if repeats:
            confidence, reason = confidence * 0.5, "repeats"
        elif inside == 1:
            confidence *= 0.9 * float(np.clip(2 * (1 - line.rival), 0.2, 1))
        t = np.array([p[0] for p in good])[fit.inside]
        steady = None
        span = float(np.ptp(t))
        if inside >= 3 and span >= self.options.drift_min_seconds and abs(line.slope) <= STEEPEST:
            sure = inside / len(good) * float(np.clip(1 - fit.slope_error * 1e6 / 10, 0, 1))
            steady = sure if sure >= 0.3 else None
        if steady is None:
            middle = float(np.median(t))
            line = Line(line.at(middle), 0.0, middle, line.score)
        return Found(line, confidence, steady, reason)

    @staticmethod
    def through(good: list[tuple], floor: float, line: Line):
        t, lag = np.array([p[0] for p in good]), np.array([p[1] for p in good])
        fit = straight(t, lag, floor)
        slope = fit.slope if len(good) >= 3 else (line.slope if len(good) < 2 else (lag[1] - lag[0]) / max(1e-9, t[1] - t[0]))
        if abs(slope) > STEEPEST:
            slope = line.slope
        return Line(fit.lag, float(slope), fit.middle, line.score, rival=line.rival), fit
