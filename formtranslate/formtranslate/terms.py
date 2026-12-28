from __future__ import annotations

import csv
import io
import os
import re
from typing import Any, Iterable

from . import exchange
from .exchange import ExchangeError, Node, tag_form
from .memory import LOW_SURROGATE, Store, by_character, fits, lower, normalise, source_size, tokens

STATUSES = ("preferred", "allowed", "forbidden")
MAX_TERM = 500
MAX_NOTE = 10_000
STATUS_OUT = {
    "preferred": "preferredTerm-admn-sts",
    "allowed": "admittedTerm-admn-sts",
    "forbidden": "deprecatedTerm-admn-sts",
}
STATUS_IN = {
    "preferredterm-admn-sts": "preferred",
    "admittedterm-admn-sts": "allowed",
    "deprecatedterm-admn-sts": "forbidden",
    "supersededterm-admn-sts": "forbidden",
    "preferred": "preferred",
    "allowed": "allowed",
    "admitted": "allowed",
    "approved": "preferred",
    "forbidden": "forbidden",
    "deprecated": "forbidden",
    "superseded": "forbidden",
}
CSV_COLUMNS = ("source", "target", "status", "case", "forms", "note", "definition", "subject")

SCHEMA = """
CREATE TABLE IF NOT EXISTS concepts(
  id INTEGER PRIMARY KEY, definition TEXT NOT NULL, subject TEXT NOT NULL, note TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS names(
  id INTEGER PRIMARY KEY, concept INTEGER NOT NULL, lang TEXT NOT NULL, term TEXT NOT NULL,
  same TEXT NOT NULL, status TEXT NOT NULL, exact INTEGER NOT NULL, forms TEXT NOT NULL,
  note TEXT NOT NULL, gender TEXT NOT NULL, pos TEXT NOT NULL, UNIQUE(concept, lang, same));
CREATE INDEX IF NOT EXISTS names_same ON names(lang, same);
CREATE TABLE IF NOT EXISTS starts(
  lang TEXT NOT NULL, token TEXT NOT NULL, name INTEGER NOT NULL,
  PRIMARY KEY(lang, token, name)) WITHOUT ROWID;
"""

NAME = "id, concept, lang, term, status, exact, forms, note, gender, pos"


def forms_of(value: Any) -> list[str]:
    if not value:
        return []
    parts = value.split("|") if isinstance(value, str) else value
    out = []
    for part in parts:
        part = normalise(str(part)).replace("|", " ")
        if part.strip("* ") and part not in out:
            out.append(part)
    return out


def spans(text: str, language: str) -> list[tuple[str, str, int, int]]:
    out = []
    at = 0
    for token in tokens(text, language):
        start = text.index(token[0], at)
        at = start + 1
        for character in token[1:]:
            at = text.index(character, at) + 1
        out.append((token, lower(token), start, at))
    return out


def places(found: list[tuple[str, str, int, int]], name: dict[str, Any], language: str) -> list[tuple[int, int]]:
    column = 0 if name["case"] == "exact" else 1
    text = [entry[column] for entry in found]
    out = []
    for form in (name["term"], *name["forms"]):
        opening = form is not name["term"] and form.endswith("*")
        wanted = tokens(form[:-1] if opening else form, language)
        if column:
            wanted = [lower(token) for token in wanted]
        size = len(wanted)
        if not size:
            continue
        for at in range(len(text) - size + 1):
            if opening:
                good = text[at : at + size - 1] == wanted[:-1] and text[at + size - 1].startswith(wanted[-1])
            else:
                good = text[at] == wanted[0] and text[at : at + size] == wanted
            if good:
                out.append((found[at][2], found[at + size - 1][3]))
    return sorted(set(out))


def outermost(marks: list[tuple[int, int, Any]]) -> list[tuple[int, int, Any]]:
    marks = sorted(marks, key=lambda mark: (mark[0], -mark[1]))
    out = []
    reach, reach_start = -1, -1
    for start, end, name in marks:
        if end < reach or (end == reach and start > reach_start):
            continue
        if end > reach:
            reach, reach_start = end, start
        out.append((start, end, name))
    return out


class Terms(Store):
    kind = 0x46545431
    schema = SCHEMA

    def __len__(self) -> int:
        with self._lock:
            return self._db.execute("SELECT count(*) FROM concepts").fetchone()[0]

    def add(
        self,
        source: str,
        target: str,
        src: str,
        tgt: str,
        status: str = "preferred",
        case: str = "any",
        forms: Iterable[str] | str = (),
        source_forms: Iterable[str] | str = (),
        source_case: str = "any",
        note: str = "",
        definition: str = "",
        subject: str = "",
        gender: str = "",
        pos: str = "",
    ) -> int:
        with self._write() as db:
            same = self._term(source)
            self._term(target)
            row = db.execute(
                "SELECT concept, exact, forms FROM names WHERE lang = ? AND same = ? ORDER BY concept LIMIT 1",
                (tag_form(src), same),
            ).fetchone()
            if row:
                concept = row[0]
                source_case = "exact" if row[1] or source_case == "exact" else "any"
                source_forms = [*forms_of(row[2]), *forms_of(source_forms)]
                db.execute(
                    "UPDATE concepts SET definition = coalesce(nullif(?, ''), definition),"
                    " subject = coalesce(nullif(?, ''), subject) WHERE id = ?",
                    (definition, subject, concept),
                )
                db.execute(
                    "UPDATE names SET exact = ?, forms = ? WHERE concept = ? AND lang = ? AND same = ?",
                    (source_case == "exact", "|".join(forms_of(source_forms)), concept, tag_form(src), same),
                )
                self._starts(concept, tag_form(src), same)
            else:
                concept = self._concept(definition, subject, "")
                self._name(concept, source, src, "allowed", source_case, source_forms)
            self._name(concept, target, tgt, status, case, forms, note, gender, pos)
        return concept

    @staticmethod
    def _term(term: str) -> str:
        same = normalise(LOW_SURROGATE.sub("", term))
        if not same:
            raise ValueError("A term is empty")
        if len(same) > MAX_TERM:
            raise ValueError(f"A term is longer than {MAX_TERM} characters")
        return same

    def _concept(self, definition: str, subject: str, note: str) -> int:
        return self._db.execute(
            "INSERT INTO concepts(definition, subject, note) VALUES(?, ?, ?)",
            tuple(LOW_SURROGATE.sub("", text)[:MAX_NOTE] for text in (definition, subject, note)),
        ).lastrowid

    def _name(self, concept, term, lang, status="allowed", case="any", forms=(), note="", gender="", pos="") -> None:
        if status not in STATUSES:
            raise ValueError(f"The status {status!r} is not known")
        if case not in ("any", "exact"):
            raise ValueError(f"The case rule {case!r} is not known")
        lang = tag_form(lang)
        if not lang:
            raise ValueError("The language must be named")
        same = self._term(term)
        self._db.execute(
            "INSERT INTO names(concept, lang, term, same, status, exact, forms, note, gender, pos)"
            " VALUES(?,?,?,?,?,?,?,?,?,?) ON CONFLICT(concept, lang, same) DO UPDATE SET"
            " term = excluded.term, status = excluded.status, exact = excluded.exact,"
            " forms = excluded.forms, note = excluded.note, gender = excluded.gender, pos = excluded.pos",
            (
                concept,
                lang,
                same,
                same,
                status,
                case == "exact",
                "|".join(forms_of(forms)),
                LOW_SURROGATE.sub("", note)[:MAX_NOTE],
                gender,
                pos,
            ),
        )
        self._starts(concept, lang, same)

    def _starts(self, concept: int, lang: str, same: str) -> None:
        name, forms = self._db.execute(
            "SELECT id, forms FROM names WHERE concept = ? AND lang = ? AND same = ?", (concept, lang, same)
        ).fetchone()
        self._db.execute("DELETE FROM starts WHERE lang = ? AND name = ?", (lang, name))
        firsts = set()
        for form in (same, *forms_of(forms)):
            opening = form is not same and form.endswith("*")
            parts = tokens(form[:-1] if opening else form, lang)
            if parts:
                firsts.add("*" if opening and len(parts) == 1 else lower(parts[0]))
        self._db.executemany(
            "INSERT OR IGNORE INTO starts VALUES(?, ?, ?)", [(lang, token, name) for token in firsts]
        )

    def remove(self, concept: int, term: str | None = None, lang: str | None = None) -> bool:
        with self._write() as db:
            wish = "concept = ?"
            values: list[Any] = [concept]
            if term is not None:
                wish += " AND same = ?"
                values.append(normalise(term))
            if lang is not None:
                wish += " AND lang = ?"
                values.append(tag_form(lang))
            gone = db.execute(f"SELECT lang, id FROM names WHERE {wish}", values).fetchall()
            db.executemany("DELETE FROM starts WHERE lang = ? AND name = ?", gone)
            db.executemany("DELETE FROM names WHERE id = ?", [(name,) for _lang, name in gone])
            if not db.execute("SELECT 1 FROM names WHERE concept = ?", (concept,)).fetchone():
                db.execute("DELETE FROM concepts WHERE id = ?", (concept,))
        return bool(gone)

    @staticmethod
    def _as_name(row: tuple) -> dict[str, Any]:
        ident, concept, lang, term, status, exact, forms, note, gender, pos = row
        return {
            "id": ident,
            "concept": concept,
            "lang": lang,
            "term": term,
            "status": status,
            "case": "exact" if exact else "any",
            "forms": forms_of(forms),
            "note": note,
            "gender": gender,
            "pos": pos,
        }

    def concepts(self, offset: int = 0, limit: int = 100, search: str = "") -> list[dict[str, Any]]:
        with self._lock:
            like = "%" + re.sub(r"([\\%_])", r"\\\1", normalise(search)) + "%"
            rows = self._db.execute(
                "SELECT id, definition, subject, note FROM concepts WHERE ? = '%%' OR id IN"
                " (SELECT concept FROM names WHERE term LIKE ? ESCAPE '\\') ORDER BY id LIMIT ? OFFSET ?",
                (like, like, limit, offset),
            ).fetchall()
            return [self._whole(row) for row in rows]

    def _whole(self, row: tuple) -> dict[str, Any]:
        names = self._db.execute(f"SELECT {NAME} FROM names WHERE concept = ? ORDER BY lang, id", (row[0],))
        return {
            "concept": row[0],
            "definition": row[1],
            "subject": row[2],
            "note": row[3],
            "names": [self._as_name(name) for name in names],
        }

    def find(self, text: str, src: str, tgt: str) -> list[dict[str, Any]]:
        text = normalise(LOW_SURROGATE.sub("", text))
        found = spans(text, src)
        if not found:
            return []
        firsts = list({entry[1] for entry in found})
        out = []
        with self._lock:
            languages = [
                row[0] for row in self._db.execute("SELECT DISTINCT lang FROM names") if fits(row[0], src)
            ]
            names: dict[int, dict[str, Any]] = {}
            for lang in languages:
                for at in range(0, len(firsts), 500):
                    part = ["*", *firsts[at : at + 500]]
                    marks = ",".join("?" * len(part))
                    for row in self._db.execute(
                        f"SELECT {NAME} FROM names WHERE id IN"
                        f" (SELECT name FROM starts WHERE lang = ? AND token IN ({marks}))",
                        (lang, *part),
                    ):
                        names[row[0]] = self._as_name(row)
            marks = []
            for name in names.values():
                marks += [(start, end, name) for start, end in places(found, name, src)]
            about: dict[int, dict[str, Any]] = {}
            for start, end, name in outermost(marks):
                concept = name["concept"]
                if concept not in about:
                    row = self._db.execute(
                        "SELECT id, definition, subject, note FROM concepts WHERE id = ?", (concept,)
                    ).fetchone()
                    about[concept] = self._whole(row)
                for other in about[concept]["names"]:
                    if not fits(other["lang"], tgt) or other["id"] == name["id"]:
                        continue
                    out.append(
                        {
                            "source": name["term"],
                            "target": other["term"],
                            "status": other["status"],
                            "case": other["case"],
                            "forms": other["forms"],
                            "source_forms": name["forms"],
                            "note": other["note"],
                            "gender": other["gender"],
                            "pos": other["pos"],
                            "definition": about[concept]["definition"],
                            "subject": about[concept]["subject"],
                            "start": start,
                            "end": end,
                            "concept": concept,
                        }
                    )
        out.sort(key=lambda item: (item["start"], -item["end"], STATUSES.index(item["status"]), item["target"]))
        return out

    def import_csv(self, source: Any, src: str, tgt: str) -> dict[str, Any]:
        if source_size(source) > exchange.DOCUMENT_BYTES:
            raise ExchangeError("The file is larger than 64 MB")
        handle, owned = exchange.open_source(source)
        try:
            raw = handle.read()
        finally:
            if owned:
                handle.close()
        try:
            text = raw.decode("utf-8-sig")
        except UnicodeDecodeError:
            raise ExchangeError("The file is not UTF-8 text") from None
        first = text.split("\n", 1)[0]
        mark = max(",;\t", key=first.count)
        rows = csv.reader(io.StringIO(text, newline=""), delimiter=mark)
        result: dict[str, Any] = {"read": 0, "added": 0, "skipped": 0, "problems": []}
        columns: list[str] | None = None
        with self._write():
            try:
                for row in rows:
                    if columns is None:
                        heads = [cell.strip().lower() for cell in row]
                        named = "source" in heads and "target" in heads
                        columns = heads if named else ["source", "target", "status", "note"]
                        if named:
                            continue
                    if not any(cell.strip() for cell in row):
                        continue
                    result["read"] += 1
                    entry = {
                        name: cell.strip() for name, cell in zip(columns, row) if name in CSV_COLUMNS and cell.strip()
                    }
                    try:
                        if "status" in entry:
                            word = entry["status"].lower()
                            if word not in STATUS_IN:
                                raise ValueError(f"The status {entry['status'][:40]!r} is not known")
                            entry["status"] = STATUS_IN[word]
                        if "case" in entry:
                            entry["case"] = entry["case"].lower()
                        self.add(entry.pop("source", ""), entry.pop("target", ""), src, tgt, **entry)
                        result["added"] += 1
                    except ValueError as error:
                        result["skipped"] += 1
                        if len(result["problems"]) < 100:
                            result["problems"].append({"line": rows.line_num, "message": str(error)})
            except csv.Error as error:
                raise ExchangeError(f"The file cannot be read: {error}", rows.line_num) from None
        return result

    def import_tbx(self, source: Any) -> dict[str, Any]:
        def root(name: str, _ns: str, _attrs: dict[str, str]) -> None:
            if name not in ("tbx", "martif"):
                raise ExchangeError("This is not a TBX file")

        result: dict[str, Any] = {"read": 0, "added": 0, "merged": 0, "skipped": 0, "problems": []}
        with self._write():
            for node in exchange.stream(source, ("conceptEntry", "termEntry"), root=root):
                result["read"] += 1
                self._take(node, result)
        return result

    def _take(self, node: Node, result: dict[str, Any]) -> None:
        names = []
        definition, subject, notes = "", "", []
        for kind, value, _where in fields(node, ("langSec", "langSet")):
            definition = definition or (value if kind == "definition" else "")
            subject = subject or (value if kind == "subjectField" else "")
            if kind == "note":
                notes.append(value)
        for part in node.nodes("langSec", "langSet"):
            lang = part.attrs.get("xml:lang") or part.attrs.get("lang") or ""
            for kind, value, _where in fields(part, ("termSec", "tig", "ntig")):
                definition = definition or (value if kind == "definition" else "")
            for section in part.nodes("termSec", "tig", "ntig"):
                name = read_name(section)
                if name and lang.strip():
                    names.append({**name, "lang": lang})
        good = []
        for name in names:
            try:
                name["same"] = self._term(name["term"])
                good.append(name)
            except ValueError as error:
                if len(result["problems"]) < 100:
                    result["problems"].append({"line": node.line, "message": str(error)})
        if not good:
            result["skipped"] += 1
            return
        concept = self._twin(good, definition, subject)
        if concept is None:
            concept = self._concept(definition, subject, "\n".join(notes))
            result["added"] += 1
        else:
            result["merged"] += 1
        for name in good:
            self._name(
                concept,
                name["term"],
                name["lang"],
                name["status"],
                name["case"],
                name["forms"],
                name["note"],
                name["gender"],
                name["pos"],
            )

    def _twin(self, names: list[dict[str, Any]], definition: str, subject: str) -> int | None:
        wish = {(tag_form(name["lang"]), name["same"]) for name in names}
        lang, same = min(wish)
        for (concept, said, about) in self._db.execute(
            "SELECT id, definition, subject FROM concepts WHERE id IN"
            " (SELECT concept FROM names WHERE lang = ? AND same = ?) ORDER BY id",
            (lang, same),
        ).fetchall():
            has = set(self._db.execute("SELECT lang, same FROM names WHERE concept = ?", (concept,)))
            if wish <= has and definition in ("", said) and subject in ("", about):
                return concept
        return None

    def export_tbx(self, destination: Any = None, langs: Iterable[str] | None = None) -> bytes | int:
        if destination is None:
            buffer = io.BytesIO()
            self._write_tbx(buffer, langs)
            return buffer.getvalue()
        if hasattr(destination, "write"):
            return self._write_tbx(destination, langs)
        path = os.fspath(destination)
        part = f"{path}.{os.getpid()}.part"
        try:
            with open(part, "wb") as handle:
                count = self._write_tbx(handle, langs)
            os.replace(part, path)
        except BaseException:
            if os.path.exists(part):
                os.remove(part)
            raise
        return count

    def _write_tbx(self, handle: Any, langs: Iterable[str] | None) -> int:
        langs = list(langs) if langs is not None else None
        handle.write(
            b'<?xml version="1.0" encoding="UTF-8"?>\n'
            b'<tbx type="TBX-Basic" style="dca" xml:lang="en" xmlns="urn:iso:std:iso:30042:ed-2">\n'
            b"<tbxHeader><fileDesc><sourceDesc><p>Terms written by formtranslate</p></sourceDesc>"
            b"</fileDesc></tbxHeader>\n<text><body>\n"
        )
        count = last = 0
        while True:
            with self._lock:
                rows = self._db.execute(
                    "SELECT id, definition, subject, note FROM concepts WHERE id > ? ORDER BY id LIMIT 500",
                    (last,),
                ).fetchall()
                wholes = [self._whole(row) for row in rows]
            if not rows:
                break
            last = rows[-1][0]
            for whole in wholes:
                if langs is not None:
                    whole["names"] = [
                        name for name in whole["names"] if any(fits(name["lang"], lang) for lang in langs)
                    ]
                if whole["names"]:
                    count += 1
                    handle.write(tbx_concept(whole).encode("utf-8"))
        handle.write(b"</body></text>\n</tbx>\n")
        return count


def fields(node: Node, inner: tuple[str, ...]) -> list[tuple[str, str, Node]]:
    out = []
    pending = [child for child in node.nodes() if child.name not in inner]
    while pending:
        child = pending.pop(0)
        if child.name in ("descripGrp", "termGrp", "adminGrp", "termNoteGrp"):
            pending = list(child.nodes()) + pending
            continue
        if child.name in ("transacGrp", "transac", "ref", "xref"):
            continue
        kind = child.attrs.get("type") if child.name in ("descrip", "termNote", "admin") else child.name
        value = normalise(child.text())
        if kind and value:
            out.append((kind, value, child))
    return out


def read_name(section: Node) -> dict[str, Any] | None:
    name: dict[str, Any] = {
        "term": "", "status": "allowed", "case": "any", "forms": [], "note": "", "gender": "", "pos": "",
    }
    notes = []
    for kind, value, _node in fields(section, ()):
        if kind == "term":
            name["term"] = name["term"] or value
        elif kind == "administrativeStatus":
            name["status"] = STATUS_IN.get(value.lower(), "allowed")
        elif kind == "grammaticalGender":
            name["gender"] = value
        elif kind == "partOfSpeech":
            name["pos"] = value
        elif kind == "note":
            if value == "case: exact":
                name["case"] = "exact"
            elif value.startswith("forms: "):
                name["forms"] = forms_of(value[7:])
            else:
                notes.append(value)
    name["note"] = "\n".join(notes)
    return name if name["term"] else None


def tbx_concept(whole: dict[str, Any]) -> str:
    text = exchange.escape
    out = [f'<conceptEntry id="c{whole["concept"]}">\n']
    if whole["subject"]:
        out.append(f'<descrip type="subjectField">{text(whole["subject"])}</descrip>\n')
    if whole["definition"]:
        out.append(f'<descrip type="definition">{text(whole["definition"])}</descrip>\n')
    if whole["note"]:
        out.append(f"<note>{text(whole['note'])}</note>\n")
    lang = None
    for name in whole["names"]:
        if name["lang"] != lang:
            if lang is not None:
                out.append("</langSec>\n")
            lang = name["lang"]
            out.append(f'<langSec xml:lang="{exchange.attribute(lang)}">\n')
        out.append(f'<termSec><term>{text(name["term"])}</term>')
        out.append(f'<termNote type="administrativeStatus">{STATUS_OUT[name["status"]]}</termNote>')
        if name["pos"]:
            out.append(f'<termNote type="partOfSpeech">{text(name["pos"])}</termNote>')
        if name["gender"]:
            out.append(f'<termNote type="grammaticalGender">{text(name["gender"])}</termNote>')
        if name["note"]:
            out.append(f"<note>{text(name['note'])}</note>")
        if name["case"] == "exact":
            out.append("<note>case: exact</note>")
        if name["forms"]:
            out.append(f"<note>forms: {text(' | '.join(name['forms']))}</note>")
        out.append("</termSec>\n")
    out.append("</langSec>\n</conceptEntry>\n")
    return "".join(out)
