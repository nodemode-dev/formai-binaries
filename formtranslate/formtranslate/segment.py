import re

from .languages import UNSPACED

ENDS = re.compile(r"(?<=[.!?。！？؟।])[\"'”’»)\]]*\s+(?=\S)|(?<=[。！？])(?=[^\s。！？」』）”’])")
ABBREV = {"mr", "mrs", "ms", "dr", "st", "sr", "jr", "vs", "etc", "e.g", "i.e", "p.ej", "sra", "dra", "z.b", "bzw", "usw", "m", "mme", "mlle", "prof", "ca", "cf", "approx", "resp"}
NUMBERED = {"no", "nr", "núm", "nº", "fig", "figs", "art", "p", "pp", "vol", "ch", "sec", "abb", "abs", "kap", "cap"}
MAX_CHARS = 400


def _abbrev(piece: str, following: str) -> bool:
    bare = piece.rstrip()
    if not bare.endswith("."):
        return False
    words = bare.rstrip(".").split()
    if not words:
        return False
    last = words[-1].lstrip("([\"'“‘«")
    if len(last) == 1 and last.isupper() and last.isascii() and len(words) > 1:
        return True
    low = last.lower()
    return low in ABBREV or low in NUMBERED and following[:1].isdigit()


def _cut(piece: str) -> int:
    cut = max(piece.rfind(c, 0, MAX_CHARS) for c in ",;，、；") + 1
    if cut <= MAX_CHARS // 3:
        cut = piece.rfind(" ", 0, MAX_CHARS) + 1
    return cut if cut > 0 else MAX_CHARS


def sentences(text: str) -> list[str]:
    parts: list[str] = []
    start = 0
    for m in ENDS.finditer(text):
        if _abbrev(text[start:m.start()], text[m.end():]):
            continue
        parts.append(text[start:m.end()])
        start = m.end()
    if start < len(text):
        parts.append(text[start:])
    out: list[str] = []
    for p in parts:
        while len(p) > MAX_CHARS:
            cut = _cut(p)
            out.append(p[:cut])
            p = p[cut:]
        if p:
            out.append(p)
    return out


def split(text: str) -> list[dict]:
    units: list[dict] = []
    lead = ""
    for n, line in enumerate(text.split("\n")):
        for piece in ([""] if n == 0 else ["\n"]) + sentences(line):
            body = piece.strip()
            head = piece if not body else piece[: len(piece) - len(piece.lstrip())]
            if units:
                units[-1]["after"] += head
            else:
                lead += head
            if body:
                units.append({"kind": "sentence", "text": body, "after": piece[len(head) + len(body):]})
    if lead:
        units.insert(0, {"kind": "space", "text": lead, "after": ""})
    return units


def join(units: list[dict], translated: list[str], tgt: str) -> str:
    out: list[str] = []
    done = iter(translated)
    last = len(units) - 1
    for i, u in enumerate(units):
        if u["kind"] != "sentence":
            out.append(u["text"])
            continue
        text = next(done)
        gap = u["after"]
        if i < last and "\n" not in gap:
            gap = "" if tgt in UNSPACED and text[-1:] in "。！？、，；」』" else gap or " "
        out.append(text + gap)
    return "".join(out)
