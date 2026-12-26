import json
import os
from dataclasses import dataclass
from pathlib import Path

from .languages import LANGUAGES

PINS = json.loads(Path(__file__).with_name("pins.json").read_text(encoding="utf-8"))
HOST = "https://huggingface.co"


def host() -> str:
    return (os.environ.get("FORMTRANSLATE_MODEL_HOST") or HOST).rstrip("/")


@dataclass(frozen=True)
class Model:
    id: str
    title: str
    summary: str
    licence: str
    licence_url: str
    pairs: tuple[tuple[str, str], ...] = ()
    languages: tuple[str, ...] = ()
    recommended: bool = False

    @property
    def pin(self) -> dict:
        return PINS[self.id]

    @property
    def size(self) -> int:
        return sum(f["size"] for f in self.pin["files"])

    def covers(self, src: str, tgt: str) -> bool:
        if self.pairs:
            return (src, tgt) in self.pairs
        return src != tgt and src in self.languages and tgt in self.languages

    def source_url(self) -> str:
        return f"{HOST}/{self.pin['repo']}/tree/{self.pin['revision']}"

    def file_url(self, path: str) -> str:
        return f"{host()}/{self.pin['repo']}/resolve/{self.pin['revision']}/{path}"

    def entry(self) -> dict:
        return {
            "id": self.id, "title": self.title, "summary": self.summary, "licence": self.licence, "licenceUrl": self.licence_url,
            "size": self.size, "source": self.source_url(), "repo": self.pin["repo"], "revision": self.pin["revision"],
            "pairs": [list(p) for p in self.pairs], "languages": list(self.languages), "recommended": self.recommended,
        }


def _opus(src: str, tgt: str) -> Model:
    return Model(
        f"opus-{src}-{tgt}", f"OPUS-MT {LANGUAGES[src][0]} to {LANGUAGES[tgt][0]}",
        f"A small, fast model for one direction only, {LANGUAGES[src][0]} to {LANGUAGES[tgt][0]}, from the University of Helsinki's OPUS-MT.",
        "Apache-2.0", "https://huggingface.co/Helsinki-NLP", pairs=((src, tgt),),
    )


MODELS: list[Model] = [
    Model(
        "m2m100-418m", "M2M100 (any to any)",
        f"Translates directly between any two of {len(LANGUAGES)} languages. The one to start with: every pair works with it.",
        "MIT", "https://huggingface.co/facebook/m2m100_418M", languages=tuple(sorted(LANGUAGES)), recommended=True,
    ),
    _opus("es", "en"), _opus("fr", "en"), _opus("de", "en"), _opus("en", "de"), _opus("it", "en"), _opus("ja", "en"),
]
BY_ID = {m.id: m for m in MODELS}
