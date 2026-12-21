"""The bundle's figures this pack never carries: each could be read as a person under 18, or blends into one.

convert.py stops on an entry or a shape key that names one of them, and pack.py checks the committed text for them.
Names are compared without case, spaces, punctuation or digits.
"""

import re

SOURCES = (
    "Body Female - Stylized",
    "Body Male - Stylized",
    "Body Female - Primitive (Stylized)",
    "Body Male - Primitve (Stylized)",
    "Head - Stylized",
    "GEO-body_female_stylized",
    "GEO-body_male_stylized",
    "GEO-head_stylized",
)
IDS = ("body-female-stylized", "body-male-stylized", "body-female-primitive-stylized", "body-male-primitive-stylized", "head-stylized")
KEYS = ("Real_Kid", "Toon_Anime_Kid", "Toon_FEMALE", "Toon_MALE", "Toon Animal", "Suzanne")


def plain(name: str) -> str:
    return re.sub(r"[^a-z]", "", name.lower())


def problems(entries: list[dict]) -> list[str]:
    sources, ids, keys = ({plain(n) for n in names} for names in (SOURCES, IDS, KEYS))
    found = []
    for entry in entries:
        source = entry.get("collection") or entry.get("object") or ""
        if plain(source) in sources or plain(entry["id"]) in ids:
            found.append(f"{entry['id']}: {source} is a figure this pack never carries")
        found += [f"{entry['id']}: {key} is a shape key this pack never carries" for key in entry.get("keys", {}) if plain(key) in keys]
        if entry["category"] in ("body", "head") and entry["style"] == "stylized":
            found.append(f"{entry['id']}: no stylized body or head is carried")
    return found
