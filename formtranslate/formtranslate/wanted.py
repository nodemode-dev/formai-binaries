import re
import unicodedata
from dataclasses import dataclass, field

from .errors import BadRequest
from .languages import UNSPACED, code


def _plain(text) -> str:
    return " ".join(unicodedata.normalize("NFC", str(text or "")).split())


def _forms(value) -> list[str]:
    if not value:
        return []
    parts = value.split("|") if isinstance(value, str) else value
    return [p for p in map(_plain, parts) if p]


def pattern(word: str, lang: str, exact: bool = False) -> re.Pattern:
    body = r"\s+".join(re.escape(part) for part in word.split(" "))
    if lang not in UNSPACED:
        body = (r"(?<!\w)" if word[0].isalnum() else "") + body + (r"(?!\w)" if word[-1].isalnum() else "")
    return re.compile(body, 0 if exact else re.IGNORECASE)


@dataclass
class Want:
    source: str
    where: re.Pattern
    say: list[tuple[str, re.Pattern]] = field(default_factory=list)
    avoid: list[tuple[str, re.Pattern]] = field(default_factory=list)


class Terms:
    """The terms of one translation: a term base with find(text, src, tgt), or a list of {"source", "target", "status"}."""

    def __init__(self, given, src: str, tgt: str, tags: tuple[str, str]) -> None:
        self.src, self.tgt, self.tags = src, tgt, tags
        self.find = getattr(given, "find", None) if not isinstance(given, (str, bytes)) else None
        self.rows: list[dict] = []
        if given is None or callable(self.find):
            return
        self.find = None
        if isinstance(given, dict):
            given = [{"source": a, "target": b} for a, b in given.items()]
        if not isinstance(given, (list, tuple)):
            raise BadRequest("terms must be a list of terms.")
        for row in given:
            if isinstance(row, (list, tuple)) and len(row) == 2:
                row = {"source": row[0], "target": row[1]}
            if not isinstance(row, dict) or not isinstance(row.get("source"), str) or not isinstance(row.get("target"), str):
                raise BadRequest("Each term needs a source and a target.")
            if _plain(row["source"]) and _plain(row["target"]):
                self.rows.append(row)
        self.known: dict[tuple, re.Pattern] = {}

    def _where(self, row: dict) -> re.Pattern:
        words = [_plain(row["source"]), *_forms(row.get("source_forms"))]
        words.sort(key=len, reverse=True)
        return re.compile("|".join(f"(?:{pattern(w, self.src).pattern})" for w in words), re.IGNORECASE)

    def within(self, text: str) -> list[Want]:
        if self.find:
            rows = self.find(text, *self.tags)
        else:
            rows = []
            for row in self.rows:
                key = (row["source"], str(row.get("source_forms")))
                where = self.known.get(key) or self.known.setdefault(key, self._where(row))
                if where.search(text):
                    rows.append(row)
        out: dict[str, Want] = {}
        for row in rows:
            source = _plain(row["source"])
            want = out.get(source)
            if want is None:
                want = out[source] = Want(source, self._where(row))
            exact = row.get("case") == "exact"
            pairs = [(w, pattern(w, self.tgt, exact)) for w in [_plain(row["target"]), *_forms(row.get("forms"))]]
            if row.get("status") == "forbidden":
                want.avoid += [p for p in pairs if p[0] not in [w for w, _ in want.avoid]]
            else:
                want.say += [p for p in pairs if p[0] not in [w for w, _ in want.say]]
        return list(out.values())


def tag_pair(src: str, tgt: str, source: str, target: str) -> tuple[str, str]:
    return (source if code(source) == src else src, target if code(target) == tgt else tgt)


def lacking(wants: list[Want], text: str) -> list[Want]:
    return [w for w in wants if w.say and not any(p.search(text) for _, p in w.say)]


def used(wants: list[Want], text: str) -> list[str]:
    allowed = [m.span() for w in wants for _, p in w.say for m in p.finditer(text)]
    out = []
    for w in wants:
        for word, p in w.avoid:
            hits = [m.span() for m in p.finditer(text)]
            if any(not any(a <= s and e <= b for a, b in allowed) for s, e in hits) and word not in out:
                out.append(word)
    return out


def report(wants: list[Want], text: str) -> list[dict]:
    out = []
    missing = {w.source for w in lacking(wants, text)}
    for w in wants:
        if w.say:
            out.append({"source": w.source, "target": w.say[0][0], "status": "preferred", "kept": w.source not in missing})
        for word in used([w], text):
            out.append({"source": w.source, "target": word, "status": "forbidden", "kept": False})
    return out
