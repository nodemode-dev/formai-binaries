#!/usr/bin/env python3
"""Pack form3d-basemeshes, the base meshes form3d's frg-basemesh reads, into its release archive.

    python3 form3d-basemeshes/pack.py [--data DIR] [--out DIR] [--ref REF] [--check [--text-only]]
    python3 form3d-basemeshes/pack.py --verify ARCHIVE [--out DIR]

The data is what convert.py wrote from the pinned Blender Studio bundle (--data, or the
FORM3D_BASEMESHES_DATA environment variable, or form3d-basemeshes/dist/cache/data, which
git ignores): index.json, meshes/, export/ and thumbnails/ with a SHA256SUMS. That
SHA256SUMS must have the SHA-256 basemeshes.json pins, and every file it lists must match
it; a file that differs stops the pack. The conversion needs Blender's Python module, which
no workflow installs, so the archive is built where the data is and a workflow checks it.

The text files come from git at REF (HEAD by default), never from the working tree:
README.md, NOTICE.md, LICENSE, basemeshes.json and licences/. The archive is
form3d-basemeshes-<version>.tar with one top folder form3d-basemeshes-<version>/, an
uncompressed tar with entries sorted, every time 0, owner and group 0 with no names,
files 0644 and folders 0755, so the same commit and the same data always give the same
SHA-256.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record to DIR
(form3d-basemeshes/dist by default) and the record records/form3d-basemeshes-<version>.json
here. --check writes nothing here and fails when the record's version, asset, SHA-256 or
files differ from a fresh pack; with --text-only it needs no data and checks only what the
text decides (the version, the format, the licence copy, that a child's head is marked as
one and has no joints, that the stylized female is marked young-looking, and the text files
against the record). --verify checks a built archive against the
committed record, file by file, and writes SHA256SUMS, the record copy and
RELEASE_NOTES.md to DIR for a release. Standard library only (Python 3.11 or later).
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import tarfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d-basemeshes"
TEXT = ("README.md", "NOTICE.md", "LICENSE", "basemeshes.json")
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
CHECKED = ("version", "asset", "sha256", "files")


def git(*args: str) -> bytes:
    return subprocess.run(["git", "-C", str(REPO), *args], check=True, capture_output=True).stdout


def committed(ref: str) -> dict[str, bytes]:
    listing = git("ls-tree", "-r", "-z", "--full-tree", ref, "--", FOLDER + "/").split(b"\0")
    files = {}
    for line in filter(None, listing):
        meta, path = line.decode("utf-8").split("\t", 1)
        inner = path[len(FOLDER) + 1:]
        if inner in TEXT or inner.startswith("licences/"):
            files[inner] = git("cat-file", "blob", meta.split()[2])
    missing = [name for name in TEXT if name not in files]
    if missing:
        raise SystemExit(f"not committed at {ref}: {', '.join(missing)}")
    return files


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def text_problems(spec: dict, files: dict[str, bytes], ref: str) -> list[str]:
    found = []
    wanted = re.search(rb"^FORMAT = (\d+)$", git("show", f"{ref}:{FOLDER}/convert.py"), re.M)
    if wanted is None or spec.get("format") != int(wanted.group(1)):
        found.append(f"basemeshes.json format {spec.get('format')} is not convert.py's")
    row = spec["licence_file"]
    if row["path"] not in files or sha(files[row["path"]]) != row["sha256"]:
        found.append(f"{row['path']} is not the CC0 text basemeshes.json pins")
    ids = [e["id"] for e in spec["entries"]]
    if len(set(ids)) != len(ids) or spec["default"] not in ids:
        found.append("basemeshes.json repeats an id or names a default it does not have")
    for entry in spec["entries"]:
        if entry["style"] in ("stylized", "primitive") and entry["sex"] == "female" and "Stylized" in entry["collection"] and entry.get("depicts") != "young-looking":
            found.append(f"{entry['id']}: the stylized female is young-looking and ships only in her base layer")
        kids = {k for k in entry.get("keys", {}).values() if "kid" in k}
        if kids != {k for k, v in entry.get("key_depicts", {}).items() if v == "child"} or (kids and "joints" in entry):
            found.append(f"{entry['id']}: a child's head must be marked in key_depicts, on an entry without joints")
    return found


def converted(spec: dict, root: Path) -> dict[str, bytes]:
    sums = root / "SHA256SUMS"
    if not sums.is_file():
        raise SystemExit(f"no converted data at {root}: pass --data or set FORM3D_BASEMESHES_DATA")
    data = sums.read_bytes()
    if sha(data) != spec["data"]["sha256sums"]:
        raise SystemExit(f"{sums}: its SHA-256 is not the one basemeshes.json pins; nothing is packed")
    files = {}
    for line in data.decode("utf-8").splitlines():
        digest, name = line.split("  ", 1)
        files[name] = (root / name).read_bytes()
        if sha(files[name]) != digest:
            raise SystemExit(f"{name} differs from the data's SHA256SUMS")
    index = json.loads(files["index.json"])
    if index["version"] != spec["version"] or [e["id"] for e in index["entries"]] != [e["id"] for e in spec["entries"]]:
        raise SystemExit("index.json is not of basemeshes.json's version and entries")
    for row, entry in zip(index["entries"], spec["entries"]):
        if row["category"] == "body" and row["depicts"] != "adult" and not row.get("base_layer"):
            raise SystemExit(f"{row['id']}: a body that is not marked adult has no base layer")
        if row.get("depicts", "adult") != entry.get("depicts", "adult"):
            raise SystemExit(f"{row['id']}: index.json and basemeshes.json differ on whom it depicts")
    return files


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


def source_commit(ref: str) -> str:
    paths = [f"{FOLDER}/{name}" for name in (*TEXT, "convert.py", "joints.json", "pack.py", "bake/Cargo.toml", "bake/src/main.rs", "bake/src/shape.rs")] + [f"{FOLDER}/licences/"]
    return git("log", "-1", "--format=%H", ref, "--", *paths).decode().strip()


def notes(version: str, asset: str, digest: str, entries: dict) -> str:
    return "\n".join([
        f"# form3d-basemeshes {version} for the Form apps",
        "",
        f"Blender Studio's Human Base Meshes (bundle 1.4.1, CC0 1.0) for form3d's `frg-basemesh`: {len(entries)} base meshes",
        "(realistic, stylized and primitive bodies, heads, hands, feet, eyes, teeth, skulls and a skeleton) as F3BASE",
        "files under `meshes/`, each also as a GLB and an OBJ of its cage under `export/`, with thumbnails and `index.json`.",
        "The stylized female is in a plain fitted base layer that is part of her body; there is no surface under it.",
        "What was changed, and the credits, are in `NOTICE.md`.",
        "",
        f"An app downloads `{RELEASES}/form3d-basemeshes-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{digest}`), unpacks the folder",
        f"`form3d-basemeshes-{version}/` and hands the bytes of `index.json` to `frg_basemesh::Index::from_bytes` and of an",
        "entry's file to `frg_basemesh::BaseMesh::from_bytes`; if the hash differs, nothing is installed.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def release_files(out: Path, version: str, asset: str, archive_path: Path, record: dict) -> None:
    out.mkdir(parents=True, exist_ok=True)
    text = json.dumps(record, indent=2, ensure_ascii=False) + "\n"
    name = f"form3d-basemeshes-{version}.json"
    (out / name).write_text(text, encoding="utf-8")
    (out / "RELEASE_NOTES.md").write_text(notes(version, asset, record["sha256"], record["entries"]), encoding="utf-8")
    made = sorted((archive_path, out / name))
    (out / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in made), encoding="utf-8")


def verify(archive: Path, out: Path) -> int:
    files = committed("HEAD")
    version = json.loads(files["basemeshes.json"])["version"]
    top = f"form3d-basemeshes-{version}"
    path = HERE / "records" / f"{top}.json"
    record = json.loads(path.read_text(encoding="utf-8"))
    data = archive.read_bytes()
    wrong = []
    if archive.name != record["asset"] or record["version"] != version:
        wrong.append(f"{archive.name} is not the asset of {path.name}")
    if sha(data) != record["sha256"]:
        wrong.append("the archive's SHA-256 is not the record's")
    with tarfile.open(fileobj=io.BytesIO(data)) as bundle:
        inside = {m.name[len(top) + 1:]: bundle.extractfile(m).read() for m in bundle.getmembers() if m.isfile()}
    want = record["files"]
    if sorted(inside) != sorted(want):
        wrong.append("the archive's file list is not the record's")
    wrong += [f"{n} differs from the record" for n, b in inside.items() if n in want and sha(b) != want[n]["sha256"]]
    wrong += [f"{n} differs from the commit" for n, b in files.items() if inside.get(n) != b]
    for w in wrong:
        print(f"  {w}")
    if wrong:
        return 1
    release_files(out, version, record["asset"], archive, record)
    print(f"  {archive.name} {record['sha256']} matches {path.relative_to(REPO)}; wrote SHA256SUMS, the record and RELEASE_NOTES.md to {out}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--data", type=Path, default=Path(os.environ.get("FORM3D_BASEMESHES_DATA", HERE / "dist" / "cache" / "data")))
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing here")
    parser.add_argument("--text-only", action="store_true", help="with --check: check what the committed text decides, without the data")
    parser.add_argument("--verify", type=Path, help="check a built archive against the committed record")
    args = parser.parse_args()
    if args.verify:
        return verify(args.verify, args.out)
    files = committed(args.ref)
    spec = json.loads(files["basemeshes.json"])
    version = spec["version"]
    top = f"form3d-basemeshes-{version}"
    asset = f"{top}.tar"
    path = HERE / "records" / f"{top}.json"
    found = text_problems(spec, files, args.ref)
    if found:
        raise SystemExit("form3d-basemeshes cannot be packed:\n  " + "\n  ".join(found))
    if args.check and args.text_only:
        if not path.is_file():
            print(f"  no record {path.relative_to(REPO)}; pack.py writes it")
            return 1
        rec = json.loads(path.read_text(encoding="utf-8"))
        wrong = [] if rec.get("version") == version and rec.get("asset") == asset else ["version or asset"]
        wrong += [n for n, b in files.items() if rec.get("files", {}).get(n, {}).get("sha256") != sha(b)]
        for w in wrong:
            print(f"  {w}: the record and the committed text differ")
        if not wrong:
            print(f"  the committed text of {version} matches {path.relative_to(REPO)} (the meshes need the converted data: pack.py --check --data DIR)")
        return 1 if wrong else 0
    files.update(converted(spec, args.data))
    index = json.loads(files["index.json"])
    archive = build(files, top)
    digest = sha(archive)
    keep = ("name", "category", "style", "sex", "authors", "height", "parts", "levels", "vertices", "faces", "detail_vertices", "detail_faces", "keys", "key_depicts", "joints")
    record = {
        "schema": 1,
        "library": "form3d-basemeshes",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": digest,
        "bytes": len(archive),
        "files": {name: {"sha256": sha(b), "bytes": len(b)} for name, b in sorted(files.items())},
        "default": spec["default"],
        "entries": {e["id"]: {k: e[k] for k in keep} | {k: e[k] for k in ("depicts", "base_layer") if k in e} for e in index["entries"]},
        "formats": {"F3BASE": spec["format"]},
        "reader": "form3d frg-basemesh (form3d 0.17.0 or later)",
        "sources": {"bundle": {k: spec["bundle"][k] for k in ("name", "publisher", "release", "file", "sha256", "bytes", "licence", "supplied")} | {"converted_sha256sums": spec["data"]["sha256sums"], "tool": spec["data"]["tool"]}},
        "licences": {"index.json, meshes/**, export/**, thumbnails/**": "CC0 1.0, NOTICE.md and " + spec["licence_file"]["path"], "README.md, NOTICE.md, basemeshes.json": "Apache-2.0 (LICENSE), Copyright 2026 NodeAgentc, Inc."},
        "source": {
            "repository": "nodemode-dev/formai-binaries",
            "path": FOLDER,
            "commit": source_commit(args.ref),
            "note": "the commit that last changed a packed or conversion file when the record was written; a commit signed on merge gets a new hash, the sha256 is what binds the archive",
        },
    }
    if args.check:
        if not path.is_file():
            print(f"  no record {path.relative_to(REPO)}; pack.py writes it")
            return 1
        committed_record = json.loads(path.read_text(encoding="utf-8"))
        wrong = [key for key in CHECKED if committed_record.get(key) != record[key]]
        for key in wrong:
            print(f"  {key}: the record and a fresh pack differ")
        if not wrong:
            print(f"  {asset} {digest} matches {path.relative_to(REPO)}")
        return 1 if wrong else 0
    text = json.dumps(record, indent=2, ensure_ascii=False) + "\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / asset).write_bytes(archive)
    release_files(args.out, version, asset, args.out / asset, record)
    print(f"  packed {asset}: {len(files)} files, sha256 {digest}, {len(archive)} bytes")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
