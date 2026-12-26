from __future__ import annotations

import hashlib
import heapq
import io
import math
import os
import re
import sqlite3
import threading
import time
import unicodedata
from bisect import bisect_right
from collections import Counter
from contextlib import contextmanager
from functools import lru_cache
from typing import Any, Callable, Iterable, Iterator

from . import exchange
from .exchange import MAX_CODES, MAX_TEXT, PLACEHOLDER, Cancelled, ExchangeError, Node, tag_form

WHITE = "\t-\r \x85\xa0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000"
WHITE_RUN = re.compile(f"[{WHITE}]+")
CHARACTER_LANGUAGES = {"zh", "ja", "th"}
LOW_SURROGATE = re.compile("[\ud800-\udfff]")

SAME_KEEP = 2_000
FUZZY_KEEP = 5_000
FLOOR_LOWEST = 5_000
LENGTH_CAP = 255
BANDS = (1, 2, 3, 4, 5, 6, 8, 10, 13, 16, 20, 25, 31, 39, 49, 61, 76, 95, 119, 149, 186, 233)
DIRECT = 400
IMPORT_BATCH = 5_000
NO_CONTEXT = "0" * 16


def _category(prefix: str) -> list[int]:
    ranges = (range(0x20000), range(0xE0000, 0xE0200))
    return [c for part in ranges for c in part if unicodedata.category(chr(c)).startswith(prefix)]


def _as_class(codes: list[int]) -> str:
    out = []
    at = 0
    while at < len(codes):
        end = at
        while end + 1 < len(codes) and codes[end + 1] == codes[end] + 1:
            end += 1
        out.append(f"\\U{codes[at]:08x}-\\U{codes[end]:08x}")
        at = end + 1
    return "".join(out)


_FORMAT = {code: None for code in _category("Cf") if code not in (0x200C, 0x200D)}
_FORMAT_ANY = re.compile("[" + _as_class(sorted(_FORMAT)) + "]")
_WORD = "[^\\W_" + "]" + "|[" + _as_class(_category("M")) + "\u200c\u200d]"
_WORD_TOKENS = re.compile(f"\\{{[1-9][0-9]*\\}}|(?:{_WORD})+|[^{WHITE}]")
_CHARACTER_TOKENS = re.compile(f"\\{{[1-9][0-9]*\\}}|[^{WHITE}]")
_DIGITS = re.compile(r"\d+")


def normalise(text: str) -> str:
    return WHITE_RUN.sub(" ", unicodedata.normalize("NFC", text)).strip(" ")


def language_key(tag: str) -> str:
    return tag.strip().replace("_", "-").lower()


def fits(one: str, other: str) -> bool:
    one, other = language_key(one), language_key(other)
    return one == other or one.startswith(other + "-") or other.startswith(one + "-")


def by_character(tag: str) -> bool:
    return language_key(tag).partition("-")[0] in CHARACTER_LANGUAGES


def tokens_of(normal: str, characters: bool) -> list[str]:
    if _FORMAT_ANY.search(normal):
        normal = _FORMAT_ANY.sub("", normal)
    return (_CHARACTER_TOKENS if characters else _WORD_TOKENS).findall(normal)


def tokens(text: str, language: str) -> list[str]:
    return tokens_of(normalise(text), by_character(language))


def _lower_all(text: str) -> str:
    if text.isascii():
        return text.lower()
    return "".join(c.lower()[0] for c in text).replace("\u03c2", "\u03c3")


@lru_cache(maxsize=65536)
def lower(token: str) -> str:
    return _lower_all(token)


@lru_cache(maxsize=65536)
def mask(token: str) -> str:
    return token if PLACEHOLDER.fullmatch(token) else _DIGITS.sub("0", token)


def distance(one: list[str], other: list[str]) -> int:
    if len(one) > len(other):
        one, other = other, one
    if not one:
        return len(other)
    places: dict[str, int] = {}
    for place, token in enumerate(one):
        places[token] = places.get(token, 0) | (1 << place)
    full = (1 << len(one)) - 1
    top = 1 << (len(one) - 1)
    plus, minus, cost = full, 0, len(one)
    for token in other:
        same = places.get(token, 0)
        zero = (((same & plus) + plus) ^ plus) | same | minus
        up = minus | (~(zero | plus) & full)
        down = plus & zero
        if up & top:
            cost += 1
        elif down & top:
            cost -= 1
        up = ((up << 1) | 1) & full
        down = (down << 1) & full
        plus = down | (~(zero | up) & full)
        minus = up & zero
    return cost


class Prepared:
    __slots__ = ("normal", "characters", "tokens", "lowered", "masked", "folded")

    def __init__(self, normal: str, characters: bool):
        self.normal = normal
        self.characters = characters
        self.tokens = tokens_of(normal, characters)
        self.lowered = [lower(token) for token in self.tokens]
        self.masked = [mask(token) for token in self.tokens]
        self.folded = [mask(token) for token in self.lowered]


def closeness(one: list[str], other: list[str]) -> int:
    longest = max(len(one), len(other))
    return 10000 * (longest - distance(one, other)) // longest if longest else 0


def compare(one: Prepared, other: Prepared) -> int:
    if one.normal == other.normal:
        return 10000
    if one.folded == other.folded and one.tokens:
        if one.lowered == other.lowered:
            return 9900
        return 9800 if one.masked == other.masked else 9700
    return closeness(one.tokens, other.tokens)


def score(a: str, la: str, b: str, lb: str) -> float:
    one = Prepared(normalise(a), by_character(la))
    return compare(one, Prepared(normalise(b), by_character(lb))) / 10000


def context_key(before: str | None, after: str | None) -> str | None:
    if before is None or after is None:
        return None
    before, after = normalise(before), normalise(after)
    if not before and not after:
        return None
    return " ".join(
        hashlib.sha256(text.encode("utf-8", "replace")).hexdigest()[:16] if text else NO_CONTEXT
        for text in (before, after)
    )


CONTEXT_KEY = re.compile("[0-9a-f]{16} [0-9a-f]{16}")


def now() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


STAMP = re.compile(r"([0-9]{4})-?([0-9]{2})-?([0-9]{2})(?:[T ]?([0-9]{2}):?([0-9]{2}):?([0-9]{2})?)?.*", re.S)


def stamp(value: Any) -> str:
    found = STAMP.fullmatch(str(value or "").strip())
    if not found:
        return ""
    year, month, day, hour, minute, second = (part or "00" for part in found.groups())
    return f"{year}-{month}-{day}T{hour}:{minute}:{second}Z"


@lru_cache(maxsize=262144)
def _hash(text: str) -> int:
    return int.from_bytes(hashlib.blake2b(text.encode("utf-8", "replace"), digest_size=8).digest(), "big", signed=True)


@lru_cache(maxsize=262144)
def _term(token: str) -> str:
    return hashlib.blake2b(token.encode("utf-8", "replace"), digest_size=6).hexdigest()


def band(length: int) -> int:
    return bisect_right(BANDS, length)


def _word(pair: int, part: int, token: str) -> str:
    return f"p{pair}l{part}t{_term(token)}"


SCHEMA = """
CREATE TABLE IF NOT EXISTS pairs(
  id INTEGER PRIMARY KEY, src TEXT NOT NULL, tgt TEXT NOT NULL, UNIQUE(src, tgt));
CREATE TABLE IF NOT EXISTS units(
  id INTEGER PRIMARY KEY, pair INTEGER NOT NULL, same INTEGER NOT NULL, fold INTEGER NOT NULL,
  source TEXT NOT NULL, target TEXT NOT NULL, who TEXT NOT NULL, stamp TEXT NOT NULL,
  document TEXT NOT NULL, note TEXT NOT NULL, creator TEXT NOT NULL, created TEXT NOT NULL,
  uses INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS units_same ON units(pair, same);
CREATE INDEX IF NOT EXISTS units_fold ON units(pair, fold, stamp);
CREATE TABLE IF NOT EXISTS contexts(
  unit INTEGER NOT NULL, key TEXT NOT NULL, PRIMARY KEY(unit, key)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS counts(
  pair INTEGER NOT NULL, token TEXT NOT NULL, n INTEGER NOT NULL,
  PRIMARY KEY(pair, token)) WITHOUT ROWID;
CREATE VIRTUAL TABLE IF NOT EXISTS words USING fts5(
  body, content='', detail='none', columnsize=0, tokenize='ascii');
"""

COLUMNS = "id, source, target, who, stamp, document, note, creator, created, uses"


class Store:
    kind = 0
    schema = ""

    def __init__(self, path: str | os.PathLike):
        self._lock = threading.RLock()
        self._db = sqlite3.connect(
            os.fspath(path), timeout=30, isolation_level=None, check_same_thread=False
        )
        try:
            mark = self._db.execute("PRAGMA application_id").fetchone()[0]
            tables = self._db.execute("SELECT count(*) FROM sqlite_master").fetchone()[0]
            if mark not in (0, self.kind) or (mark == 0 and tables):
                raise ValueError("This file belongs to something else")
            self._db.execute("PRAGMA journal_mode=WAL")
            self._db.execute("PRAGMA synchronous=NORMAL")
            self._db.execute("PRAGMA cache_size=-32000")
            if not mark:
                with self._write():
                    for statement in self.schema.split(";"):
                        if statement.strip():
                            self._db.execute(statement)
                    self._db.execute(f"PRAGMA application_id={self.kind}")
                    self._db.execute("PRAGMA user_version=1")
            elif self._db.execute("PRAGMA user_version").fetchone()[0] > 1:
                raise ValueError("This file was made by a newer version")
        except BaseException:
            self._db.close()
            raise

    @contextmanager
    def _write(self) -> Iterator[sqlite3.Connection]:
        with self._lock:
            if self._db.in_transaction:
                yield self._db
                return
            self._db.execute("BEGIN IMMEDIATE")
            try:
                yield self._db
            except BaseException:
                if self._db.in_transaction:
                    self._db.execute("ROLLBACK")
                self._undone()
                raise
            self._db.execute("COMMIT")

    def _undone(self) -> None:
        pass

    def close(self) -> None:
        with self._lock:
            self._db.close()

    def __enter__(self):
        return self

    def __exit__(self, *_error: Any) -> None:
        self.close()


class Memory(Store):
    kind = 0x46544D31
    schema = SCHEMA

    def __init__(self, path: str | os.PathLike):
        self._tally: Counter[tuple[int, str]] = Counter()
        super().__init__(path)

    def _undone(self) -> None:
        self._tally.clear()

    def __len__(self) -> int:
        with self._lock:
            return self._db.execute("SELECT count(*) FROM units").fetchone()[0]

    def pairs(self) -> list[dict[str, Any]]:
        with self._lock:
            rows = self._db.execute(
                "SELECT src, tgt, (SELECT count(*) FROM units WHERE pair = pairs.id)"
                " FROM pairs ORDER BY src, tgt"
            ).fetchall()
        return [{"src": src, "tgt": tgt, "count": count} for src, tgt, count in rows if count]

    def _pair(self, src: str, tgt: str) -> int:
        src, tgt = tag_form(src), tag_form(tgt)
        if not src or not tgt:
            raise ValueError("Both languages must be named")
        row = self._db.execute("SELECT id FROM pairs WHERE src = ? AND tgt = ?", (src, tgt)).fetchone()
        if row:
            return row[0]
        return self._db.execute("INSERT INTO pairs(src, tgt) VALUES(?, ?)", (src, tgt)).lastrowid

    def add(self, source: str, target: str, src: str, tgt: str, meta: dict[str, Any] | None = None) -> int | None:
        meta = meta or {}
        key = context_key(meta.get("before"), meta.get("after"))
        with self._write():
            unit, _fresh = self._put(source, target, src, tgt, meta, [key] if key else [], False)
            self._flush()
        return unit

    def add_many(self, entries: Iterable[tuple[str, str, dict[str, Any] | None]], src: str, tgt: str) -> int:
        stored = 0
        with self._write():
            for source, target, meta in entries:
                stored += self.add(source, target, src, tgt, meta) is not None
        return stored

    def _put(self, source, target, src, tgt, meta, keys, importing) -> tuple[int | None, bool]:
        source, target = LOW_SURROGATE.sub("", source), LOW_SURROGATE.sub("", target)
        if len(source) > MAX_TEXT or len(target) > MAX_TEXT:
            raise ValueError(f"A text is longer than {MAX_TEXT} characters")
        one = Prepared(normalise(source), by_character(src))
        two = normalise(target)
        if not one.normal or not two:
            return None, False
        db = self._db
        pair = self._pair(src, tgt)
        who = str(meta.get("who") or "")
        when = stamp(meta.get("when")) or now()
        document = str(meta.get("document") or "")
        note = str(meta.get("note") or "")
        creator = str(meta.get("creator") or who)
        created = stamp(meta.get("created")) or when
        uses = max(1, int(meta.get("uses") or 1))
        same = _hash(one.normal)
        alike = [
            row
            for row in db.execute(f"SELECT {COLUMNS} FROM units WHERE pair = ? AND same = ?", (pair, same))
            if normalise(row[1]) == one.normal
        ]
        old = next((row for row in alike if normalise(row[2]) == two), None)
        if old:
            unit = old[0]
            total = max(old[9], uses) if importing else old[9] + 1
            if when >= old[4]:
                values = (source, target, who or old[3], when, document or old[5], note or old[6])
            else:
                values = (old[1], old[2], *old[3:7])
            if old[8] <= created:
                creator, created = old[7], old[8]
            db.execute(
                "UPDATE units SET source=?, target=?, who=?, stamp=?, document=?, note=?,"
                " creator=?, created=?, uses=? WHERE id=?",
                (*values, creator, created, total, unit),
            )
        else:
            length = min(len(one.folded), LENGTH_CAP)
            last = db.execute("SELECT max(id) FROM units").fetchone()[0] or 0
            unit = (((last >> 8) + 1) << 8) | length
            db.execute(
                "INSERT INTO units VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
                (unit, pair, same, self._fold(one), source, target, who, when, document, note, creator, created, uses),
            )
            words = set(one.folded)
            db.execute(
                "INSERT INTO words(rowid, body) VALUES(?, ?)",
                (unit, " ".join(_word(pair, band(length), token) for token in words)),
            )
            for token in words:
                self._tally[pair, _term(token)] += 1
        for key in keys:
            others = [(row[0], key) for row in alike if row[0] != unit]
            if others:
                db.executemany("DELETE FROM contexts WHERE unit = ? AND key = ?", others)
            db.execute("INSERT OR IGNORE INTO contexts VALUES(?, ?)", (unit, key))
        return unit, old is None

    @staticmethod
    def _fold(text: Prepared) -> int:
        return _hash("\x00".join(text.folded))

    def _flush(self) -> None:
        if self._tally:
            self._db.executemany(
                "INSERT INTO counts VALUES(?, ?, ?)"
                " ON CONFLICT(pair, token) DO UPDATE SET n = n + excluded.n",
                [(pair, token, n) for (pair, token), n in self._tally.items()],
            )
            self._tally.clear()

    def remove(self, unit: int) -> bool:
        with self._write() as db:
            row = db.execute(
                "SELECT pair, source, (SELECT src FROM pairs WHERE id = pair) FROM units WHERE id = ?", (unit,)
            ).fetchone()
            if not row:
                return False
            pair, source, src = row
            words = set(Prepared(normalise(source), by_character(src)).folded)
            body = " ".join(_word(pair, band(unit & 255), token) for token in words)
            db.execute("INSERT INTO words(words, rowid, body) VALUES('delete', ?, ?)", (unit, body))
            for token in words:
                self._tally[pair, _term(token)] -= 1
            self._flush()
            db.execute("DELETE FROM contexts WHERE unit = ?", (unit,))
            db.execute("DELETE FROM units WHERE id = ?", (unit,))
        return True

    def lookup(
        self,
        text: str,
        src: str,
        tgt: str,
        limit: int = 5,
        floor: float = 0.7,
        before: str | None = None,
        after: str | None = None,
    ) -> list[dict[str, Any]]:
        limit = max(0, int(limit))
        least = max(FLOOR_LOWEST, math.ceil(round(floor * 10000, 6)))
        query = Prepared(normalise(LOW_SURROGATE.sub("", text)), by_character(src))
        if not query.normal or not limit:
            return []
        key = context_key(before, after)
        found: dict[int, tuple[int, tuple]] = {}
        with self._lock:
            pairs = [
                row[0]
                for row in self._db.execute("SELECT id, src, tgt FROM pairs")
                if fits(row[1], src) and fits(row[2], tgt)
            ]
            for pair in pairs:
                self._exact(pair, query, key, least, found)
            for pair in pairs:
                self._near(pair, query, least, limit, found)
        rows = [(mark, row) for mark, row in found.values() if mark >= least]
        return [self._answer(mark, row) for mark, row in best(rows, limit)]

    def _exact(self, pair, query, key, least, found) -> None:
        for row in self._db.execute(
            f"SELECT {COLUMNS} FROM units WHERE pair = ? AND same = ?", (pair, _hash(query.normal))
        ).fetchall():
            if normalise(row[1]) != query.normal:
                continue
            mark = 10000
            if key and self._db.execute(
                "SELECT 1 FROM contexts WHERE unit = ? AND key = ?", (row[0], key)
            ).fetchone():
                mark = 10100
            found[row[0]] = (mark, row)
        if not query.tokens or least > 9900:
            return
        for row in self._db.execute(
            f"SELECT {COLUMNS} FROM units WHERE pair = ? AND fold = ? ORDER BY stamp DESC LIMIT ?",
            (pair, self._fold(query), SAME_KEEP),
        ).fetchall():
            if row[0] not in found:
                self._weigh(query, row, found)

    @staticmethod
    def _weigh(query, row, found) -> None:
        other = Prepared(normalise(row[1]), query.characters)
        found[row[0]] = (compare(query, other), row)

    def _near(self, pair, query, least, limit, found) -> None:
        size = len(query.folded)
        if not size or worst_of(found, limit) > 10000 * size // (size + 1):
            return
        budget = size - -(-least * size // 10000)
        low = min(-(-least * size // 10000), LENGTH_CAP)
        high = min(10000 * size // least, LENGTH_CAP)
        bands = range(band(low), band(high) + 1)
        weights = Counter(query.folded)
        known = {
            token: n
            for token in weights
            for (n,) in self._db.execute(
                "SELECT n FROM counts WHERE pair = ? AND token = ?", (pair, _term(token))
            )
        }
        order = sorted(weights, key=lambda token: known.get(token, 0))
        hits: dict[int, int] = {}
        passed = 0

        needed = [-(-least * max(size, length) // 10000) for length in range(256)]

        for token in order:
            opening = passed <= budget
            if not opening and len(hits) <= DIRECT:
                break
            weight = weights[token]
            if known.get(token, 0) > 0:
                body = " OR ".join(_word(pair, part, token) for part in bands)
                rows = self._db.execute(
                    "SELECT rowid FROM words WHERE words MATCH ? AND (rowid & 255) BETWEEN ? AND ?",
                    (body, low, high),
                )
                if opening:
                    for (unit,) in rows:
                        hits[unit] = hits.get(unit, 0) + weight
                else:
                    for (unit,) in rows:
                        if unit in hits:
                            hits[unit] += weight
            passed += weight
            if passed > budget:
                rest = size - passed
                hits = {unit: shared for unit, shared in hits.items() if shared + rest >= needed[unit & 255]}

        groups: dict[tuple[int, int], list[int]] = {}
        for unit, shared in hits.items():
            groups.setdefault((unit & 255, shared), []).append(unit)
        ranked: dict[int, list[int]] = {}
        for (length, shared), units in groups.items():
            shared += size - passed
            if length < LENGTH_CAP:
                shared = min(shared, length)
            ranked.setdefault(10000 * shared // max(size, length), []).extend(units)
        waiting: list[tuple[int, int]] = []
        for reach in sorted(ranked, reverse=True):
            units = [unit for unit in ranked[reach] if unit not in found]
            waiting += [(reach, unit) for unit in heapq.nlargest(FUZZY_KEEP - len(waiting), units)]
            if len(waiting) >= FUZZY_KEEP:
                break
        fold = self._fold(query)
        for at in range(0, len(waiting), DIRECT):
            part = waiting[at : at + DIRECT]
            worst = worst_of(found, limit)
            part = [item for item in part if item[0] >= worst]
            if not part:
                return
            marks = ",".join("?" * len(part))
            for row in self._db.execute(
                f"SELECT {COLUMNS} FROM units WHERE id IN ({marks}) AND fold <> ?",
                [*(unit for _reach, unit in part), fold],
            ).fetchall():
                other = tokens_of(normalise(row[1]), query.characters)
                found[row[0]] = (closeness(query.tokens, other), row)

    def import_tmx(
        self,
        source: Any,
        src: str | None = None,
        tgt: str | None = None,
        progress: Callable[[int, int], None] | None = None,
        cancelled: Callable[[], bool] = lambda: False,
    ) -> dict[str, Any]:
        total = source_size(source)

        def step(base: int) -> Callable[[int], None]:
            def report(done: int) -> None:
                if cancelled():
                    raise Cancelled("The import was stopped")
                if progress is not None:
                    progress(base + done, total * 2)

            return report

        for _none in exchange.stream(
            source, (), root=tmx_root, max_bytes=exchange.STREAM_BYTES, progress=step(0)
        ):
            pass
        result: dict[str, Any] = {"read": 0, "added": 0, "merged": 0, "skipped": 0, "problems": []}
        batch: list[tuple] = []
        for entry in read_tmx(source, src, tgt, result, step(total)):
            batch.append(entry)
            if len(batch) >= IMPORT_BATCH:
                self._store_batch(batch, result)
                batch = []
        self._store_batch(batch, result)
        return result

    def _store_batch(self, batch: list[tuple], result: dict[str, Any]) -> None:
        added = merged = 0
        with self._write():
            for source, target, src, tgt, meta, keys in batch:
                _unit, fresh = self._put(source, target, src, tgt, meta, keys, True)
                added += fresh
                merged += not fresh
            self._flush()
        result["added"] += added
        result["merged"] += merged

    def export_tmx(self, destination: Any = None, src: str | None = None, tgt: str | None = None) -> bytes | int:
        if destination is None:
            buffer = io.BytesIO()
            self._write_tmx(buffer, src, tgt)
            return buffer.getvalue()
        if hasattr(destination, "write"):
            return self._write_tmx(destination, src, tgt)
        path = os.fspath(destination)
        part = f"{path}.{os.getpid()}.part"
        try:
            with open(part, "wb") as handle:
                count = self._write_tmx(handle, src, tgt)
            os.replace(part, path)
        except BaseException:
            if os.path.exists(part):
                os.remove(part)
            raise
        return count

    def _write_tmx(self, handle: Any, src: str | None, tgt: str | None) -> int:
        with self._lock:
            pairs = {
                row[0]: (row[1], row[2])
                for row in self._db.execute("SELECT id, src, tgt FROM pairs ORDER BY id")
                if (src is None or fits(row[1], src)) and (tgt is None or fits(row[2], tgt))
            }
        sources = {one for one, _two in pairs.values()}
        head = exchange.attributes(
            [
                ("creationtool", "formtranslate"),
                ("creationtoolversion", "1"),
                ("segtype", "sentence"),
                ("o-tmf", "formtranslate"),
                ("adminlang", "en"),
                ("srclang", sources.pop() if len(sources) == 1 else "*all*"),
                ("datatype", "plaintext"),
            ]
        )
        handle.write(
            (
                '<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE tmx SYSTEM "tmx14.dtd">\n'
                f'<tmx version="1.4">\n<header{head}/>\n<body>\n'
            ).encode()
        )
        count = 0
        for pair, languages in pairs.items():
            last = 0
            while True:
                with self._lock:
                    rows = self._db.execute(
                        f"SELECT {COLUMNS} FROM units WHERE +pair = ? AND id > ? ORDER BY id LIMIT 1000",
                        (pair, last),
                    ).fetchall()
                    keys: dict[int, list[str]] = {}
                    if rows:
                        marks = ",".join("?" * len(rows))
                        for unit, key in self._db.execute(
                            f"SELECT unit, key FROM contexts WHERE unit IN ({marks}) ORDER BY unit, key",
                            [row[0] for row in rows],
                        ):
                            keys.setdefault(unit, []).append(key)
                if not rows:
                    break
                last = rows[-1][0]
                count += len(rows)
                handle.write(
                    "".join(tmx_unit(row, languages, keys.get(row[0], [])) for row in rows).encode("utf-8")
                )
        handle.write(b"</body>\n</tmx>\n")
        return count

    @staticmethod
    def _answer(mark: int, row: tuple) -> dict[str, Any]:
        unit, source, target, who, when, document, note, creator, created, uses = row
        return {
            "id": unit,
            "source": source,
            "target": target,
            "score": mark / 10000,
            "meta": {
                "who": who,
                "when": when,
                "document": document,
                "note": note,
                "creator": creator,
                "created": created,
                "uses": uses,
            },
        }


def worst_of(found: dict[int, tuple[int, tuple]], limit: int) -> int:
    if len(found) < limit:
        return 0
    return heapq.nlargest(limit, (mark for mark, _row in found.values()))[-1]


def source_size(source: Any) -> int:
    if isinstance(source, (bytes, bytearray, memoryview)):
        return len(source)
    if isinstance(source, (str, os.PathLike)):
        return os.path.getsize(source)
    return source.seek(0, os.SEEK_END)


def tmx_stamp(value: str) -> str:
    return value.replace("-", "").replace(":", "")


def tmx_unit(row: tuple, languages: tuple[str, str], keys: list[str]) -> str:
    _unit, source, target, who, when, document, note, creator, created, uses = row
    head = exchange.attributes(
        [
            ("creationdate", tmx_stamp(created)),
            ("creationid", creator or None),
            ("changedate", tmx_stamp(when)),
            ("changeid", who or None),
            ("usagecount", uses),
            ("srclang", languages[0]),
        ]
    )
    out = [f"<tu{head}>\n"]
    if note:
        out.append(f"<note>{exchange.escape(note)}</note>\n")
    if document:
        out.append(f'<prop type="x-document">{exchange.escape(document)}</prop>\n')
    out += [f'<prop type="x-context">{key}</prop>\n' for key in keys]
    for language, text in zip(languages, (source, target)):
        seg = PLACEHOLDER.sub(r'<ph x="\1">{\1}</ph>', exchange.escape(text))
        out.append(f'<tuv xml:lang="{exchange.attribute(language)}"><seg>{seg}</seg></tuv>\n')
    out.append("</tu>\n")
    return "".join(out)


def tmx_root(name: str, _ns: str, _attrs: dict[str, str]) -> None:
    if name != "tmx":
        raise ExchangeError("This is not a TMX file")


def tmx_items(seg: Node) -> list[Any]:
    out: list[Any] = []
    for child in seg.children:
        if isinstance(child, str):
            out.append(child)
        elif child.name in ("bpt", "ept", "it", "ph", "ut"):
            out.append((child.name, child.attrs.get("x"), child.attrs.get("i"), child.text().strip()))
        elif child.name == "hi":
            out += tmx_items(child)
    return out


def tmx_number(source: list[Any], target: list[Any]) -> tuple[str, str]:
    literal = {
        int(n) for item in source + target if isinstance(item, str) for n in PLACEHOLDER.findall(item)
    }
    codes = [item for item in source if not isinstance(item, str)]
    others = [item for item in target if not isinstance(item, str)]
    if not codes and not others:
        return "".join(source), "".join(target)
    if len(codes) > MAX_CODES or len(others) > MAX_CODES:
        raise ValueError(f"a text has more than {MAX_CODES} inline codes")
    shown = [PLACEHOLDER.fullmatch(code[3]) for code in codes + others]
    own = [int(found.group(1)) for found in shown if found]
    keep = len(own) == len(shown) and not literal.intersection(own) and len(set(own[: len(codes)])) == len(codes)
    if keep:
        given = own[: len(codes)], own[len(codes) :]
    else:
        value = 0
        numbers: list[int] = []

        def following() -> int:
            nonlocal value
            value += 1
            while value in literal:
                value += 1
            return value

        numbers = [following() for _code in codes]
        free = list(range(len(codes)))
        answers = []
        for name, x, i, _text in others:
            tests = (
                lambda c: x is not None and c[1] == x,
                lambda c: i is not None and c[2] == i,
                lambda c: True,
            )
            place = next(
                (p for test in tests for p in free if codes[p][0] == name and test(codes[p])), None
            )
            if place is None:
                answers.append(following())
            else:
                free.remove(place)
                answers.append(numbers[place])
        given = numbers, answers

    def join(items: list[Any], values: list[int]) -> str:
        left = iter(values)
        return "".join(item if isinstance(item, str) else "{%d}" % next(left) for item in items)

    return join(source, given[0]), join(target, given[1])


def read_tmx(source: Any, src, tgt, result, progress) -> Iterator[tuple]:
    header = ""

    def problem(node: Node, message: str) -> None:
        result["skipped"] += 1
        if len(result["problems"]) < 100:
            result["problems"].append({"line": node.line, "message": message})

    for node in exchange.stream(
        source, ("header", "tu"), root=tmx_root, max_bytes=exchange.STREAM_BYTES, progress=progress
    ):
        if node.name == "header":
            header = node.attrs.get("srclang", "")
            continue
        result["read"] += 1
        texts: list[tuple[str, Node, Node]] = []
        for tuv in node.nodes("tuv"):
            language = tuv.attrs.get("xml:lang") or tuv.attrs.get("lang") or ""
            seg = tuv.first("seg")
            if language.strip() and seg is not None:
                texts.append((language, tuv, seg))
        wish = src or node.attrs.get("srclang") or header
        one = next((entry for entry in texts if wish and wish != "*all*" and fits(entry[0], wish)), None)
        if one is None and not src and texts:
            one = texts[0]
        if one is None:
            problem(node, "The source language is missing")
            continue
        two = [entry for entry in texts if entry is not one and not fits(entry[0], one[0])]
        if tgt:
            two = [entry for entry in texts if entry is not one and fits(entry[0], tgt)][:1]
        if not two:
            problem(node, "The target language is missing")
            continue
        head = tmx_items(one[2])
        for language, tuv, seg in two:
            try:
                first, second = tmx_number(head, tmx_items(seg))
            except ValueError as error:
                problem(node, str(error).capitalize())
                continue
            if len(first) > MAX_TEXT or len(second) > MAX_TEXT:
                problem(node, f"A text is longer than {MAX_TEXT} characters")
            elif not normalise(first) or not normalise(second):
                problem(node, "A text is empty")
            else:
                meta, keys = tmx_meta(node, tuv)
                yield first, second, one[0], language, meta, keys


def tmx_meta(node: Node, tuv: Node) -> tuple[dict[str, Any], list[str]]:
    def attr(*names: str) -> str:
        for name in names:
            for holder in (tuv, node):
                if holder.attrs.get(name):
                    return holder.attrs[name]
        return ""

    count = attr("usagecount")
    keys = []
    document = ""
    notes = []
    for holder in (node, tuv):
        notes += [note.text().strip() for note in holder.nodes("note")]
        for prop in holder.nodes("prop"):
            value = prop.text().strip()
            if prop.attrs.get("type") == "x-context" and CONTEXT_KEY.fullmatch(value):
                keys.append(value)
            elif prop.attrs.get("type") == "x-document" and value:
                document = value
    meta = {
        "who": attr("changeid", "creationid"),
        "when": attr("changedate", "creationdate"),
        "creator": attr("creationid", "changeid"),
        "created": attr("creationdate", "changedate"),
        "uses": int(count) if re.fullmatch("[0-9]{1,9}", count) else 1,
        "note": "\n".join(note for note in notes if note),
        "document": document,
    }
    return meta, keys


def best(rows:list[tuple[int, tuple]], limit: int) -> list[tuple[int, tuple]]:
    rows.sort(key=lambda item: (item[1][1], item[1][2], item[1][0]))
    rows.sort(key=lambda item: item[1][4], reverse=True)
    rows.sort(key=lambda item: item[0], reverse=True)
    return rows[:limit]
