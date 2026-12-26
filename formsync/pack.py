#!/usr/bin/env python3
"""Pack formsync, the Form apps' shared audio sync, into its release archive.

    python3 formsync/pack.py [--out DIR] [--ref REF] [--check]

The files come from git, from REF (HEAD by default), never from the working
tree, so the same commit always gives the same archive: entries sorted, every
time 0, owner and group 0 with no names, files 0644 and folders 0755. The
archive is an uncompressed tar, because gzip's bytes depend on the zlib that
writes them and the record must match the archive CI publishes. It is
formsync-<version>.tar with one top folder formsync-<version>/ holding the
package's modules, README.md, LICENSE and THIRD-PARTY-NOTICES.txt. The version
is FORMSYNC_VERSION in __init__.py.

Before packing, every import of a packed .py file must be the standard
library, numpy or a module of the package; otherwise nothing is packed.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record
to DIR (formsync/dist by default, which git ignores), and writes the record
records/formsync-<version>.json here: the version, the asset, its SHA-256,
the file count, the source commit and the licence. With --check it writes
nothing here and fails when the record's version, asset, SHA-256 or file
count differ from a fresh pack.
Standard library only.
"""

from __future__ import annotations

import argparse
import ast
import hashlib
import io
import json
import re
import subprocess
import sys
import tarfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "formsync"
DOCUMENTS = ("README.md", "LICENSE", "THIRD-PARTY-NOTICES.txt")
NOT_PACKED = ("pack.py",)
REQUIRED = ("__init__.py", *DOCUMENTS)
DEPENDENCIES = ("numpy",)
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
VERSION = re.compile(r'^FORMSYNC_VERSION = "(\d+\.\d+\.\d+)"$', re.M)
CHECKED = ("version", "asset", "sha256", "files")


def git(*args: str) -> bytes:
    return subprocess.run(["git", "-C", str(REPO), *args], check=True, capture_output=True).stdout


def packed(name: str) -> bool:
    return name in DOCUMENTS or "/" not in name and name.endswith(".py") and name not in NOT_PACKED


def tree(ref: str) -> dict[str, bytes]:
    listing = git("ls-tree", "-r", "-z", "--full-tree", ref, "--", FOLDER + "/").split(b"\0")
    files: dict[str, bytes] = {}
    for line in filter(None, listing):
        meta, path = line.decode("utf-8").split("\t", 1)
        mode, kind, blob = meta.split()
        name = path[len(FOLDER) + 1:]
        if kind != "blob" or not packed(name):
            continue
        if mode not in ("100644", "100755"):
            raise SystemExit(f"{path}: mode {mode} is not a plain file")
        files[name] = git("cat-file", "blob", blob)
    missing = [name for name in REQUIRED if name not in files]
    if missing:
        raise SystemExit(f"not committed at {ref}: {', '.join(missing)}")
    return files


def outside(files: dict[str, bytes]) -> list[str]:
    own = {name[:-3] for name in files if name.endswith(".py")}
    found = []
    for name, data in sorted(files.items()):
        if not name.endswith(".py"):
            continue
        for node in ast.walk(ast.parse(data, name)):
            if isinstance(node, ast.Import):
                wanted = [alias.name.split(".")[0] for alias in node.names]
            elif isinstance(node, ast.ImportFrom) and node.level == 0:
                wanted = [(node.module or "").split(".")[0]]
            elif isinstance(node, ast.ImportFrom):
                if node.level > 1 or node.module not in own:
                    found.append(f"{name}: imports {'.' * node.level}{node.module or ''}, which is not in the archive")
                continue
            else:
                continue
            found += [f"{name}: imports {one}" for one in wanted if one not in DEPENDENCIES and one not in sys.stdlib_module_names]
    return found


def member(name: str, size: int = 0, folder: bool = False) -> tarfile.TarInfo:
    info = tarfile.TarInfo(name)
    info.type = tarfile.DIRTYPE if folder else tarfile.REGTYPE
    info.size, info.mode, info.mtime = size, 0o755 if folder else 0o644, 0
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    return info


def build(files: dict[str, bytes], top: str) -> bytes:
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.PAX_FORMAT) as bundle:
        bundle.addfile(member(top, folder=True))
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


def source_commit(ref: str, files: dict[str, bytes]) -> str:
    return git("log", "-1", "--format=%H", ref, "--", *(f"{FOLDER}/{name}" for name in sorted(files))).decode().strip()


def notes(version: str, asset: str, sha: str) -> str:
    return "\n".join([
        f"# formsync {version} for the Form apps",
        "",
        "Lines up separately recorded clips by their sound and measures how their clocks drift, for FormCut and FormWav,",
        "as a Python package. Apache-2.0; its one dependency, NumPy (BSD-3-Clause), is installed by the app and is not inside.",
        "",
        f"An app downloads `{RELEASES}/formsync-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{sha}`), and unpacks the folder",
        f"`formsync-{version}/` to `backend/vendor/formsync/`; if the hash differs, nothing is installed.",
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
    said = VERSION.search(files["__init__.py"].decode("utf-8"))
    if not said:
        raise SystemExit('__init__.py does not say FORMSYNC_VERSION = "x.y.z"')
    version = said.group(1)
    found = outside(files)
    if found:
        raise SystemExit("imports that leave the library:\n  " + "\n  ".join(found))
    top = f"formsync-{version}"
    asset = f"{top}.tar"
    archive = build(files, top)
    found = recheck(archive, files, top)
    if found:
        raise SystemExit("; ".join(found))
    sha = hashlib.sha256(archive).hexdigest()
    record = {
        "schema": 1,
        "library": "formsync",
        "package": "formsync",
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
            "commit": source_commit(args.ref, files),
            "note": "the commit that last changed a packed file when the record was written; a commit signed on merge gets a new hash, the sha256 is what binds the archive",
            "origin": "nodemode-dev/formcut backend/app/multicam_sync.py and nodemode-dev/formwav backend/app/services/sync.py, Apache-2.0, the same owner",
        },
        "licence": "Apache-2.0",
        "documents": {name: hashlib.sha256(files[name]).hexdigest() for name in ("LICENSE", "THIRD-PARTY-NOTICES.txt")},
        "dependencies": {"numpy": {"version": ">=1.26", "licence": "BSD-3-Clause", "inside": False}},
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
    made = sorted((args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files from {args.ref}, sha256 {sha}")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
