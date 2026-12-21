#!/usr/bin/env python3
"""Pack form3d-anatomy, the anatomy data form3d's frg-tissue reads, into its release archive.

    python3 form3d-anatomy/pack.py [--out DIR] [--cache DIR] [--ref REF] [--local-bp3d DIR] [--check]

The upstream files named in anatomy.json (the BodyParts3D part_of OBJ archive and
the CC BY 4.0 licence text) are taken from the cache (form3d-anatomy/dist/cache by
default, which git ignores), from a local copy (--local-bp3d, a folder holding
partof_BP3D_4.0_obj_99.zip) or downloaded, and each is checked against its SHA-256
in anatomy.json before it is used; a file that differs stops the pack. convert.py
turns the skull bones, landmarks.json and cables.json into anatomy/skull.f3anat.

The text files come from git at REF (HEAD by default), never from the working
tree: README.md, NOTICE.md, LICENSE, anatomy.json, landmarks.json, cables.json
and licences/. The licence copy must equal the upstream text byte for byte. The
archive is form3d-anatomy-<version>.tar with one top folder
form3d-anatomy-<version>/, an uncompressed tar with entries sorted, every time
0, owner and group 0 with no names, files 0644 and folders 0755, so the same
commit and the same upstream files always give the same SHA-256.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record to
DIR (form3d-anatomy/dist by default) and the record
records/form3d-anatomy-<version>.json here. With --check it writes nothing here
and fails when the record's version, asset, SHA-256 or files differ from a fresh
pack. Standard library only (Python 3.11 or later).
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import shutil
import subprocess
import sys
import tarfile
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d-anatomy"
TEXT = ("README.md", "NOTICE.md", "LICENSE", "anatomy.json", "landmarks.json", "cables.json")
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
CHECKED = ("version", "asset", "sha256", "files")

sys.path.insert(0, str(HERE))
import convert  # noqa: E402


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


def fetch(url: str, want: str, cache: Path, local: Path | None) -> Path:
    cache.parent.mkdir(parents=True, exist_ok=True)
    if cache.is_file() and sha(cache.read_bytes()) == want:
        return cache
    if local is not None and local.is_file():
        if sha(local.read_bytes()) != want:
            raise SystemExit(f"{local}: its SHA-256 is not the one anatomy.json names")
        shutil.copyfile(local, cache)
        return cache
    print(f"  downloading {url}")
    part = cache.with_name(cache.name + ".part")
    with urllib.request.urlopen(url, timeout=300) as response, open(part, "wb") as out:
        shutil.copyfileobj(response, out, 1 << 20)
    got = sha(part.read_bytes())
    if got != want:
        part.unlink()
        raise SystemExit(f"{url}: SHA-256 {got}, anatomy.json names {want}; nothing is packed")
    part.replace(cache)
    return cache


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
    paths = [f"{FOLDER}/{name}" for name in (*TEXT, "convert.py", "pack.py")] + [f"{FOLDER}/licences/"]
    return git("log", "-1", "--format=%H", ref, "--", *paths).decode().strip()


def notes(version: str, asset: str, digest: str, credit: str) -> str:
    return "\n".join([
        f"# form3d-anatomy {version} for the Form apps",
        "",
        "The anatomy data form3d's `frg-tissue` reads: `anatomy/skull.f3anat`, the BodyParts3D skull simplified and",
        "carried into the form3d body frame, with our bony landmarks and soft-tissue depths for registering it to the MHR",
        "and MPFB2 heads, and our muscle path cables.",
        "",
        f"Credit (CC BY 4.0, required wherever the skull is shown or shipped): {credit}. Every app that loads this pack",
        "shows that line in its About panel. The licence text is `licences/CC-BY-4.0.txt`; `NOTICE.md` lists the changes.",
        "",
        f"An app downloads `{RELEASES}/form3d-anatomy-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{digest}`), unpacks the folder",
        f"`form3d-anatomy-{version}/` and hands the bytes of `anatomy/skull.f3anat` to `frg_tissue::SkullAtlas::from_bytes`;",
        "if the hash differs, nothing is installed.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--cache", type=Path, default=HERE / "dist" / "cache")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--local-bp3d", type=Path)
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing here")
    args = parser.parse_args()
    files = committed(args.ref)
    spec = json.loads(files["anatomy.json"])
    version = spec["version"]
    if spec.get("format") != convert.FORMAT:
        raise SystemExit(f"anatomy.json format {spec.get('format')} is not convert.py's {convert.FORMAT}")
    bp = spec["bodyparts3d"]
    local = args.local_bp3d / bp["file"] if args.local_bp3d else None
    archive_path = fetch(bp["url"], bp["sha256"], args.cache / "bodyparts3d" / bp["file"], local)
    cc = spec["cc_by_4_0"]
    licence = fetch(cc["url"], cc["sha256"], args.cache / "licences" / "CC-BY-4.0.txt", None).read_bytes()
    if files.get(cc["copy"]) != licence:
        raise SystemExit(f"form3d-anatomy cannot be packed: {cc['copy']} is not the CC BY 4.0 text at {cc['repository']} {cc['commit'][:7]}")
    data = convert.convert(archive_path, spec, json.loads(files["landmarks.json"]), json.loads(files["cables.json"]))
    files["anatomy/skull.f3anat"] = data
    top = f"form3d-anatomy-{version}"
    asset = f"{top}.tar"
    packed = build(files, top)
    digest = sha(packed)
    record = {
        "schema": 1,
        "library": "form3d-anatomy",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": digest,
        "bytes": len(packed),
        "files": {name: {"sha256": sha(blob), "bytes": len(blob)} for name, blob in sorted(files.items())},
        "skull": convert.summary(data),
        "reader": "form3d frg-tissue, F3ANAT format " + str(convert.FORMAT),
        "sources": {
            "bodyparts3d": {k: bp[k] for k in ("name", "publisher", "licence", "credit", "licence_page", "file", "url", "sha256", "bytes")} | {"bones": len(bp["bones"])},
            "cc_by_4_0": {k: cc[k] for k in ("repository", "commit", "url", "sha256")},
        },
        "licences": {
            "anatomy/skull.f3anat": "the skull geometry: CC-BY-4.0 (BodyParts3D, DBCLS), credit line in NOTICE.md; the landmarks, depths and cables in it: Apache-2.0, ours",
            "landmarks.json, cables.json, README.md, NOTICE.md, anatomy.json": "Apache-2.0 (LICENSE), Copyright 2026 NodeAgentc, Inc.",
        },
        "source": {
            "repository": "nodemode-dev/formai-binaries",
            "path": FOLDER,
            "commit": source_commit(args.ref),
            "note": "the commit that last changed a packed or conversion file when the record was written; a commit signed on merge gets a new hash, the sha256 is what binds the archive",
        },
    }
    path = HERE / "records" / f"{top}.json"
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
    (args.out / asset).write_bytes(packed)
    (args.out / path.name).write_text(text, encoding="utf-8")
    (args.out / "RELEASE_NOTES.md").write_text(notes(version, asset, digest, bp["credit"]), encoding="utf-8")
    made = sorted((args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files, sha256 {digest}, {len(packed)} bytes")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
