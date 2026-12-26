import re

from .languages import UNSPACED

MARK = re.compile(r"\{([1-9][0-9]*)\}")
LETTER = re.compile(r"[^\W\d_]")
EDGE_BEFORE = re.compile(r"(?:\{[1-9][0-9]*\})+(?=\S)")
EDGE_AFTER = re.compile(r"(?<=\S)(?:\{[1-9][0-9]*\})+$")
FORMS = (
    ("{%s}", re.compile(r"\{\s*([0-9]+)\s*\}")),
    ("<%s>", re.compile(r"<\s*([0-9]+)\s*>")),
    ("[%s]", re.compile(r"\[\s*([0-9]+)\s*\]")),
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


def settle(source: str, target: str, lang: str) -> str:
    sides = {}
    for m in MARK.finditer(source):
        sides[m[1]] = (source[m.start() - 1:m.start()], source[m.end():m.end() + 1])
    out, at = "", 0
    for m in MARK.finditer(target):
        left, right = sides.get(m[1], ("", ""))
        gap = target[at:m.start()]
        if left and not left.isspace():
            gap = gap.rstrip()
        elif left and lang not in UNSPACED and (out + gap)[-1:].isalnum():
            gap += " "
        out += gap + m.group()
        at = m.end()
        if right and not right.isspace():
            while target[at:at + 1].isspace():
                at += 1
        elif right and lang not in UNSPACED and target[at:at + 1].isalnum():
            out += " "
    return out + target[at:]


def pieces(text: str) -> list[str]:
    out, at = [], 0
    for m in MARK.finditer(text):
        out += [text[at:m.start()], m.group()]
        at = m.end()
    return out + [text[at:]]
