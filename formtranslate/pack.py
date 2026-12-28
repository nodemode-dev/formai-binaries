#!/usr/bin/env python3
"""Pack formtranslate, the translation library the Form apps share, into its release archive.

    python3 formtranslate/pack.py [--out DIR] [--ref REF] [--check] [--with DIR]

The files come from git, from REF (HEAD by default), never from the working
tree, so the same commit always gives the same archive: entries sorted, every
time 0, owner and group 0 with no names, files 0644 and folders 0755, and no
compression, as for formvector. It is formtranslate-<version>.tar with one top
folder formtranslate-<version>/ holding README.md, SPEC.md, LICENSE, NOTICE.md,
requirements.txt and the folders formtranslate, vectors and install. The
version is the one in formtranslate/version.py. The worker programs are not in
it: tools/ftworker.py packs those.

Before packing, every import must come from the standard library, from the
package itself, or be ctranslate2 or sentencepiece, which the app installs;
otherwise nothing is packed.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record
to DIR (formtranslate/dist by default, which git ignores), and writes the
record records/formtranslate-<version>.json here. With --check it writes
nothing here and fails when the record's version, asset, SHA-256 or file count
differ from a fresh pack. --with DIR adds the files of another formtranslate
folder that git does not have here yet; that archive is for local use, so the
record goes to DIR of --out only and says so.
Standard library only.
"""

from __future__ import annotations

import argparse
import ast
import hashlib
import io
import json
import posixpath
import re
import subprocess
import sys
import tarfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "formtranslate"
TOP_FILES = ("README.md", "SPEC.md", "LICENSE", "NOTICE.md", "requirements.txt")
TOP_FOLDERS = ("formtranslate", "vectors", "install")
LEFT_OUT = ("HASHOUT_LOG.md",)
REQUIRED = ("README.md", "LICENSE", "NOTICE.md", "requirements.txt", "formtranslate/version.py", "formtranslate/engine.py", "formtranslate/worker.py", "formtranslate/pins.json", "install/formtranslate.py")
CONTRACT = ("SPEC.md", "formtranslate/memory.py", "formtranslate/terms.py", "formtranslate/exchange.py", "formtranslate/checks.py")
APP_HAS = {"formtranslate/ct2.py": {"ctranslate2", "sentencepiece"}}
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
CHECKED = ("version", "asset", "sha256", "files")


def git(*args: str) -> bytes:
    return subprocess.run(["git", "-C", str(REPO), *args], check=True, capture_output=True).stdout


def packed(path: str) -> bool:
    inner = path[len(FOLDER) + 1:]
    if posixpath.basename(inner) in LEFT_OUT:
        return False
    return inner in TOP_FILES or inner.split("/", 1)[0] in TOP_FOLDERS and "/" in inner


def tree(ref: str) -> dict[str, bytes]:
    listing = git("ls-tree", "-r", "-z", "--full-tree", ref, "--", FOLDER + "/").split(b"\0")
    files: dict[str, bytes] = {}
    for line in filter(None, listing):
        meta, path = line.decode("utf-8").split("\t", 1)
        mode, kind, blob = meta.split()
        if kind != "blob" or not packed(path):
            continue
        if mode not in ("100644", "100755"):
            raise SystemExit(f"{path}: mode {mode} is not a plain file")
        files[path[len(FOLDER) + 1:]] = git("cat-file", "blob", blob)
    missing = [name for name in REQUIRED if name not in files]
    if missing:
        raise SystemExit(f"not committed at {ref}: {', '.join(missing)}")
    return files


def beside(folder: Path, files: dict[str, bytes]) -> int:
    added = 0
    for path in sorted(p for p in folder.rglob("*") if p.is_file() and not p.is_symlink()):
        inner = path.relative_to(folder).as_posix()
        if inner in files or "__pycache__" in inner or not packed(f"{FOLDER}/{inner}"):
            continue
        files[inner] = path.read_bytes()
        added += 1
    return added


def version_of(files: dict[str, bytes]) -> str:
    match = re.search(r'^VERSION = "(\d+\.\d+\.\d+)"$', files["formtranslate/version.py"].decode("utf-8"), re.M)
    if not match:
        raise SystemExit("formtranslate/version.py has no VERSION like 0.1.0")
    return match.group(1)


def outside(files: dict[str, bytes]) -> list[str]:
    found = []
    for name, data in sorted(files.items()):
        text = data.decode("utf-8")
        if name.endswith(".py"):
            for node in ast.walk(ast.parse(text, name)):
                names = [a.name for a in node.names] if isinstance(node, ast.Import) else [node.module or ""] if isinstance(node, ast.ImportFrom) and not node.level else []
                allowed = sys.stdlib_module_names | APP_HAS.get(name, set())
                found += [f"{name}: imports {n}" for n in names if n.split(".", 1)[0] not in allowed]
    return found


def member(name: str, size: int = 0, folder: bool = False) -> tarfile.TarInfo:
    info = tarfile.TarInfo(name)
    info.type = tarfile.DIRTYPE if folder else tarfile.REGTYPE
    info.size, info.mode, info.mtime = size, 0o755 if folder else 0o644, 0
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    return info


def build(files: dict[str, bytes], top: str) -> bytes:
    every: set[str] = set()
    for name in files:
        parts = name.split("/")[:-1]
        every.update("/".join(parts[:i]) for i in range(1, len(parts) + 1))
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.PAX_FORMAT) as bundle:
        bundle.addfile(member(top, folder=True))
        for folder in sorted(every):
            bundle.addfile(member(f"{top}/{folder}", folder=True))
        for name in sorted(files):
            bundle.addfile(member(f"{top}/{name}", len(files[name])), io.BytesIO(files[name]))
    return raw.getvalue()


def recheck(archive: bytes, files: dict[str, bytes], top: str) -> list[str]:
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:") as bundle:
        found = {}
        for info in bundle.getmembers():
            if not (info.name == top or info.name.startswith(top + "/")):
                return [f"{info.name} is outside {top}/"]
            if info.isfile():
                handle = bundle.extractfile(info)
                found[info.name[len(top) + 1:]] = handle.read() if handle else b""
    return [] if found == files else ["the archive does not hold exactly the packed files"]


def source_commit(ref: str) -> str:
    paths = [f"{FOLDER}/{name}" for name in TOP_FILES] + [f"{FOLDER}/{name}/" for name in TOP_FOLDERS]
    return git("log", "-1", "--format=%H", ref, "--", *paths).decode().strip()


def notes(version: str, asset: str, sha: str) -> str:
    return "\n".join([
        f"# formtranslate {version} for the Form apps",
        "",
        "Translation on the person's own computer, as a Python package the Form apps share: the engine and its worker,",
        "the translation memory, the terms, the exchange files and the checks. Source only, Apache-2.0. No model is inside;",
        "each is downloaded when a person asks for it and is checked against its pinned SHA-256.",
        "",
        f"An app downloads `{RELEASES}/formtranslate-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{sha}`), and unpacks the package",
        "to `backend/vendor/formtranslate/`; if the hash differs, nothing is installed.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing")
    parser.add_argument("--with", dest="beside", type=Path, metavar="DIR", help="add the files git lacks here from another formtranslate folder, for local use")
    args = parser.parse_args()
    if args.beside and args.check:
        parser.error("--check compares what git holds; it does not take --with")
    files = tree(args.ref)
    if args.beside and not beside(args.beside, files):
        raise SystemExit(f"{args.beside} has nothing to add")
    version = version_of(files)
    found = outside(files)
    if found:
        raise SystemExit("imports that leave the package:\n  " + "\n  ".join(found))
    top = f"formtranslate-{version}"
    asset = f"{top}.tar"
    archive = build(files, top)
    found = recheck(archive, files, top)
    if found:
        raise SystemExit("; ".join(found))
    sha = hashlib.sha256(archive).hexdigest()
    record = {
        "schema": 1,
        "library": "formtranslate",
        "package": "formtranslate",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": sha,
        "bytes": len(archive),
        "files": len(files),
        "source": {
            "repository": "nodemode-dev/formai-binaries",
            "path": FOLDER,
            "commit": source_commit(args.ref),
            "note": "the commit that last changed a packed file when the record was written; a commit signed on merge gets a new hash, the sha256 is what binds the archive",
        },
        "licence": "Apache-2.0",
        "documents": {name: hashlib.sha256(files[name]).hexdigest() for name in ("LICENSE", "NOTICE.md", "SPEC.md") if name in files},
        "dependencies": {
            "ctranslate2": {"version": "4.9.2", "licence": "MIT", "inside": False},
            "sentencepiece": {"version": "0.2.3", "licence": "Apache-2.0", "inside": False},
        },
    }
    lacking = [name for name in CONTRACT if name not in files]
    if lacking:
        record["lacking"] = lacking
    if args.beside:
        record["local"] = "packed with files that were not committed together; for local use, never for a release"
    path = HERE / "records" / f"{top}.json"
    if args.check:
        if not path.is_file():
            print(f"  no record {path.relative_to(REPO)}; pack.py writes it")
            return 1
        committed = json.loads(path.read_text(encoding="utf-8"))
        wrong = [key for key in CHECKED if committed.get(key) != record[key]]
        for key in wrong:
            print(f"  {key}: record {committed.get(key)}, fresh pack {record[key]}")
        if not wrong:
            print(f"  {asset} {sha} matches {path.relative_to(REPO)}")
        return 1 if wrong else 0
    text = json.dumps(record, indent=2, ensure_ascii=False) + "\n"
    if not args.beside:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / asset).write_bytes(archive)
    (args.out / path.name).write_text(text, encoding="utf-8")
    (args.out / "RELEASE_NOTES.md").write_text(notes(version, asset, sha), encoding="utf-8")
    made = sorted(p for p in (args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files from {args.ref}, sha256 {sha}")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}{'' if args.beside else f', and {path.relative_to(REPO)}'}")
    if lacking:
        print(f"  not in it yet: {', '.join(lacking)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
