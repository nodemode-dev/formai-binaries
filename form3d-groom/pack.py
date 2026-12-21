#!/usr/bin/env python3
"""Pack form3d-groom, the hairstyle, brow and lash library of form3d's frg-groom, into its release archive.

    python3 form3d-groom/pack.py [--out DIR] [--ref REF] [--check]

The library is text in git: hair.json, brows.json and lashes.json hold every style as a recipe (hairstyles) or
a style (brows and lashes) in the form frg-groom reads, with an id, a name and a description; groom.json holds
the version, the .fgroom format and the minimum counts. Every file is taken from git at REF (HEAD by default),
never from the working tree. Each style is checked (unique ids, the fields frg-groom needs, finite numbers in
range, no U+2014) and written as one .fgroom file (format 1, a META section only: the recipe or style and no
solved guides, so an app grows it on the user's own head): hair/<id>.fgroom, brows/<id>.fgroom,
lashes/<id>.fgroom, with library.json listing them. The archive is form3d-groom-<version>.tar with one top folder
form3d-groom-<version>/, an uncompressed tar with entries sorted, every time 0, owner and group 0 with no names,
files 0644 and folders 0755, so the same commit always gives the same SHA-256.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record to DIR (form3d-groom/dist by
default) and the record records/form3d-groom-<version>.json here: the version, the asset, its SHA-256 and size,
every file with its SHA-256 and size, the styles, the reader and the source commit. With --check it writes
nothing here and fails when the record's version, asset, SHA-256 or files differ from a fresh pack. Standard
library only (Python 3.11 or later).
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import math
import struct
import subprocess
import sys
import tarfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d-groom"
TEXT = ("README.md", "NOTICE.md", "LICENSE", "groom.json", "hair.json", "brows.json", "lashes.json")
PACKED = ("README.md", "NOTICE.md", "LICENSE", "groom.json")
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
CHECKED = ("version", "asset", "sha256", "files")
MAGIC = b"FGROOM\0\0"
FOLDERS = {"hair": "hair", "brow": "brows", "lash": "lashes"}
REQUIRED = {
    "hair": ("id", "name", "lengths"),
    "brow": ("id", "name", "inner", "peak", "tail", "thickness", "density", "length", "angle"),
    "lash": ("id", "name", "length", "curl", "density"),
}
LISTED = ("id", "name", "description", "length_class", "texture_class")


def git(*args: str) -> bytes:
    return subprocess.run(["git", "-C", str(REPO), *args], check=True, capture_output=True).stdout


def committed(ref: str) -> dict[str, bytes]:
    files = {}
    for name in TEXT:
        try:
            files[name] = git("show", f"{ref}:{FOLDER}/{name}")
        except subprocess.CalledProcessError:
            raise SystemExit(f"not committed at {ref}: {FOLDER}/{name}")
    return files


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def numbers(value, path: str, found: list[str]) -> None:
    if isinstance(value, bool):
        return
    if isinstance(value, (int, float)):
        if not math.isfinite(value) or abs(value) > 1e6:
            found.append(f"{path}: {value} is not a usable number")
    elif isinstance(value, dict):
        for k, v in value.items():
            numbers(v, f"{path}.{k}", found)
    elif isinstance(value, list):
        for i, v in enumerate(value):
            numbers(v, f"{path}[{i}]", found)
    elif isinstance(value, str) and "\u2014" in value:
        found.append(f"{path}: holds an em dash")


def check(kind: str, styles: list[dict], minimum: int) -> list[str]:
    found = []
    if len(styles) < minimum:
        found.append(f"{kind}: {len(styles)} styles, at least {minimum} are needed")
    seen = set()
    for s in styles:
        sid = s.get("id", "?")
        for key in REQUIRED[kind]:
            if key not in s:
                found.append(f"{kind} {sid}: no {key}")
        if sid in seen:
            found.append(f"{kind} {sid}: the id is used twice")
        seen.add(sid)
        if not str(sid).replace("_", "").isalnum() or str(sid) != str(sid).lower():
            found.append(f"{kind} {sid}: ids are lower case letters, digits and underscores")
        numbers(s, f"{kind} {sid}", found)
        if kind == "hair":
            if not 1 <= s.get("guides", 320) <= 480:
                found.append(f"hair {sid}: guides must be 1 to 480")
            if any(not 0.0 <= v <= 1.5 for v in s["lengths"].values()):
                found.append(f"hair {sid}: lengths are metres between 0 and 1.5")
    return found


def fgroom(kind: str, style: dict) -> bytes:
    body = {k: v for k, v in style.items() if k not in ("id", "length_class", "texture_class")}
    file = {"name": style["name"], "description": style.get("description", ""), "kind": kind}
    file["recipe" if kind == "hair" else kind] = body
    meta = json.dumps({"format": 1, "file": file, "guides": 0}, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    header = MAGIC + struct.pack("<II", 1, 1)
    offset = len(header) + 12
    out = header + b"META" + struct.pack("<II", offset, len(meta)) + meta
    return out + b"\0" * (-len(out) % 4)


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
    paths = [f"{FOLDER}/{name}" for name in (*TEXT, "pack.py")]
    return git("log", "-1", "--format=%H", ref, "--", *paths).decode().strip()


def notes(version: str, asset: str, digest: str, counts: dict[str, int]) -> str:
    return "\n".join([
        f"# form3d-groom {version} for the Form apps",
        "",
        f"The hairstyle, brow and lash library of form3d's `frg-groom`: {counts['hair']} hairstyles, {counts['brow']} brow styles and",
        f"{counts['lash']} lash styles, each a `.fgroom` file holding a recipe or a style (no solved guides), listed in `library.json`.",
        "An app reads a file with `frg_groom::GroomFile::from_bytes` and grows it on the user's head with `Recipe::grow`,",
        "`BrowStyle::grow` or `LashStyle::grow`. Everything here is NodeAgentc, Inc.'s own work, Apache-2.0 (`LICENSE`).",
        "",
        f"An app downloads `{RELEASES}/form3d-groom-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{digest}`) and unpacks the folder `form3d-groom-{version}/`;",
        "if the hash differs, nothing is installed.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing here")
    args = parser.parse_args()
    text = committed(args.ref)
    spec = json.loads(text["groom.json"])
    version = spec["version"]
    if spec.get("format") != 1:
        raise SystemExit(f"groom.json format {spec.get('format')}; this pack writes .fgroom format 1")
    found: list[str] = []
    files = {name: text[name] for name in PACKED}
    library = []
    counts = {}
    for kind, source in spec["sources"].items():
        styles = json.loads(text[source])["styles"]
        found += check(kind, styles, spec["minimum"][kind])
        counts[kind] = len(styles)
        for s in styles:
            path = f"{FOLDERS[kind]}/{s['id']}.fgroom"
            files[path] = fgroom(kind, s)
            library.append({"kind": kind, "file": path} | {k: s[k] for k in LISTED if k in s})
    for name in PACKED:
        if "\u2014".encode() in text[name]:
            found.append(f"{name}: holds an em dash")
    if found:
        raise SystemExit("form3d-groom cannot be packed:\n  " + "\n  ".join(found))
    files["library.json"] = (json.dumps({"version": version, "format": 1, "reader": spec["reader"], "styles": library}, indent=1, ensure_ascii=False) + "\n").encode("utf-8")
    top = f"form3d-groom-{version}"
    asset = f"{top}.tar"
    archive = build(files, top)
    digest = sha(archive)
    record = {
        "schema": 1,
        "library": "form3d-groom",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": digest,
        "bytes": len(archive),
        "files": {name: {"sha256": sha(data), "bytes": len(data)} for name, data in sorted(files.items())},
        "styles": counts,
        "reader": spec["reader"],
        "licences": {"*": "Apache-2.0 (LICENSE), Copyright 2026 NodeAgentc, Inc.; every style is our own"},
        "source": {
            "repository": "nodemode-dev/formai-binaries",
            "path": FOLDER,
            "commit": source_commit(args.ref),
            "note": "the commit that last changed a packed or source file when the record was written; a commit signed on merge gets a new hash, the sha256 is what binds the archive",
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
    out = json.dumps(record, indent=2, ensure_ascii=False) + "\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(out, encoding="utf-8")
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / asset).write_bytes(archive)
    (args.out / path.name).write_text(out, encoding="utf-8")
    (args.out / "RELEASE_NOTES.md").write_text(notes(version, asset, digest, counts), encoding="utf-8")
    made = sorted((args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files ({counts['hair']} hairstyles, {counts['brow']} brows, {counts['lash']} lashes), sha256 {digest}, {len(archive)} bytes")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
