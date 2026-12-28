import re

from .languages import UNSPACED

MARK = re.compile(r"\{([1-9][0-9]*)\}")
LETTER = re.compile(r"[^\W\d_]")
EDGE_BEFORE = re.compile(r"(?:\{[1-9][0-9]*\})+(?=\S)")
EDGE_AFTER = re.compile(r"(?<=\S)(?:\{[1-9][0-9]*\})+$")
FORMS = (
    ("{%s}", re.compile(r"\{\s*([0-9]+)\s*\}")),
    ("[%s]", re.compile(r"\[\s*([0-9]+)\s*\]")),
    ("(%s)", re.compile(r"\(\s*([0-9]+)\s*\)")),
    (" X%s ", re.compile(r"(?<![^\W\d_])[Xx]\s?([0-9]+)(?![0-9])")),
)


def of(text: str) -> list[str]:
    return MARK.findall(text)


def whole(source: str, target: str) -> bool:
    return sorted(of(source)) == sorted(of(target))


def has_letters(text: str) -> bool:
    return bool(LETTER.search(MARK.sub("", text)))


def fits(form: int, text: str) -> bool:
    return form == 0 or not FORMS[form][1].search(text)


def hide(text: str, form: int) -> str:
    return MARK.sub(lambda m: FORMS[form][0] % m[1], text)


def show(text: str, form: int) -> str:
    return FORMS[form][1].sub(lambda m: f"{{{m[1]}}}", text)


def peel(text: str) -> tuple[str, str, str]:
    before = EDGE_BEFORE.match(text)
    head = before.group() if before else ""
    after = EDGE_AFTER.search(text, len(head))
    tail = after.group() if after else ""
    body = text[len(head): len(text) - len(tail)]
    if (head or tail) and body.strip() and not of(body):
        return head, body, tail
    return "", text, ""


def _gap(source_side: str, neighbour: str, space: str, lang: str) -> str:
    if not neighbour:
        return ""
    if lang in UNSPACED and not neighbour.isascii():
        return ""
    if not source_side or source_side.isspace():
        return space or (" " if neighbour.isalnum() and lang not in UNSPACED else "")
    if source_side.isalnum() or not neighbour.isalnum():
        return ""
    return " "


def settle(source: str, target: str, lang: str) -> str:
    sides = {m[1]: (source[m.start() - 1:m.start()], source[m.end():m.end() + 1]) for m in MARK.finditer(source)}
    parts = pieces(target)
    for i in range(1, len(parts), 2):
        left, right = sides.get(parts[i][1:-1], ("", ""))
        before, after = parts[i - 1], parts[i + 1]
        bare = before.rstrip()
        if bare or i == 1:
            parts[i - 1] = bare + _gap(left, bare[-1:], before[len(bare):], lang)
        elif not left.isspace():
            parts[i - 1] = ""
        bare = after.lstrip()
        if bare or i == len(parts) - 2:
            parts[i + 1] = _gap(right, bare[:1], after[: len(after) - len(bare)], lang) + bare
    return "".join(parts)


def pieces(text: str) -> list[str]:
    out, at = [], 0
    for m in MARK.finditer(text):
        out += [text[at:m.start()], m.group()]
        at = m.end()
    return out + [text[at:]]
