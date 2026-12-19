#!/usr/bin/env python3
"""Pack formvector, the Form apps' shared vector library, into its release archive.

    python3 formvector/pack.py [--out DIR] [--ref REF] [--check]

The files come from git, from REF (HEAD by default), never from the working
tree, so the same commit always gives the same archive: entries sorted, every
time 0, owner and group 0 with no names, files 0644 and folders 0755, and
gzip with no name and no timestamp. The archive is formvector-<version>.tar.gz
with one top folder formvector-<version>/ holding index.ts, package.json,
tsconfig.json, README.md, LICENSE, THIRD-PARTY-NOTICES.txt and the folders
engine, tools, ui, i18n and extras. The version is package.json's.

Before packing, every import of a packed .ts file must stay inside the folder
or name paper (the one dependency, which the app installs), and index.ts must
carry the same version as package.json; otherwise nothing is packed.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record
to DIR (formvector/dist by default, which git ignores), and writes the record
records/formvector-<version>.json here: the version, the asset, its SHA-256,
the SHA-256 of the tar inside it, the file count, the source commit and the
licence. With --check it writes nothing here and fails when the record's
version, asset, SHA-256, tar SHA-256 or file count differ from a fresh pack.
Standard library only.
"""

from __future__ import annotations

import argparse
import gzip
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
FOLDER = "formvector"
TOP_FILES = ("index.ts", "package.json", "tsconfig.json", "README.md", "LICENSE", "THIRD-PARTY-NOTICES.txt")
TOP_FOLDERS = ("engine", "tools", "ui", "i18n", "extras")
REQUIRED = ("index.ts", "package.json", "LICENSE", "THIRD-PARTY-NOTICES.txt")
DEPENDENCIES = ("paper",)
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
IMPORT = re.compile(r"""(?:\bfrom\s+|\bimport\s*\(\s*|^\s*import\s+)(['"`])([^'"`$]+)\1""", re.M)
CHECKED = ("version", "asset", "sha256", "tar_sha256", "files")


def git(*args: str) -> bytes:
    return subprocess.run(["git", "-C", str(REPO), *args], check=True, capture_output=True).stdout


def packed(path: str) -> bool:
    inner = path[len(FOLDER) + 1:]
    if posixpath.basename(inner) == "HASHOUT_LOG.md":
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


def resolves(target: str, names: set[str]) -> bool:
    return any(candidate in names for candidate in (target, target + ".ts", target + "/index.ts"))


def outside(files: dict[str, bytes]) -> list[str]:
    names = set(files)
    found = []
    for name, data in sorted(files.items()):
        if not name.endswith(".ts"):
            continue
        for match in IMPORT.finditer(data.decode("utf-8")):
            spec = match.group(2)
            if not spec.startswith("."):
                if spec.split("/", 1)[0] not in DEPENDENCIES:
                    found.append(f"{name}: imports {spec}")
                continue
            target = posixpath.normpath(posixpath.join(posixpath.dirname(name), spec))
            if target.startswith("..") or not resolves(target, names):
                found.append(f"{name}: imports {spec}, which is not in the archive")
    return found


def member(name: str, size: int = 0, folder: bool = False) -> tarfile.TarInfo:
    info = tarfile.TarInfo(name)
    info.type = tarfile.DIRTYPE if folder else tarfile.REGTYPE
    info.size, info.mode, info.mtime = size, 0o755 if folder else 0o644, 0
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    return info


def build(files: dict[str, bytes], top: str) -> tuple[bytes, bytes]:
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
    tar = raw.getvalue()
    zipped = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=zipped, mtime=0, compresslevel=9) as out:
        out.write(tar)
    return tar, zipped.getvalue()


def recheck(archive: bytes, files: dict[str, bytes], top: str) -> list[str]:
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as bundle:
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
        f"# formvector {version} for the Form apps",
        "",
        "The vector engine, tools, cursors, tool icons and tool strings that FormPath and FormMorpheus share, as TypeScript",
        "source. Apache-2.0; its one dependency, paper.js 0.12.18 (MIT), is installed by the app and is not inside.",
        "",
        f"An app downloads `{RELEASES}/formvector-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{sha}`), and unpacks the folder",
        f"`formvector-{version}/` to its vendor folder; if the hash differs, nothing is installed.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing")
    args = parser.parse_args()
    files = tree(args.ref)
    version = json.loads(files["package.json"])["version"]
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"package.json version {version} is not x.y.z")
    if f"FORMVECTOR_VERSION = '{version}'" not in files["index.ts"].decode("utf-8"):
        raise SystemExit(f"index.ts does not say FORMVECTOR_VERSION = '{version}'")
    found = outside(files)
    if found:
        raise SystemExit("imports that leave the library:\n  " + "\n  ".join(found))
    top = f"formvector-{version}"
    asset = f"{top}.tar.gz"
    tar, archive = build(files, top)
    found = recheck(archive, files, top)
    if found:
        raise SystemExit("; ".join(found))
    sha = hashlib.sha256(archive).hexdigest()
    record = {
        "schema": 1,
        "library": "formvector",
        "package": "@formai/vector",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": sha,
        "tar_sha256": hashlib.sha256(tar).hexdigest(),
        "bytes": len(archive),
        "files": len(files),
        "source": {
            "repository": "nodemode-dev/formai-binaries",
            "path": FOLDER,
            "commit": source_commit(args.ref),
            "note": "the commit that last changed a packed file when the record was written; a commit signed on merge gets a new hash, the sha256 is what binds the archive",
            "origin": "nodemode-dev/formpath frontend/src (engine, tools, extensions/registry.ts, ui/cursors.ts, ui/icons-vector.ts), Apache-2.0, the same owner",
        },
        "licence": "Apache-2.0",
        "documents": {name: hashlib.sha256(files[name]).hexdigest() for name in ("LICENSE", "THIRD-PARTY-NOTICES.txt")},
        "dependencies": {"paper": {"version": "0.12.18", "licence": "MIT", "inside": False}},
    }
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
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / asset).write_bytes(archive)
    (args.out / path.name).write_text(text, encoding="utf-8")
    (args.out / "RELEASE_NOTES.md").write_text(notes(version, asset, sha), encoding="utf-8")
    made = sorted(p for p in (args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files from {args.ref}, sha256 {sha}")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
