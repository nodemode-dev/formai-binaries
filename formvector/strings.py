#!/usr/bin/env python3
"""Copy the interface strings of formvector's engine, tools and ui from FormPath's tables.

    python3 formvector/strings.py --formpath path/to/formpath [--check]

The English strings are harvested from engine/, tools/ and ui/ with FormPath's
own harvester (setup/i18n.py, the same rules FormPath's check uses), so the
keys match the rows FormPath translates. Each language's rows are copied
unedited from FormPath's frontend/src/i18n/locales/<lang>.json into
i18n/locales/<lang>.json here; i18n/keys.json lists the English keys. A
string the library added itself, with no row in FormPath, is translated by
hand in i18n/own.json ({key: {lang: text}}), used only where FormPath has none.
extras/ keeps its own strings and is not read. With --check nothing is
written, and the run fails when a table here differs from what it would write
or a key has no row in a language. Standard library only.

FormPath has no Greek, Serbian (Latin), Arabic or Hindi; FormMorpheus has. For
those four, --formmorpheus path/to/formmorpheus copies the rows FormMorpheus's
own tables (frontend/src/ui/i18n/**/<lang>.ts) hold for a key, and
i18n/hand/<lang>.json, translated by hand, gives the rest. Their tables must
hold every string of tools/ and ui/ (the tools' names, hints and options);
an engine-only string with no row falls back to English.

The registry composes some tool names (`${name} Tool`, `${type} Graph Tool`),
which the harvester cannot see. i18n/composed.json lists each composed name
with the key whose row it shares (a Symbolism tool's name row already names
the tool in FormPath's tables) or null; a null one takes its rows from
own.json and the hand tables. Every language must have them. Without
--formmorpheus their tables are only checked.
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
MORE_LANGS = ("el", "sr-Latn", "ar", "hi")
PAIR = re.compile(r"""(['"])((?:\\.|(?!\1).)*)\1\s*:\s*(['"])((?:\\.|(?!\3).)*)\3""")


def unquote(s: str) -> str:
    return re.sub(r"\\(.)", r"\1", s)


def morpheus_rows(root: Path, lang: str) -> dict[str, str]:
    rows: dict[str, str] = {}
    for path in sorted((root / "frontend" / "src" / "ui" / "i18n").rglob(f"{lang}.ts")):
        for m in PAIR.finditer(path.read_text(encoding="utf-8")):
            rows.setdefault(unquote(m.group(2)), unquote(m.group(4)))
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


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--formpath", type=Path, required=True)
    parser.add_argument("--formmorpheus", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    fp = harvester(args.formpath.resolve())
    keys: set[str] = set()
    for folder in FOLDERS:
        for path in sorted((HERE / folder).rglob("*.ts")):
            fp.harvest_file(path.read_text(encoding="utf-8"), keys)
    ignore = fp.IGNORE
    keys -= set(json.loads(ignore.read_text(encoding="utf-8"))) if ignore.is_file() else set()
    composed: dict[str, str | None] = json.loads((I18N / "composed.json").read_text(encoding="utf-8")) if (I18N / "composed.json").is_file() else {}
    keys |= set(composed)
    ordered = sorted(keys, key=lambda s: (s.lower(), s))

    def fill_composed(table: dict[str, str]) -> None:
        for key, src in composed.items():
            if key not in table and src and src in table:
                table[key] = table[src]
    files = {I18N / "keys.json": dump(ordered)}
    holes: list[str] = []
    own = json.loads((I18N / "own.json").read_text(encoding="utf-8")) if (I18N / "own.json").is_file() else {}
    for lang in fp.LANGS:
        table = json.loads((fp.LOCALES / f"{lang}.json").read_text(encoding="utf-8"))
        table.update({key: rows[lang] for key, rows in own.items() if lang in rows and key not in table})
        fill_composed(table)
        missing = [key for key in ordered if key not in table]
        holes += [f"{lang}: {key}" for key in missing]
        files[I18N / "locales" / f"{lang}.json"] = dump({key: table[key] for key in ordered if key in table})
    tool_keys: set[str] = set()
    for folder in ("tools", "ui"):
        for path in sorted((HERE / folder).rglob("*.ts")):
            fp.harvest_file(path.read_text(encoding="utf-8"), tool_keys)
    tool_keys |= set(composed)
    for lang in MORE_LANGS:
        out = I18N / "locales" / f"{lang}.json"
        if args.formmorpheus:
            fm = morpheus_rows(args.formmorpheus.resolve(), lang)
            hand_path = I18N / "hand" / f"{lang}.json"
            hand = json.loads(hand_path.read_text(encoding="utf-8")) if hand_path.is_file() else {}
            table = {key: fm[key] if key in fm else hand[key] for key in ordered if key in fm or key in hand}
            table.update({key: rows[lang] for key, rows in own.items() if lang in rows and key not in table})
            fill_composed(table)
            files[out] = dump({key: table[key] for key in ordered if key in table})
        else:
            table = json.loads(out.read_text(encoding="utf-8")) if out.is_file() else {}
        holes += [f"{lang}: {key}" for key in ordered if key in tool_keys and key not in table]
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
    print(f"  {len(ordered)} keys, {len(fp.LANGS) + len(MORE_LANGS)} languages, {len(holes)} rows missing")
    return 1 if holes else 0


if __name__ == "__main__":
    sys.exit(main())
