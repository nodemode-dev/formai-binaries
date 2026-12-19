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
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FOLDERS = ("engine", "tools", "ui")
I18N = HERE / "i18n"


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
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    fp = harvester(args.formpath.resolve())
    keys: set[str] = set()
    for folder in FOLDERS:
        for path in sorted((HERE / folder).rglob("*.ts")):
            fp.harvest_file(path.read_text(encoding="utf-8"), keys)
    ignore = fp.IGNORE
    keys -= set(json.loads(ignore.read_text(encoding="utf-8"))) if ignore.is_file() else set()
    ordered = sorted(keys, key=lambda s: (s.lower(), s))
    files = {I18N / "keys.json": dump(ordered)}
    holes: list[str] = []
    own = json.loads((I18N / "own.json").read_text(encoding="utf-8")) if (I18N / "own.json").is_file() else {}
    for lang in fp.LANGS:
        table = json.loads((fp.LOCALES / f"{lang}.json").read_text(encoding="utf-8"))
        table.update({key: rows[lang] for key, rows in own.items() if lang in rows and key not in table})
        missing = [key for key in ordered if key not in table]
        holes += [f"{lang}: {key}" for key in missing]
        files[I18N / "locales" / f"{lang}.json"] = dump({key: table[key] for key in ordered if key in table})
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
    print(f"  {len(ordered)} keys, {len(fp.LANGS)} languages, {len(holes)} rows missing")
    return 1 if holes else 0


if __name__ == "__main__":
    sys.exit(main())
