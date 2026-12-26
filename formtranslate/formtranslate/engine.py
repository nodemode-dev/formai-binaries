from dataclasses import dataclass, field

from . import ct2, download, marks, route, store, wanted
from . import detect as detector
from . import languages as names
from . import segment as segmenter
from .catalog import BY_ID, MODELS
from .errors import BadRequest, Cancelled, NoModel, TranslateError
from .languages import LANGUAGES, UNSPACED, code
from .version import VERSION

BATCH = 16
BATCH_CHARS = 1600
MAX_WORDINGS = 5
TRY = 4

__all__ = ["languages", "models", "install", "remove", "translate", "split", "detect", "status", "pairs", "TranslateError", "BadRequest", "NoModel", "Cancelled"]


@dataclass
class _Line:
    text: str
    wants: list = field(default_factory=list)
    head: str = ""
    tail: str = ""
    form: int = 0
    says: list[str] = field(default_factory=list)
    apart: bool = False

    def order(self, text: str) -> tuple:
        return (len(wanted.lacking(self.wants, text)) + len(wanted.used(self.wants, text)), marks.of(text) != marks.of(self.text))


def languages() -> list[dict]:
    return names.entries()


def _model(model_id: str):
    model = BY_ID.get(model_id)
    if model is None:
        raise BadRequest(f"There is no model {model_id!r}; the models are {', '.join(BY_ID)}.")
    return model


def models(data_dir) -> list[dict]:
    return [{**m.entry(), "installed": store.installed(m, data_dir), "onDisk": store.on_disk(m, data_dir)} for m in MODELS]


def pairs(data_dir) -> dict:
    return route.pairs(data_dir)


def status(data_dir) -> dict:
    gone = ct2.missing()
    have = [m.id for m in store.installed_models(data_dir)]
    why = f"The translation runtime is not installed ({', '.join(gone)})." if gone else "" if have else "No translation model is installed."
    return {"version": VERSION, "ready": not why, "message": why, "missing": gone, "models": have, "loaded": ct2.loaded(), "pairs": pairs(data_dir)}


def install(model_id: str, data_dir, progress=None, cancelled=None) -> dict:
    model = _model(model_id)
    download.install(model, data_dir, progress, cancelled)
    return {"id": model.id, "installed": True, "onDisk": store.on_disk(model, data_dir)}


def remove(model_id: str, data_dir) -> dict:
    model = _model(model_id)
    ct2.unload(model, data_dir)
    try:
        freed = store.remove(model, data_dir)
    except OSError as err:
        raise TranslateError(f"{model.title} could not be removed: {err.strerror or err}. It may be in use; try again when nothing is being translated.") from None
    return {"id": model.id, "installed": False, "freed": freed}


def split(text: str) -> list[dict]:
    return segmenter.split(text)


def detect(text: str) -> dict:
    return detector.detect(text)


def _code(value: str, what: str) -> str:
    lang = code(value)
    if lang not in LANGUAGES:
        raise BadRequest(f"{value!r} is not a language this translator knows ({what}).")
    return lang


def _source(value: str, segments: list[str]) -> str:
    if (value or "auto").strip().lower() != "auto":
        return _code(value, "source")
    found = detector.detect("\n".join(segments)[:4000])["language"]
    if not found:
        raise BadRequest("The language of this text could not be told. Choose the language it is written in.")
    return found


class _Run:
    def __init__(self, steps, tgt: str, data_dir, wordings: int, cancelled) -> None:
        self.steps = steps
        self.tgt = tgt
        self.data_dir = data_dir
        self.wordings = wordings
        self.cancelled = cancelled or (lambda: False)

    def say(self, texts: list[str], wordings: int, forbid: list[str] | None = None) -> list[list[str]]:
        current = [[t] for t in texts]
        for n, (model, a, b) in enumerate(self.steps):
            last = n == len(self.steps) - 1
            runner = ct2.runner(model, self.data_dir)
            flat = [options[0] for options in current]
            current = []
            for start in range(0, len(flat), BATCH):
                if self.cancelled():
                    raise Cancelled()
                current += runner.run(flat[start:start + BATCH], a, b, wordings if last else 1, forbid if last else None)
        return current

    def attempt(self, lines: list[_Line], texts: list[str], form: int, wordings: int, forbid: list[str] | None = None) -> list[list[str]]:
        out = []
        for line, options in zip(lines, self.say([marks.hide(t, form) for t in texts], wordings, forbid)):
            kept = []
            for option in options:
                text = marks.settle(line.text, marks.show(option, form), self.tgt) if marks.of(line.text) else option
                if text and marks.whole(line.text, text) and text not in kept:
                    kept.append(text)
            out.append(kept)
        return out

    def solve(self, lines: list[_Line]) -> None:
        for special in (False, True):
            group = [line for line in lines if bool(line.wants or marks.of(line.text)) == special]
            if group:
                self.meet(group, max(self.wordings, TRY) if special else self.wordings)
        self.terms([line for line in lines if line.wants and line.says])
        for line in lines:
            if not line.says:
                line.says, line.apart = [self.piecewise(line.text)], True
            line.says = [line.head + s + line.tail for s in line.says[:self.wordings]]

    def meet(self, lines: list[_Line], wordings: int) -> None:
        for form in range(len(marks.FORMS)):
            open_ = [line for line in lines if not line.says and (form == 0 or marks.of(line.text)) and marks.fits(form, line.text)]
            if not open_:
                continue
            for line, options in zip(open_, self.attempt(open_, [line.text for line in open_], form, wordings)):
                line.says, line.form = sorted(options, key=line.order), form

    def terms(self, lines: list[_Line]) -> None:
        for line in lines:
            lacking = wanted.lacking(line.wants, line.says[0])
            avoid = wanted.used(line.wants, line.says[0])
            if not lacking and not avoid:
                continue
            text = line.text
            for want in lacking:
                text = want.where.sub(lambda _: want.say[0][0], text)
            tries = [(text, avoid)] if text == line.text else [(text, avoid), (line.text, avoid)] if avoid else [(text, [])]
            for asked, forbid in tries:
                options = self.attempt([line], [asked], line.form, TRY, forbid)[0]
                best = min(options, key=line.order, default=None)
                if best is not None and line.order(best) < line.order(line.says[0]):
                    line.says = [best] + [s for s in line.says if s != best]
                if line.order(line.says[0])[0] == 0:
                    break

    def piecewise(self, text: str) -> str:
        parts = marks.pieces(text)
        spoken = [i for i, p in enumerate(parts) if i % 2 == 0 and marks.has_letters(p)]
        for i, options in zip(spoken, self.say([parts[i].strip() for i in spoken], 1)):
            piece, said = parts[i], options[0]
            if said[-1:] in ".。" and piece.strip()[-1:] not in ".。":
                said = said[:-1]
            if self.tgt != "de" and piece.strip()[:1].islower() and not said[1:2].isupper():
                said = said[:1].lower() + said[1:]
            lead = piece[: len(piece) - len(piece.lstrip())]
            trail = piece[len(piece.rstrip()):]
            parts[i] = lead + said + trail
        return "".join(parts)


def _chunks(lines: list[_Line]):
    chunk: list[_Line] = []
    size = 0
    for line in lines:
        if chunk and (len(chunk) == BATCH or size + len(line.text) > BATCH_CHARS):
            yield chunk
            chunk, size = [], 0
        chunk.append(line)
        size += len(line.text)
    if chunk:
        yield chunk


def _join(rows: list[tuple[list[dict], list[str]]], pick: int, table: dict[str, _Line], tgt: str) -> str:
    units, bodies = rows
    said = []
    for body in bodies:
        line = table.get(body)
        said.append(body if line is None else line.says[min(pick, len(line.says) - 1)])
    return segmenter.join(units, said, tgt)


def translate(segments, source: str, target: str, data_dir, alternatives: int = 1, terms=None, progress=None, cancelled=None, prefer: str = "") -> list[dict]:
    if not isinstance(segments, (list, tuple)) or not all(isinstance(s, str) for s in segments):
        raise BadRequest("segments must be a list of texts.")
    if isinstance(alternatives, bool) or not isinstance(alternatives, int):
        raise BadRequest("alternatives must be a whole number.")
    segments = [s.encode("utf-8", "replace").decode("utf-8") for s in segments]
    tgt = _code(target, "target")
    if not any(s.strip() for s in segments):
        return [{"target": s, "alternatives": [], "model": ""} for s in segments]
    src = _source(source, segments)
    if src == tgt:
        return [{"target": s, "alternatives": [], "model": "", "from": src} for s in segments]
    steps = route.plan(src, tgt, data_dir, prefer)
    if not steps:
        message, able = route.needs(src, tgt)
        raise NoModel(message, models=able)
    base = wanted.Terms(terms, src, tgt, wanted.tag_pair(src, tgt, source or "", target))
    run = _Run(steps, tgt, data_dir, max(1, min(MAX_WORDINGS, alternatives)), cancelled)

    split_up = []
    table: dict[str, _Line] = {}
    for text in segments:
        units = segmenter.split(text)
        bodies = [u["text"] for u in units if u["kind"] == "sentence"]
        split_up.append((units, bodies))
        for body in bodies:
            if body not in table and marks.has_letters(body):
                head, middle, tail = marks.peel(body)
                table[body] = _Line(middle, base.within(middle), head, tail)

    waiting = [{b for b in bodies if b in table} for _, bodies in split_up]
    told = -1

    def tell() -> None:
        nonlocal told
        done = sum(1 for need in waiting if all(table[b].says for b in need))
        if progress and done != told:
            told = done
            progress(done, len(segments))

    tell()
    for chunk in _chunks(list(table.values())):
        run.solve(chunk)
        tell()

    label = "+".join(m.id for m, _, _ in steps)
    out = []
    for row in split_up:
        best = _join(row, 0, table, tgt)
        others: list[str] = []
        for pick in range(1, run.wordings):
            text = _join(row, pick, table, tgt)
            if text != best and text not in others:
                others.append(text)
        lines = [table[b] for b in dict.fromkeys(row[1]) if b in table]
        answer = {"target": best, "alternatives": others, "model": label if lines else "", "from": src}
        if any(marks.of(b) for b in row[1]):
            answer["placeholders"] = "apart" if any(line.apart for line in lines) else "kept"
        said = [t for line in lines for t in wanted.report(line.wants, line.says[0])]
        if said:
            answer["terms"] = said
        out.append(answer)
    return out
