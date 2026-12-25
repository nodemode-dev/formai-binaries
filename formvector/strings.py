#!/usr/bin/env python3
"""Copy the interface strings of formvector's engine, tools and ui from FormPath's and FormMorpheus's tables.

    python3 formvector/strings.py --formpath path/to/formpath --formmorpheus path/to/formmorpheus [--check]

The English strings are harvested from engine/, tools/ and ui/ with FormPath's
own harvester (setup/i18n.py, the same rules FormPath's check uses), so the
keys match the rows FormPath translates, plus the literal templates of every
vt, vf and vn call (i18n/text.ts) and of the kit's t, tf and tn (FormPath's
harvester skips lowercase words such as "spot" and strings in brackets such as
"[None]"), named placeholders numbered as FormPath numbers them. A template
needs a two-letter word, except the canvas readouts (READOUTS: W, H, D, X, Y). i18n/keys.json lists the English keys; literals in FormPath's
ignore list or i18n/ignore.json are left out. For each language a row comes
from, in order: FormPath's frontend/src/i18n/locales/<lang>.json (for its 25
languages) or i18n/hand/<lang>.json (Greek, Serbian (Latin), Arabic, Hindi,
which FormPath lacks), then FormMorpheus's tables
(frontend/src/ui/i18n/**/<lang>.ts, es-MX and fr-CA falling back to es and fr),
then i18n/own.json ({key: {lang: text}}), translated by hand. A count
translated with vn needs, in a language whose plural rules have them, rows
under "<other key>#few", "#many", "#two" and "#zero" (PLURALS).

The registry composes some tool names (`${name} Tool`, `${type} Graph Tool`),
which the harvester cannot see. i18n/composed.json lists each composed name
with the key whose row it shares or null; a null one takes its rows from
own.json and the hand tables.

extras/ keeps its own tables (extras/i18n/locales/<lang>.json, kept by hand);
its keys are harvested the same way into extras/i18n/keys.json and its tables
are checked. A key a table lacks takes its row from i18n/own.json, added at the
table's end. With --check nothing is written, and the run fails when a table
here differs from what it would write, any key has no row in any of the 29
languages, a row's {n} placeholders differ from its key's, or a plural row
is missing. Standard library only.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FOLDERS = ("engine", "tools", "ui")
I18N = HERE / "i18n"
EXTRAS = HERE / "extras"
MORE_LANGS = ("el", "sr-Latn", "ar", "hi")
FM_CODE = {"zh-Hans": "zh-CN", "zh-Hant": "zh-TW"}
FM_PARENT = {"es-MX": "es", "fr-CA": "fr"}
PLURALS = {"ru": ("few", "many"), "uk": ("few", "many"), "pl": ("few", "many"), "cs": ("few",), "sr-Latn": ("few",), "ar": ("zero", "two", "few", "many")}
PAIR = re.compile(r"""(['"])((?:\\.|(?!\1).)*)\1\s*:\s*(['"])((?:\\.|(?!\3).)*)\3""")
CALL = re.compile(r"""\b(t|vt|vf|vn|tf|tn)\(\s*(?:[\w.]+,\s*)?(['"])((?:\\.|(?!\2).)*)\2(?:\s*,\s*(['"])((?:\\.|(?!\4).)*)\4)?""")
NAMED = re.compile(r"\{([A-Za-z_]\w*)\}")
WORDS = re.compile(r"[A-Za-z]{2}")
READOUTS = {"W: {0}", "H: {0}", "D: {0}", "X: {0}", "Y: {0}"}
# swatch names that are also names of FormPath's themes, which its tables leave in English
OTHER_NAMES = {"Cocoa", "Dusk"}
CAT = re.compile(r"#(zero|one|two|few|many|other)$")


def unquote(s: str) -> str:
    return re.sub(r"\\(.)", r"\1", s)


def numbered(key: str, row: str) -> tuple[str, str] | None:
    cat = CAT.search(key)
    base = key[: cat.start()] if cat else key
    names: list[str] = []
    for name in NAMED.findall(base):
        if name not in names:
            names.append(name)
    if any(name not in names for name in NAMED.findall(row)):
        return None
    to = {name: f"{{{i}}}" for i, name in enumerate(names)}
    sub = lambda s: NAMED.sub(lambda m: to[m.group(1)], s)
    return sub(base) + (cat.group(0) if cat else ""), sub(row)


def morpheus_rows(root: Path, lang: str) -> dict[str, str]:
    rows: dict[str, str] = {}
    for path in sorted((root / "frontend" / "src" / "ui" / "i18n").rglob(f"{lang}.ts")):
        for m in PAIR.finditer(path.read_text(encoding="utf-8")):
            key, row = unquote(m.group(2)), unquote(m.group(4))
            rows.setdefault(key, row)
            pair = numbered(key, row)
            if pair:
                rows.setdefault(*pair)
    return rows


def harvester(formpath: Path):
    spec = importlib.util.spec_from_file_location("formpath_i18n", formpath / "setup" / "i18n.py")
    if spec is None or spec.loader is None:
        raise SystemExit(f"no setup/i18n.py under {formpath}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def dump(data: object) -> str:
    return json.dumps(data, indent=0, ensure_ascii=False) + "\n"


def read_json(path: Path, default):
    return json.loads(path.read_text(encoding="utf-8")) if path.is_file() else default


def keyed(fp, raw: str) -> str:
    return fp.renumber(fp.named(unquote(raw))).strip()


def harvest(fp, folders, extra: set[str], plurals: set[tuple[str, str]]) -> set[str]:
    keys: set[str] = set()
    for folder in folders:
        for path in sorted(folder.rglob("*.ts")):
            text = path.read_text(encoding="utf-8")
            fp.harvest_file(text, keys)
            for m in CALL.finditer(text):
                first = keyed(fp, m.group(3))
                if not WORDS.search(first) and first not in READOUTS:
                    continue
                extra.add(first)
                if m.group(1) in ("vn", "tn") and m.group(5) is not None:
                    other = keyed(fp, m.group(5))
                    extra.add(other)
                    plurals.add((first, other))
    return keys | extra


def slots(text: str) -> set[str]:
    return set(re.findall(r"\{(\d+)\}", text))


def base_of(key: str) -> str:
    return CAT.sub("", key)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--formpath", type=Path, required=True)
    parser.add_argument("--formmorpheus", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    fp = harvester(args.formpath.resolve())
    fm_root = args.formmorpheus.resolve()
    ignore = set(read_json(fp.IGNORE, [])) | set(read_json(I18N / "ignore.json", []))
    plurals: set[tuple[str, str]] = set()
    keys = harvest(fp, [HERE / f for f in FOLDERS], set(), plurals) - ignore
    composed: dict[str, str | None] = read_json(I18N / "composed.json", {})
    keys |= set(composed)
    ordered = sorted(keys, key=lambda s: (s.lower(), s))
    x_plurals: set[tuple[str, str]] = set()
    x_keys = sorted(harvest(fp, [EXTRAS], set(), x_plurals) - ignore, key=lambda s: (s.lower(), s))

    def plural_rows(lang: str, pairs: set[tuple[str, str]]) -> list[str]:
        return sorted({f"{other}#{cat}" for _, other in pairs for cat in PLURALS.get(lang, ())})

    def fill_composed(table: dict[str, str]) -> None:
        for key, src in composed.items():
            if key not in table and src and src in table:
                table[key] = table[src]
    files = {I18N / "keys.json": dump(ordered), EXTRAS / "i18n" / "keys.json": dump(x_keys)}
    holes: list[str] = []
    own = read_json(I18N / "own.json", {})
    for lang in [*fp.LANGS, *MORE_LANGS]:
        fm = morpheus_rows(fm_root, FM_CODE.get(lang, lang))
        if lang in FM_PARENT:
            fm = {**morpheus_rows(fm_root, FM_PARENT[lang]), **fm}
        first = read_json(fp.LOCALES / f"{lang}.json", {}) if lang in fp.LANGS else read_json(I18N / "hand" / f"{lang}.json", {})
        want = ordered + plural_rows(lang, plurals)
        table: dict[str, str] = {}
        for key in want:
            row = (None if key in OTHER_NAMES else first.get(key) or fm.get(key)) or own.get(key, {}).get(lang)
            if row:
                table[key] = row
        fill_composed(table)
        holes += [f"{lang}: {key}" for key in want if key not in table]
        holes += [f"{lang}: placeholders differ: {key}" for key in want if key in table and slots(table[key]) != slots(base_of(key))]
        files[I18N / "locales" / f"{lang}.json"] = dump({key: table[key] for key in sorted(table, key=lambda s: (s.lower(), s))})
        extras_path = EXTRAS / "i18n" / "locales" / f"{lang}.json"
        extras = read_json(extras_path, {})
        given = {key: own[key][lang] for key in x_keys + plural_rows(lang, x_plurals) if not extras.get(key) and own.get(key, {}).get(lang)}
        if given:
            extras.update(given)
            files[extras_path] = dump(extras)
        for key in x_keys + plural_rows(lang, x_plurals):
            if not extras.get(key):
                holes.append(f"{lang}: extras: {key}")
            elif slots(extras[key]) != slots(base_of(key)):
                holes.append(f"{lang}: extras: placeholders differ: {key}")
    if args.check:
        stale = [path.relative_to(HERE).as_posix() for path, text in files.items() if not path.is_file() or path.read_text(encoding="utf-8") != text]
        for line in stale:
            print(f"  differs: {line}")
        for line in holes:
            print(f"  no row: {line}")
        return 1 if stale or holes else 0
    (I18N / "locales").mkdir(parents=True, exist_ok=True)
    for path, text in files.items():
        path.write_text(text, encoding="utf-8")
    print(f"  {len(ordered)} keys, {len(x_keys)} extras keys, {len(fp.LANGS) + len(MORE_LANGS)} languages, {len(holes)} rows missing or wrong")
    for line in holes[:40]:
        print(f"  no row: {line}")
    return 1 if holes else 0


if __name__ == "__main__":
    sys.exit(main())
