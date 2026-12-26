from . import store
from .catalog import MODELS, Model
from .languages import name

PIVOT = "en"


def _covering(src: str, tgt: str, pool: list[Model]) -> Model | None:
    exact = next((m for m in pool if m.pairs and m.covers(src, tgt)), None)
    return exact or next((m for m in pool if m.covers(src, tgt)), None)


def plan(src: str, tgt: str, data_dir, prefer: str = "") -> list[tuple[Model, str, str]]:
    pool = store.installed_models(data_dir)
    chosen = next((m for m in pool if m.id == prefer and m.covers(src, tgt)), None)
    direct = chosen or _covering(src, tgt, pool)
    if direct:
        return [(direct, src, tgt)]
    if PIVOT not in (src, tgt):
        first, second = _covering(src, PIVOT, pool), _covering(PIVOT, tgt, pool)
        if first and second:
            return [(first, src, PIVOT), (second, PIVOT, tgt)]
    return []


def needs(src: str, tgt: str) -> tuple[str, list[str]]:
    able = [m for m in MODELS if m.covers(src, tgt)]
    able.sort(key=lambda m: not m.pairs)
    names = " or ".join(m.title for m in able)
    return f"No installed model translates {name(src)} to {name(tgt)}. Install {names} first.", [m.id for m in able]


def pairs(data_dir) -> dict:
    pool = store.installed_models(data_dir)
    return {
        "any": sorted({lang for m in pool if not m.pairs for lang in m.languages}),
        "pairs": sorted([list(p) for m in pool for p in m.pairs]),
    }
