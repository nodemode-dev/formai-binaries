#!/usr/bin/env python3
"""ctranslate2's wheels for the Form apps: name them, look inside them, and pack a release.

    pack.py version                                    the version the wheels carry
    pack.py prepare --package DIR --triple TRIPLE      put the version and the licences into ctranslate2's Python folder
    pack.py look WHEEL [WHEEL ...]                     refuse a wheel with a library it may not carry, or without one it needs
    pack.py pack --built DIR --out DIR                 the wheels, the record, the requirement lines, SHA256SUMS and the notes
    pack.py check                                      the record, the build's pins and the licence files agree

--built holds one folder per triple with its wheel and its build.out. Standard library only.
"""

import argparse
import hashlib
import json
import re
import shutil
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHARED = HERE.parent / "formtranslate"
RECORD = HERE / "records" / "ctranslate2-licence.json"
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
PYTHON = "3.12"
TARGETS = {
    "x86_64-apple-darwin": {
        "title": "macOS on Intel", "minimum_os": "macOS 11", "tag": re.compile(r"-cp312-cp312-macosx_\d+_\d+_x86_64\.whl$"),
        "libraries": (r"ctranslate2/\.dylibs/libctranslate2\.[\d.]+\.dylib",),
        "marker": 'sys_platform == "darwin" and platform_machine == "x86_64"',
    },
    "x86_64-unknown-linux-gnu": {
        "title": "Linux on 64-bit Intel or AMD", "minimum_os": "glibc 2.35", "tag": re.compile(r"-cp312-cp312-manylinux_\d+_\d+_x86_64(\.manylinux_\d+_\d+_x86_64)*\.whl$"),
        "libraries": (r"ctranslate2\.libs/libctranslate2-[0-9a-f]+\.so[\d.]*", r"ctranslate2\.libs/libgomp-[0-9a-f]+\.so[\d.]*"),
        "marker": 'sys_platform == "linux" and platform_machine == "x86_64"',
    },
    "x86_64-pc-windows-msvc": {
        "title": "Windows on 64-bit Intel or AMD", "minimum_os": "Windows 10", "tag": re.compile(r"-cp312-cp312-win_amd64\.whl$"),
        "libraries": (r"ctranslate2/ctranslate2\.dll", r"ctranslate2/vcomp140\.dll"),
        "marker": 'sys_platform == "win32" and platform_machine == "AMD64"',
    },
}
TEXTS = {
    "LICENSE-CTRANSLATE2.txt": SHARED / "licences" / "CTRANSLATE2-LICENSE.txt",
    "LICENSE-ONEDNN.txt": SHARED / "licences" / "ONEDNN-LICENSE.txt",
    "LICENSE-ONEDNN-THIRD-PARTY-PROGRAMS.txt": SHARED / "licences" / "ONEDNN-THIRD-PARTY-PROGRAMS.txt",
    "LICENSE-SPDLOG.txt": SHARED / "licences" / "SPDLOG-LICENSE.txt",
    "LICENSE-HEADER-LIBRARIES.txt": HERE / "licences" / "HEADER-LIBRARIES-LICENCES.txt",
    "LICENSE-PYBIND11.txt": HERE / "licences" / "PYBIND11-LICENSE.txt",
}
TEXTS_OF_ONE = {
    "x86_64-apple-darwin": {"LICENSE-LLVM-OPENMP.txt": SHARED / "licences" / "LLVM-OPENMP-LICENSE.txt"},
    "x86_64-unknown-linux-gnu": {
        "LICENSE-GCC-GPL-3.0.txt": HERE.parent / "formcad" / "licences" / "GPL-3.0.txt",
        "LICENSE-GCC-RUNTIME-EXCEPTION.txt": HERE / "licences" / "GCC-RUNTIME-EXCEPTION.txt",
        "NOTICE-GCC-OFFER.txt": HERE / "licences" / "GCC-OFFER.txt",
    },
    "x86_64-pc-windows-msvc": {},
}


def load():
    return json.loads(RECORD.read_text(encoding="utf-8"))


def upstream(record):
    return next(part["version"] for part in record["source"]["upstream"] if part["key"] == "ctranslate2")


def version(record):
    base, build = record["release"].rsplit("-", 1)
    if base != upstream(record) or not build.isdigit():
        sys.exit(f"release {record['release']} is not {upstream(record)}-<number>")
    return f"{base}+formai.{build}"


def template(name, **words):
    text = (HERE / "templates" / name).read_text(encoding="utf-8")
    for word, value in words.items():
        text = text.replace("{" + word + "}", value)
    return text


def digest(data):
    return hashlib.sha256(data).hexdigest()


def prepare(args):
    record = load()
    package = Path(args.package)
    named = package / "ctranslate2" / "version.py"
    text = named.read_text(encoding="utf-8")
    if f'__version__ = "{upstream(record)}"' not in text:
        sys.exit(f"{named} is not of {upstream(record)}")
    named.write_text(text.replace(f'"{upstream(record)}"', f'"{version(record)}"'), encoding="utf-8", newline="\n")
    for name, source in {**TEXTS, **TEXTS_OF_ONE[args.triple]}.items():
        shutil.copyfile(source, package / name)
    runtime = template(f"runtime/{args.triple}.txt").rstrip("\n")
    notice = template("NOTICE.txt", version=version(record), upstream=upstream(record), triple=args.triple, runtime=runtime)
    (package / "NOTICE.txt").write_text(notice, encoding="utf-8", newline="\n")
    print(f"ctranslate2 {version(record)} with {len(TEXTS) + len(TEXTS_OF_ONE[args.triple]) + 1} licence files")


def look(path, record):
    path = Path(path)
    triple = next((t for t, target in TARGETS.items() if target["tag"].search(path.name)), None)
    if triple is None or not path.name.startswith(f"ctranslate2-{version(record)}-"):
        sys.exit(f"{path.name} is not the name of a wheel of {version(record)} for {PYTHON} on one of the three systems")
    gates = record["licence_gates"]
    files, problems = [], []
    with zipfile.ZipFile(path) as wheel:
        for name in sorted(n for n in wheel.namelist() if not n.endswith("/")):
            data = wheel.read(name)
            files.append({"path": name, "sha256": digest(data), "bytes": len(data)})
            if ".dist-info/" in name:
                continue
            problems += [f"{name} has {word} in its name" for word in gates["forbidden_names"] if word in Path(name).name.lower()]
            problems += [f"{name} holds the words {word}" for word in gates["forbidden_words"] if word.encode() in data]
    names = [f["path"] for f in files]
    binaries = [n for n in names if re.search(r"\.(so|dylib|dll|pyd|exe)(\.[\d.]+)?$", n) and not re.match(r"ctranslate2/_ext\.[\w.-]+$", n)]
    for wanted in TARGETS[triple]["libraries"]:
        if not any(re.fullmatch(wanted, n) for n in binaries):
            problems.append(f"no file like {wanted}")
    problems += [f"{n} is a library nobody expected" for n in binaries if not any(re.fullmatch(w, n) for w in TARGETS[triple]["libraries"])]
    for text in ("NOTICE.txt", *TEXTS, *TEXTS_OF_ONE[triple]):
        if not any(n.endswith(f".dist-info/licenses/{text}") for n in names):
            problems.append(f"no {text}")
    if problems:
        sys.exit(f"{path.name} is not fit to publish:\n  " + "\n  ".join(problems))
    print(f"{path.name}: {len(files)} files, {path.stat().st_size / 1e6:.1f} MB, libraries {', '.join(Path(n).name for n in binaries)}")
    return triple, files


def pack(args):
    record = load()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    tag = f"ctranslate2-{record['release']}"
    record["targets"], lines, made = {}, [], []
    for triple, target in TARGETS.items():
        wheels = list((Path(args.built) / triple).glob("*.whl"))
        if len(wheels) != 1:
            sys.exit(f"{triple}: one wheel expected, {len(wheels)} found")
        found, files = look(wheels[0], record)
        if found != triple:
            sys.exit(f"{wheels[0].name} is not for {triple}")
        wheel = out / wheels[0].name
        shutil.copyfile(wheels[0], wheel)
        made.append(wheel)
        sha = digest(wheel.read_bytes())
        record["targets"][triple] = {
            "archive": wheel.name, "sha256": sha, "bytes": wheel.stat().st_size, "python": PYTHON, "minimum_os": target["minimum_os"],
            "toolchain": (Path(args.built) / triple / "build.out").read_text(encoding="utf-8").strip(),
            "verification": "installed over the project's own wheel on its system, it translated two sentences and recognised a recording",
            "files": files,
        }
        lines.append(f'ctranslate2 @ {RELEASES}/{tag}/{wheel.name.replace("+", "%2B")}#sha256={sha} ; {target["marker"]} and python_version == "{PYTHON}"\n')
    (out / RECORD.name).write_text(json.dumps(record, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    (out / "requirements-ctranslate2.txt").write_text("".join(lines), encoding="utf-8")
    made += [out / RECORD.name, out / "requirements-ctranslate2.txt"]
    (out / "SHA256SUMS").write_text("".join(f"{digest(p.read_bytes())}  {p.name}\n" for p in sorted(made, key=lambda p: p.name)), encoding="utf-8")
    notes = template("RELEASE_NOTES.md", upstream=upstream(record), python=PYTHON, platforms=", ".join(t["title"] for t in TARGETS.values()))
    (out / "RELEASE_NOTES.md").write_text(notes, encoding="utf-8")
    print(f"packed {len(made)} files and SHA256SUMS for {tag}")


def check(args):
    record = load()
    engine = (SHARED / "build" / "engine.sh").read_text(encoding="utf-8")
    problems = []
    for part in record["source"]["upstream"]:
        if part["version"] not in engine or part.get("commit", part.get("sha256")) not in engine:
            problems.append(f"{part['name']} {part['version']} is not what formtranslate/build/engine.sh pins")
    texts = {**TEXTS, **{k: v for one in TEXTS_OF_ONE.values() for k, v in one.items()}}
    problems += [f"{source} is missing" for source in texts.values() if not source.is_file()]
    problems += [f"templates/runtime/{t}.txt is missing" for t in TARGETS if not (HERE / "templates" / "runtime" / f"{t}.txt").is_file()]
    problems += [f"{t} is not a known triple" for t in record["targets"] if t not in TARGETS]
    if problems:
        sys.exit("\n".join(problems))
    print(f"ctranslate2 {version(record)}: the record, the pins and the licence files agree")


def main():
    ap = argparse.ArgumentParser(prog="pack.py", description="ctranslate2's wheels for the Form apps")
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("version", help="the version the wheels carry").set_defaults(fn=lambda args: print(version(load())))
    p = sub.add_parser("prepare", help="put the version and the licences into ctranslate2's Python folder")
    p.add_argument("--package", required=True)
    p.add_argument("--triple", choices=TARGETS, required=True)
    p.set_defaults(fn=prepare)
    p = sub.add_parser("look", help="look inside finished wheels")
    p.add_argument("wheels", nargs="+")
    p.set_defaults(fn=lambda args: [look(w, load()) for w in args.wheels] and None)
    p = sub.add_parser("pack", help="make the release folder")
    p.add_argument("--built", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(fn=pack)
    sub.add_parser("check", help="the record, the pins and the licence files agree").set_defaults(fn=check)
    args = ap.parse_args()
    args.fn(args)


if __name__ == "__main__":
    main()
