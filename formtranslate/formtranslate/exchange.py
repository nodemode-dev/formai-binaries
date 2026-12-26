from __future__ import annotations

import io
import os
import re
from typing import Any, BinaryIO, Callable, Iterable, Iterator
from xml.parsers import expat

MB = 1024 * 1024
DOCUMENT_BYTES = 64 * MB
STREAM_BYTES = 4096 * MB
MAX_DEPTH = 100
MAX_MARKUP = 8 * MB
MAX_TEXT = 100_000
MAX_CODES = 1_000
MAX_PART_TEXT = 8_000_000
MAX_PART_NODES = 200_000

CORE_2 = "urn:oasis:names:tc:xliff:document:2.0"
METADATA = "urn:oasis:names:tc:xliff:metadata:2.0"
XML_NAMESPACE = "http://www.w3.org/XML/1998/namespace"

STATES = ("new", "draft", "translated", "reviewed", "approved")
ORIGINS = ("machine", "memory", "person", "import")
KINDS = ("open", "close", "empty")

PLACEHOLDER = re.compile(r"\{([1-9][0-9]*)\}")
SEGMENT_ID = re.compile(r"[A-Za-z0-9._:-]+")
CODE_TYPES = {"fmt", "ui", "quote", "link", "image", "other"}
SUBTYPE = re.compile(r"[^\s:]+:[^\s:]+")
RTL_LANGUAGES = {"ar", "arc", "ckb", "dv", "fa", "he", "iw", "ks", "ps", "sd", "ug", "ur", "yi"}
RTL_SCRIPTS = {"arab", "hebr", "nkoo", "syrc", "thaa", "adlm", "rohg"}

STATE_2_OUT = {"translated": "translated", "reviewed": "reviewed", "approved": "final"}
STATE_2_IN = {"translated": "translated", "reviewed": "reviewed", "final": "approved"}
STATE_1_IN = {
    "final": "approved",
    "signed-off": "approved",
    "translated": "translated",
    "needs-review-translation": "translated",
    "needs-review-adaptation": "translated",
    "needs-review-l10n": "translated",
}
QUALIFIER_IN = {
    "leveraged-mt": "machine",
    "mt-suggestion": "machine",
    "exact-match": "memory",
    "fuzzy-match": "memory",
    "id-match": "memory",
    "leveraged-tm": "memory",
    "tm-suggestion": "memory",
    "leveraged-inherited": "memory",
    "leveraged-repository": "memory",
}
CTYPE_IN = {
    "bold": ("fmt", "xlf:b"),
    "italic": ("fmt", "xlf:i"),
    "underlined": ("fmt", "xlf:u"),
    "lb": ("fmt", "xlf:lb"),
    "pb": ("fmt", "xlf:pb"),
    "link": ("link", None),
    "image": ("image", None),
}


class ExchangeError(ValueError):
    def __init__(self, message: str, line: int | None = None):
        super().__init__(f"{message} (line {line})" if line else message)
        self.line = line


class Cancelled(Exception):
    pass


class Node:
    __slots__ = ("name", "ns", "attrs", "children", "up", "line")

    def __init__(self, name: str, ns: str, attrs: dict[str, str], up=(), line: int = 0):
        self.name = name
        self.ns = ns
        self.attrs = attrs
        self.children: list[Any] = []
        self.up = up
        self.line = line

    def nodes(self, *names: str) -> Iterator["Node"]:
        for child in self.children:
            if isinstance(child, Node) and (not names or child.name in names):
                yield child

    def first(self, *names: str) -> "Node | None":
        return next(self.nodes(*names), None)

    def text(self) -> str:
        parts: list[str] = []
        pending = [iter(self.children)]
        while pending:
            for child in pending[-1]:
                if isinstance(child, str):
                    parts.append(child)
                else:
                    pending.append(iter(child.children))
                    break
            else:
                pending.pop()
        return "".join(parts)


def open_source(source: Any) -> tuple[BinaryIO, bool]:
    if isinstance(source, (bytes, bytearray, memoryview)):
        return io.BytesIO(source), True
    if isinstance(source, (str, os.PathLike)):
        return open(source, "rb"), True
    source.seek(0)
    return source, False


def stream(
    source: Any,
    wanted: Iterable[str],
    *,
    root: Callable[[str, str, dict[str, str]], None],
    max_bytes: int = DOCUMENT_BYTES,
    progress: Callable[[int], None] | None = None,
) -> Iterator[Node]:
    handle, owned = open_source(source)
    names = frozenset(wanted)
    parser = expat.ParserCreate(namespace_separator="}")
    parser.buffer_text = True
    parser.SetParamEntityParsing(expat.XML_PARAM_ENTITY_PARSING_NEVER)
    ready: list[Node] = []
    above: list[tuple[str, str, dict[str, str]]] = []
    inside: list[Node] = []
    size = [0, 0]

    def refuse(message: str) -> None:
        raise ExchangeError(message, parser.CurrentLineNumber)

    def split(name: str) -> tuple[str, str]:
        ns, mark, local = name.rpartition("}")
        return (ns, local) if mark else ("", name)

    def start(name: str, raw: dict[str, str]) -> None:
        if len(above) + len(inside) >= MAX_DEPTH:
            refuse(f"The file has elements more than {MAX_DEPTH} deep")
        ns, local = split(name)
        attrs = {}
        for key, value in raw.items():
            if key.startswith(XML_NAMESPACE):
                key = "xml:" + key.rpartition("}")[2]
            attrs[key] = value
        if not above:
            root(local, ns, attrs)
        if inside:
            size[1] += 1
            if size[1] > MAX_PART_NODES:
                refuse("One part of the file is too large")
            node = Node(local, ns, attrs, (), parser.CurrentLineNumber)
            inside[-1].children.append(node)
            inside.append(node)
        elif above and local in names and ns == above[0][1]:
            size[0] = size[1] = 0
            inside.append(Node(local, ns, attrs, tuple(above), parser.CurrentLineNumber))
        else:
            above.append((local, ns, attrs))

    def end(_name: str) -> None:
        if not inside:
            above.pop()
            return
        node = inside.pop()
        if not inside:
            ready.append(node)

    def characters(text: str) -> None:
        if inside:
            size[0] += len(text)
            if size[0] > MAX_PART_TEXT:
                refuse("One part of the file is too large")
            inside[-1].children.append(text)

    def declared(*_args: Any) -> None:
        refuse("The file declares its own entities or elements, which is not allowed")

    def outside(*_args: Any) -> int:
        refuse("The file refers to an entity, which is not allowed")
        return 0

    parser.StartElementHandler = start
    parser.EndElementHandler = end
    parser.CharacterDataHandler = characters
    parser.EntityDeclHandler = declared
    parser.AttlistDeclHandler = declared
    parser.ElementDeclHandler = declared
    parser.NotationDeclHandler = declared
    parser.UnparsedEntityDeclHandler = declared
    parser.ExternalEntityRefHandler = outside
    parser.SkippedEntityHandler = outside

    fed = 0
    try:
        while True:
            chunk = handle.read(65536)
            fed += len(chunk)
            if fed > max_bytes:
                raise ExchangeError(f"The file is larger than {max_bytes // MB} MB")
            try:
                parser.Parse(chunk, not chunk)
            except expat.ExpatError as error:
                raise ExchangeError(
                    f"The file is not well-formed XML: {expat.errors.messages.get(error.code, 'error')}",
                    error.lineno,
                ) from None
            except ExchangeError:
                raise
            except (LookupError, ValueError) as error:
                raise ExchangeError(f"The file cannot be read: {error}") from None
            if chunk and fed - max(parser.CurrentByteIndex, 0) > MAX_MARKUP:
                raise ExchangeError("The file has one piece of markup that is too long")
            yield from ready
            ready.clear()
            if progress is not None:
                progress(fed)
            if not chunk:
                return
    finally:
        if owned:
            handle.close()


FORBIDDEN = re.compile("[\x00-\x08\x0b\x0c\x0e-\x1f\ud800-\udfff\ufffe\uffff]")
SURROGATE = re.compile("[\ud800-\udfff]")


def escape(text: str) -> str:
    text = FORBIDDEN.sub("", text)
    text = text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    return text.replace("\r", "&#13;")


def attribute(text: Any) -> str:
    text = escape(str(text)).replace('"', "&quot;")
    return text.replace("\n", "&#10;").replace("\t", "&#9;")


def attributes(pairs: Iterable[tuple[str, Any]]) -> str:
    return "".join(f' {name}="{attribute(value)}"' for name, value in pairs if value is not None)


def content(text: str) -> str:
    text = SURROGATE.sub("", text)
    parts = []
    at = 0
    for found in FORBIDDEN.finditer(text):
        parts.append(escape(text[at : found.start()]))
        parts.append(f'<cp hex="{ord(found.group()):04X}"/>')
        at = found.end()
    parts.append(escape(text[at:]))
    return "".join(parts)


def tag_form(tag: str) -> str:
    parts = tag.strip().replace("_", "-").split("-")
    out = [parts[0].lower()]
    single = len(parts[0]) == 1
    for part in parts[1:]:
        if single:
            out.append(part.lower())
        elif len(part) == 4 and part.isalpha():
            out.append(part.capitalize())
        elif len(part) == 2 and part.isalpha():
            out.append(part.upper())
        else:
            out.append(part.lower())
            single = len(part) == 1
    return "-".join(out)


def direction(tag: str) -> str | None:
    parts = tag.lower().split("-")
    scripts = [part for part in parts[1:] if len(part) == 4 and part.isalpha()]
    if scripts:
        return "rtl" if scripts[0] in RTL_SCRIPTS else None
    return "rtl" if parts[0] in RTL_LANGUAGES else None


class Code:
    __slots__ = ("key", "kind", "data", "equiv", "disp", "type", "subtype")

    def __init__(self, kind, ident, data=None, equiv=None, disp=None, type=None, subtype=None):
        self.kind = kind
        self.key = (kind, ident)
        self.data = data or None
        self.equiv = equiv or None
        self.disp = disp
        self.type = type if type in CODE_TYPES else None
        self.subtype = subtype if self.type else None


def number(source: list[Any], target: list[Any]) -> tuple[str, str, dict[str, dict[str, Any]]]:
    literal = {
        int(found)
        for item in source + target
        if isinstance(item, str)
        for found in PLACEHOLDER.findall(item)
    }
    source_codes = [item for item in source if isinstance(item, Code)]
    target_codes = [item for item in target if isinstance(item, Code)]
    if len(source_codes) > MAX_CODES or len(target_codes) > MAX_CODES:
        raise ExchangeError(f"One segment has more than {MAX_CODES} inline codes")
    numbers: dict[tuple[str, str], int] = {}
    shown: list[int] = []
    for code in source_codes + target_codes:
        found = PLACEHOLDER.fullmatch(code.disp or "")
        if not found:
            break
        shown.append(int(found.group(1)))
    keep = (
        len(shown) == len(source_codes) + len(target_codes)
        and len(set(shown[: len(source_codes)])) == len(source_codes)
        and not literal.intersection(shown)
    )
    if keep:
        for code, value in zip(source_codes + target_codes, shown):
            numbers.setdefault(code.key, value)
    else:
        value = 0
        for code in source_codes + target_codes:
            if code.key not in numbers:
                value += 1
                while value in literal:
                    value += 1
                numbers[code.key] = value

    codes: dict[str, dict[str, Any]] = {}
    for side in (source_codes, target_codes):
        here = {code.key for code in side}
        for code in side:
            name = str(numbers[code.key])
            if name in codes:
                continue
            entry: dict[str, Any] = {"kind": code.kind}
            if code.kind != "empty":
                other = ("close" if code.kind == "open" else "open", code.key[1])
                if other in here:
                    entry["pair"] = numbers[other]
            for field in ("data", "equiv", "type", "subtype"):
                value = getattr(code, field)
                if value:
                    entry[field] = value
            codes[name] = entry

    def join(items: list[Any]) -> str:
        return "".join(
            item if isinstance(item, str) else "{%d}" % numbers[item.key] for item in items
        )

    return join(source), join(target), codes


def character_of(node: Node) -> str:
    try:
        code = int(node.attrs.get("hex", ""), 16)
    except ValueError:
        return ""
    return "" if code > 0x10FFFF or 0xD800 <= code <= 0xDFFF else chr(code)


def data_text(node: Node) -> str:
    return "".join(
        child if isinstance(child, str) else character_of(child) if child.name == "cp" else ""
        for child in node.children
    )


def inline_2(node: Node, data: dict[str, str], notes: list[str]) -> list[Any]:
    out: list[Any] = []
    for child in node.children:
        if isinstance(child, str):
            out.append(child)
            continue
        if child.ns != node.ns:
            continue
        at = child.attrs
        ident = at.get("id", "")
        look = {"type": at.get("type"), "subtype": at.get("subType")}
        if child.name == "cp":
            out.append(character_of(child))
        elif child.name == "ph":
            out.append(
                Code("empty", ident, data.get(at.get("dataRef", "")), at.get("equiv"), at.get("disp"), **look)
            )
        elif child.name == "pc":
            out.append(
                Code("open", ident, data.get(at.get("dataRefStart", "")), at.get("equivStart"), at.get("dispStart"), **look)
            )
            out += inline_2(child, data, notes)
            out.append(
                Code("close", ident, data.get(at.get("dataRefEnd", "")), at.get("equivEnd"), at.get("dispEnd"), **look)
            )
        elif child.name in ("sc", "ec"):
            kind = "open" if child.name == "sc" else "close"
            out.append(
                Code(kind, at.get("startRef") or ident, data.get(at.get("dataRef", "")), at.get("equiv"), at.get("disp"), **look)
            )
        elif child.name == "mrk":
            if at.get("type") == "comment" and at.get("value"):
                notes.append(at["value"])
            out += inline_2(child, data, notes)
        elif child.name == "sm":
            if at.get("type") == "comment" and at.get("value"):
                notes.append(at["value"])
    return out


def inline_1(node: Node) -> list[Any]:
    out: list[Any] = []
    for child in node.children:
        if isinstance(child, str):
            out.append(child)
            continue
        if child.ns != node.ns:
            continue
        at = child.attrs
        ident = at.get("id", "")
        kind, subtype = CTYPE_IN.get(at.get("ctype", ""), (None, None))
        look = {"equiv": at.get("equiv-text"), "type": kind, "subtype": subtype}
        if child.name == "g":
            out.append(Code("open", ident, **look))
            out += inline_1(child)
            out.append(Code("close", ident, **look))
        elif child.name in ("x", "ph"):
            out.append(Code("empty", ident, child.text(), **look))
        elif child.name in ("bx", "bpt"):
            out.append(Code("open", at.get("rid") or ident, child.text(), **look))
        elif child.name in ("ex", "ept"):
            out.append(Code("close", at.get("rid") or ident, child.text(), **look))
        elif child.name == "it":
            side = "close" if at.get("pos") == "close" or at.get("pos") == "end" else "open"
            out.append(Code(side, "it:" + ident, child.text(), **look))
        elif child.name == "mrk":
            out += inline_1(child)
    return out


def inherited(node: Node, name: str) -> str | None:
    if name in node.attrs:
        return node.attrs[name]
    for _local, _ns, attrs in reversed(node.up):
        if name in attrs:
            return attrs[name]
    return None


def made(ident, source, target, state, origin, score, notes, locked, unit, after) -> dict[str, Any]:
    text, translated, codes = number(source, target)
    if len(text) > MAX_TEXT or len(translated) > MAX_TEXT:
        raise ExchangeError(f"Segment {ident} is longer than {MAX_TEXT} characters")
    if not translated:
        state = "new"
        origin = None
        score = None
    elif state == "new":
        state = "draft"
    return {
        "id": ident,
        "source": text,
        "target": translated,
        "state": state,
        "origin": origin,
        "score": score,
        "note": "\n".join(note for note in notes if note),
        "locked": locked,
        "codes": codes,
        "unit": unit,
        "after": after,
    }


def own_metadata(unit: Node) -> tuple[str | None, float | None]:
    origin, score = None, None
    for metadata in unit.nodes("metadata"):
        if not metadata.ns.startswith("urn:oasis:names:tc:xliff:metadata:"):
            continue
        for group in metadata.nodes("metaGroup"):
            if group.attrs.get("category") != "formtranslate":
                continue
            for meta in group.nodes("meta"):
                value = meta.text().strip()
                if meta.attrs.get("type") == "origin" and value in ORIGINS:
                    origin = value
                elif meta.attrs.get("type") == "score":
                    if re.fullmatch(r"[0-9]{1,3}(\.[0-9]{1,6})?", value):
                        score = float(value)
    return origin, score


def plain(items: list[Any]) -> str:
    return "".join(item for item in items if isinstance(item, str))


def unit_2(unit: Node) -> list[dict[str, Any]]:
    own = unit.ns
    name = unit.attrs.get("id", "")
    data: dict[str, str] = {}
    notes: list[str] = []
    parts: list[Node] = []
    for child in unit.nodes():
        if child.ns != own:
            continue
        if child.name == "originalData":
            for entry in child.nodes("data"):
                data[entry.attrs.get("id", "")] = data_text(entry)
        elif child.name == "notes":
            notes += [note.text() for note in child.nodes("note")]
        elif child.name in ("segment", "ignorable"):
            parts.append(child)
    locked = inherited(unit, "translate") == "no"
    origin, score = own_metadata(unit)
    several = sum(part.name == "segment" for part in parts) > 1
    out: list[dict[str, Any]] = []
    place = 0
    for part in parts:
        source = part.first("source")
        target = part.first("target")
        said = list(notes)
        source_items = inline_2(source, data, said) if source else []
        if part.name == "ignorable":
            if out:
                out[-1]["after"] += plain(source_items)
            continue
        place += 1
        target_items = inline_2(target, data, []) if target else []
        ident = f"{name}:{part.attrs.get('id') or place}" if several else name
        state = STATE_2_IN.get(part.attrs.get("state", ""), "draft")
        out.append(
            made(ident, source_items, target_items, state, origin or "import", score, said, locked, name, "")
        )
    return out


def seg_marks(node: Node) -> tuple[list[tuple[str, Node]], list[str]] | None:
    marks: list[tuple[str, Node]] = []
    gaps = [""]
    for child in node.children:
        if isinstance(child, str):
            gaps[-1] += child
        elif child.name == "mrk" and child.attrs.get("mtype") == "seg":
            marks.append((child.attrs.get("mid", ""), child))
            gaps.append("")
        else:
            return None
    return (marks, gaps) if marks else None


def unit_1(unit: Node) -> list[dict[str, Any]]:
    name = unit.attrs.get("id", "")
    source = unit.first("source")
    target = unit.first("target")
    notes = [note.text() for note in unit.nodes("note")]
    locked = inherited(unit, "translate") == "no"
    state, origin = "draft", "import"
    if target is not None:
        state = STATE_1_IN.get(target.attrs.get("state", ""), "draft")
        origin = QUALIFIER_IN.get(target.attrs.get("state-qualifier", ""), "import")
    if unit.attrs.get("approved") == "yes":
        state = "approved"
    cut = unit.first("seg-source")
    pieces = seg_marks(cut) if cut else None
    answers = seg_marks(target) if target else None
    if pieces and (target is None or answers or not target.text().strip()):
        marks, gaps = pieces
        given = dict(answers[0]) if answers else {}
        out = []
        for place, (mid, mark) in enumerate(marks, 1):
            other = given.get(mid)
            ident = f"{name}:{mid or place}" if len(marks) > 1 else name
            out.append(
                made(
                    ident,
                    inline_1(mark),
                    inline_1(other) if other else [],
                    state,
                    origin,
                    None,
                    notes,
                    locked,
                    name,
                    gaps[place],
                )
            )
        return out
    return [
        made(
            name,
            inline_1(source) if source else [],
            inline_1(target) if target else [],
            state,
            origin,
            None,
            notes,
            locked,
            name,
            "",
        )
    ]


def read_xliff(source: Any) -> dict[str, Any]:
    kind = [0]

    def root(name: str, ns: str, attrs: dict[str, str]) -> None:
        version = attrs.get("version", "")
        if name != "xliff":
            raise ExchangeError("This is not an XLIFF file")
        if ns.startswith("urn:oasis:names:tc:xliff:document:2.") and version.startswith("2."):
            kind[0] = 2
        elif version == "1.2" and ns in ("", "urn:oasis:names:tc:xliff:document:1.2"):
            kind[0] = 1
        else:
            raise ExchangeError(f"XLIFF version {version[:20] or 'unknown'} is not supported")

    out: dict[str, Any] = {"src": "", "tgt": "", "document": "", "segments": []}
    files: list[int] = []
    file_ids: list[str] = []
    seen_files: dict[int, int] = {}
    rows: list[tuple[int, dict[str, Any]]] = []
    for unit in stream(source, ("unit", "trans-unit"), root=root):
        root_attrs = unit.up[0][2]
        file = next((entry[2] for entry in unit.up if entry[0] == "file"), {})
        if id(file) not in seen_files:
            seen_files[id(file)] = len(files)
            files.append(file)
            file_ids.append(file.get("id") or str(len(files)))
            if kind[0] == 2:
                src, tgt = root_attrs.get("srcLang", ""), root_attrs.get("trgLang", "")
            else:
                src, tgt = file.get("source-language", ""), file.get("target-language", "")
            src, tgt = tag_form(src), tag_form(tgt)
            if not src:
                raise ExchangeError("The file does not name its source language")
            if len(files) == 1:
                out.update(src=src, tgt=tgt, document=file.get("original", ""))
            elif (src, tgt) != (out["src"], out["tgt"]):
                raise ExchangeError("The file holds more than one pair of languages")
        for row in unit_2(unit) if kind[0] == 2 else unit_1(unit):
            rows.append((seen_files[id(file)], row))
    used: set[str] = set()
    for place, row in rows:
        if len(files) > 1:
            row["id"] = f"{file_ids[place]}:{row['id']}"
        ident = row["id"] or "segment"
        name, copy = ident, 1
        while name in used:
            copy += 1
            name = f"{ident}-{copy}"
        used.add(name)
        row["id"] = name
        out["segments"].append(row)
    return out


def nested(numbers: list[str], codes: dict[str, dict[str, Any]]) -> set[str]:
    open_now: list[str] = []
    good: set[str] = set()
    seen: set[str] = set()
    for name in numbers:
        if name in seen:
            continue
        seen.add(name)
        code = codes[name]
        if code["kind"] == "open":
            open_now.append(name)
        elif code["kind"] == "close":
            pair = str(code.get("pair", ""))
            if pair not in open_now or str(codes[pair].get("pair", "")) != name:
                continue
            if open_now[-1] == pair:
                good.update((pair, name))
            open_now.remove(pair)
    return good


def write_inline(text: str, codes: dict[str, dict[str, Any]], used: set[str]) -> str:
    parts = PLACEHOLDER.split(text)
    order = [name for name in parts[1::2] if name in codes]
    whole = nested(order, codes)
    first = {}
    for place, name in enumerate(order):
        first.setdefault(name, place)

    def together(name: str) -> bool:
        pair = str(codes[name].get("pair", ""))
        if pair not in first or pair not in codes or str(codes[pair].get("pair", "")) != name:
            return False
        opening, closing = (name, pair) if codes[name]["kind"] == "open" else (pair, name)
        return codes[closing]["kind"] == "close" and first[opening] < first[closing]

    out = [content(parts[0])]
    copies: dict[str, int] = {}
    for name, after in zip(parts[1::2], parts[2::2]):
        if name not in codes:
            out.append(f"{{{name}}}" + content(after))
            continue
        code = codes[name]
        copies[name] = copies.get(name, 0) + 1
        ident = name if copies[name] == 1 else f"{name}-{copies[name]}"
        shown = "{" + name + "}"
        data = None
        if code.get("data"):
            data = "d" + name
            used.add(name)
        kind = code["kind"]
        type_ = code.get("type") if code.get("type") in CODE_TYPES else None
        subtype = code.get("subtype") if type_ and SUBTYPE.fullmatch(code.get("subtype") or "") else None
        look = [("type", type_), ("subType", subtype)]
        near = [("dataRef", data), ("disp", shown), ("equiv", code.get("equiv"))]
        if kind == "empty":
            out.append(f"<ph{attributes([('id', ident), *near, *look])}/>")
        elif name in whole and copies[name] == 1:
            if kind == "close":
                out.append("</pc>")
            else:
                other = codes[str(code["pair"])]
                closing = None
                if other.get("data"):
                    closing = "d" + str(code["pair"])
                    used.add(str(code["pair"]))
                out.append(
                    "<pc"
                    + attributes(
                        [
                            ("id", ident),
                            ("dataRefStart", data),
                            ("dataRefEnd", closing),
                            ("dispStart", shown),
                            ("dispEnd", "{%s}" % code["pair"]),
                            ("equivStart", code.get("equiv")),
                            ("equivEnd", other.get("equiv")),
                            *look,
                        ]
                    )
                    + ">"
                )
        else:
            half = copies[name] > 1 or not together(name)
            if kind == "open":
                out.append(
                    f"<sc{attributes([('id', ident), *near, *look, ('isolated', 'yes' if half else None)])}/>"
                )
            elif half:
                out.append(f"<ec{attributes([('id', ident), *near, *look, ('isolated', 'yes')])}/>")
            else:
                out.append(f"<ec{attributes([('startRef', code['pair']), *near, *look])}/>")
        out.append(content(after))
    return "".join(out)


def clean_codes(segment: dict[str, Any]) -> dict[str, dict[str, Any]]:
    codes = {}
    for name, code in (segment.get("codes") or {}).items():
        name = str(name)
        if not re.fullmatch("[1-9][0-9]*", name) or code.get("kind") not in KINDS:
            raise ValueError(f"Segment {segment['id']} has an inline code that cannot be written")
        codes[name] = code
    return codes


def write_unit(segment: dict[str, Any]) -> str:
    codes = clean_codes(segment)
    used: set[str] = set()
    source = write_inline(segment.get("source") or "", codes, used)
    target = write_inline(segment.get("target") or "", codes, used)
    locked = "no" if segment.get("locked") else None
    out = [f"<unit{attributes([('id', segment['id']), ('translate', locked)])}>\n"]
    meta = []
    if segment.get("origin") in ORIGINS:
        meta.append(f'<mda:meta type="origin">{segment["origin"]}</mda:meta>')
    if segment.get("score") is not None:
        score = f"{float(segment['score']):.4f}".rstrip("0").rstrip(".")
        meta.append(f'<mda:meta type="score">{score}</mda:meta>')
    if meta and target:
        out.append(
            '<mda:metadata><mda:metaGroup category="formtranslate">'
            + "".join(meta)
            + "</mda:metaGroup></mda:metadata>\n"
        )
    if segment.get("note"):
        out.append(f"<notes><note>{escape(segment['note'])}</note></notes>\n")
    if used:
        out.append("<originalData>")
        for name in sorted(used, key=int):
            out.append(f'<data id="d{name}">{content(codes[name]["data"])}</data>')
        out.append("</originalData>\n")
    state = STATE_2_OUT.get(segment.get("state") or "", "initial") if target else "initial"
    out.append(f'<segment state="{state}">\n<source>{source}</source>\n')
    if target:
        out.append(f"<target>{target}</target>\n")
    out.append("</segment>\n</unit>\n")
    return "".join(out)


def write_xliff(doc: dict[str, Any]) -> bytes:
    src, tgt = tag_form(doc.get("src") or ""), tag_form(doc.get("tgt") or "")
    if not src or not tgt:
        raise ValueError("Both languages must be named")
    segments = doc.get("segments") or []
    if not segments:
        raise ValueError("There is no segment to write")
    seen: set[str] = set()
    units = []
    for segment in segments:
        ident = str(segment.get("id", ""))
        if not SEGMENT_ID.fullmatch(ident):
            raise ValueError(f"The segment id {ident!r} cannot be written")
        if ident in seen:
            raise ValueError(f"The segment id {ident!r} is used twice")
        seen.add(ident)
        units.append(write_unit({**segment, "id": ident}))
    head = attributes([("version", "2.1"), ("srcLang", src), ("trgLang", tgt), ("xml:space", "preserve")])
    file = attributes(
        [
            ("id", "f1"),
            ("original", doc.get("document") or None),
            ("srcDir", direction(src)),
            ("trgDir", direction(tgt)),
        ]
    )
    text = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<xliff xmlns="{CORE_2}" xmlns:mda="{METADATA}"{head}>\n<file{file}>\n'
        + "".join(units)
        + "</file>\n</xliff>\n"
    )
    return text.encode("utf-8")
