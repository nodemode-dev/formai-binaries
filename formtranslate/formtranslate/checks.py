from __future__ import annotations

import re
import unicodedata
from collections import Counter
from typing import Any, Iterable

from .memory import PLACEHOLDER, fits, language_key, normalise
from .terms import forms_of, outermost, places, spans

RULES = (
    "empty",
    "same-as-source",
    "placeholder",
    "number",
    "term-missing",
    "term-forbidden",
    "double-space",
    "end-punctuation",
    "length",
)
MARKS = {
    **dict.fromkeys(".。．।۔｡", "stop"),
    **dict.fromkeys("…⋯", "ellipsis"),
    **dict.fromkeys("?？؟", "question"),
    **dict.fromkeys("!！", "exclamation"),
    **dict.fromkeys(":：", "colon"),
    **dict.fromkeys(";；؛", "semicolon"),
    **dict.fromkeys(",，、،", "comma"),
}
SPACES = re.compile("[ \u00a0]{2,}")
GROUP = re.compile("\\d+(?:[.,'\u2019\u00a0\u2009\u202f\u066b\u066c]\\d+)*")
DIGITS = re.compile(r"\d+")
WIDE_LANGUAGES = {"zh", "ja"}


def without_placeholders(text: str) -> str:
    return PLACEHOLDER.sub(" ", text)


def ascii_digits(text: str) -> str:
    return "".join(str(unicodedata.decimal(c)) for c in text if c.isdecimal())


def numbers(text: str) -> tuple[Counter[str], Counter[str], str]:
    text = without_placeholders(text)
    runs = [ascii_digits(run) for run in DIGITS.findall(text)]
    groups = [ascii_digits(group) for group in GROUP.findall(text)]
    return Counter(runs), Counter(groups), "".join(runs)


def differences(source: Counter[str], target: Counter[str]) -> list[str]:
    return list((source - target).elements()) + ["+" + name for name in (target - source).elements()]


def last_mark(text: str, language: str) -> str:
    text = without_placeholders(text)
    end = len(text)
    while end:
        character = text[end - 1]
        if character in "\"' " or character.isspace() or unicodedata.category(character) in ("Cf", "Pe", "Pf", "Pi"):
            end -= 1
            continue
        if character == "." and text[max(0, end - 2) : end] == "..":
            return "ellipsis"
        if character == ";" and language_key(language).partition("-")[0] == "el":
            return "question"
        return MARKS.get(character, "none")
    return "none"


def length_of(text: str) -> int:
    return len(normalise(without_placeholders(text)))


def found_terms(terms: Any, text: str, src: str, tgt: str) -> list[dict[str, Any]]:
    if terms is None:
        return []
    if hasattr(terms, "find"):
        return terms.find(text, src, tgt)
    entries = list(terms)
    normal = normalise(text)
    tokens = spans(normal, src)
    marks = []
    for place, entry in enumerate(entries):
        name = {
            "term": normalise(entry["source"]),
            "forms": forms_of(entry.get("source_forms")),
            "case": entry.get("source_case", "any"),
        }
        marks += [(start, end, place) for start, end in places(tokens, name, src)]
    out = []
    for start, end, place in outermost(marks):
        entry = entries[place]
        out.append(
            {
                "source": entry["source"],
                "target": entry["target"],
                "status": entry.get("status", "preferred"),
                "case": entry.get("case", "any"),
                "forms": forms_of(entry.get("forms")),
                "start": start,
                "end": end,
            }
        )
    return out


def check_terms(found: list[dict[str, Any]], target: str, tgt: str) -> list[tuple[str, str, list[str]]]:
    names: dict[str, dict[tuple[str, str], dict[str, Any]]] = {}
    for entry in found:
        names.setdefault(entry["source"], {})[entry["target"], entry["status"]] = entry
    tokens = spans(normalise(target), tgt)
    missing, forbidden = [], []
    for source, entries in names.items():
        marks = []
        for entry in entries.values():
            name = {"term": normalise(entry["target"]), "forms": forms_of(entry["forms"]), "case": entry["case"]}
            marks += [(start, end, entry) for start, end in places(tokens, name, tgt)]
        used = [mark[2] for mark in outermost(marks)]
        wanted = [entry["target"] for entry in entries.values() if entry["status"] != "forbidden"]
        if wanted and not any(mark[2]["status"] != "forbidden" for mark in marks):
            missing.append(
                ("term-missing", f"The term for {source} is missing: {', '.join(wanted)}", [source, *wanted])
            )
        said = []
        for entry in used:
            if entry["status"] == "forbidden" and entry["target"] not in said:
                said.append(entry["target"])
                message = f"{entry['target']} is not to be used for {source}"
                if wanted:
                    message += f": use {', '.join(wanted)}"
                forbidden.append(("term-forbidden", message, [entry["target"], *wanted]))
    return missing + forbidden


def check(segment: dict[str, Any], terms: Any, src: str, tgt: str) -> list[tuple[str, str, list[str]]]:
    source, target = segment.get("source") or "", segment.get("target") or ""
    one, two = normalise(source), normalise(target)
    if segment.get("locked") or not one:
        return []
    if not two:
        return [("empty", "There is no translation", [])]
    out: list[tuple[str, str, list[str]]] = []
    found = found_terms(terms, source, src, tgt)

    if one == two and not fits(src, tgt) and any(c.isalpha() for c in without_placeholders(one)):
        named = any(
            entry["start"] == 0
            and entry["end"] == len(one)
            and entry["status"] != "forbidden"
            and normalise(entry["target"]) == two
            for entry in found
        )
        if not named:
            out.append(("same-as-source", "The translation is the same as the source", []))

    lost = differences(
        Counter(match.group() for match in PLACEHOLDER.finditer(source)),
        Counter(match.group() for match in PLACEHOLDER.finditer(target)),
    )
    if lost:
        out.append(("placeholder", f"The placeholders differ: {', '.join(lost)}", lost))

    first, second = numbers(source), numbers(target)
    if not any(a == b for a, b in zip(first, second)):
        wrong = differences(first[0], second[0])
        out.append(("number", f"The numbers differ: {', '.join(wrong)}", wrong))

    if found:
        out += check_terms(found, target, tgt)

    if SPACES.search(target.strip(" \u00a0")) and not SPACES.search(source.strip(" \u00a0")):
        out.append(("double-space", "There are two spaces together", []))

    ends = last_mark(source, src), last_mark(target, tgt)
    thai = "th" in (language_key(src).partition("-")[0], language_key(tgt).partition("-")[0])
    if ends[0] != ends[1] and not (thai and set(ends) == {"stop", "none"}):
        out.append(("end-punctuation", "The last punctuation mark differs", list(ends)))

    longest = segment.get("max")
    size = length_of(target)
    if longest:
        if size > longest:
            out.append(("length", f"The translation has {size} characters, {longest} fit", [str(size), str(longest)]))
    else:
        weigh = [2 if language_key(tag).partition("-")[0] in WIDE_LANGUAGES else 1 for tag in (src, tgt)]
        before, now = length_of(source) * weigh[0], size * weigh[1]
        if length_of(source) >= 10 and (now > 3 * before or 3 * now < before):
            word = "long" if now > before else "short"
            out.append(("length", f"The translation is very {word} for its source", [str(size), word]))
    return out


def run(segments: Iterable[dict[str, Any]], terms: Any, src: str, tgt: str) -> list[dict[str, Any]]:
    return [
        {"id": segment.get("id"), "rule": rule, "message": message, "values": values}
        for segment in segments
        for rule, message, values in check(segment, terms, src, tgt)
    ]
