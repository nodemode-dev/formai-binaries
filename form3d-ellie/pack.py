#!/usr/bin/env python3
"""Pack form3d-ellie, the character Ellie, into its release archive.

    python3 form3d-ellie/pack.py --built DIR [--out DIR] [--ref REF] [--check]
    python3 form3d-ellie/pack.py --check --text-only
    python3 form3d-ellie/pack.py --verify ARCHIVE [--out DIR]

DIR holds what build.py made offline from the owner's conversion, a zip that is not published anywhere a workflow
can fetch: characters/*.glb, index.json and thumbnail.png. The text files come from git at REF (HEAD by default),
never from the working tree. The archive is form3d-ellie-<version>.tar with one top folder, an uncompressed tar
with entries sorted, every time 0, owner and group 0 with no names, files 0644 and folders 0755, so the same files
always give the same SHA-256.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record to --out (form3d-ellie/dist by default)
and the record records/form3d-ellie-<version>.json here. --check writes nothing here and fails when the record
differs from a fresh pack; with --text-only it checks what the committed text decides. --verify checks a built
archive against the committed record and the commit's text, file by file, and writes the release's side files.
Standard library only (Python 3.11 or later).
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import subprocess
import sys
import tarfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d-ellie"
TEXT = ("README.md", "NOTICE.md", "LICENSE", "ellie.json", "licences/README.md")
TOOLS = ("build.py", "dress.py", "glb.py", "pack.py")
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
CHECKED = ("version", "asset", "sha256", "files")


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


def problems(spec: dict, files: dict[str, bytes]) -> list[str]:
    found = [f"{n}: holds an em dash" for n, b in files.items() if "\u2014".encode() in b]
    line = spec["credit"]["line"].encode()
    found += [f"{n}: the credit line of ellie.json is missing" for n in ("README.md", "NOTICE.md", "licences/README.md") if line not in files[n]]
    return found


def made(spec: dict, folder: Path) -> dict[str, bytes]:
    names = [f"characters/{c['id']}.glb" for c in spec["source"]["characters"]] + ["index.json", "thumbnail.png"]
    missing = [n for n in names if not (folder / n).is_file()]
    if missing:
        raise SystemExit(f"{folder} lacks {', '.join(missing)}; build.py makes them")
    out = {n: (folder / n).read_bytes() for n in names}
    index = json.loads(out["index.json"])
    if index["version"] != spec["version"] or index["credit"] != spec["credit"] or index["garments"] != spec["garments"]:
        raise SystemExit("index.json was not built from the committed ellie.json")
    if index["shape_sliders"] is not False or index["depicts"] != "minor":
        raise SystemExit("index.json must say shape_sliders false and depicts minor")
    for c in index["characters"]:
        parts = {p["name"] for p in c["parts"]}
        if any(set(g["parts"]) - parts for g in index["garments"]):
            raise SystemExit(f"{c['id']}: a garment names a part the file lacks")
    return out


def member(name: str, size: int = 0, folder: bool = False) -> tarfile.TarInfo:
    info = tarfile.TarInfo(name)
    info.type = tarfile.DIRTYPE if folder else tarfile.REGTYPE
    info.size, info.mode, info.mtime = size, 0o755 if folder else 0o644, 0
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    return info


def build(files: dict[str, bytes], top: str) -> bytes:
    folders = sorted({n.split("/")[0] for n in files if "/" in n})
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.PAX_FORMAT) as bundle:
        bundle.addfile(member(top, folder=True))
        for f in folders:
            bundle.addfile(member(f"{top}/{f}", folder=True))
        for name in sorted(files):
            bundle.addfile(member(f"{top}/{name}", len(files[name])), io.BytesIO(files[name]))
    return raw.getvalue()


def notes(record: dict) -> str:
    top = record["tag"]
    return "\n".join([
        f"# {top.rpartition('-')[0]} {record['version']} for the Form apps",
        "",
        "Ellie, the character of Blender Studio's Sprite Fright, as two rigged GLB files (ponytail and short hair): 504 bones,",
        "39 clips, 24 corrective morphs at most a part, her clothes as separate named parts over a plain bodysuit.",
        "",
        f"{record['credit']['line']} An app that offers her shows that line in its About panel.",
        "",
        f"An app downloads `{record['url']}`,",
        f"checks its SHA-256 against the record it carries (`{record['sha256']}`), unpacks the folder `{top}/`",
        "and reads `index.json`; if the hash differs, nothing is installed.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def release_files(out: Path, archive: Path, record: dict) -> None:
    out.mkdir(parents=True, exist_ok=True)
    name = f"{record['tag']}.json"
    (out / name).write_text(json.dumps(record, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    (out / "RELEASE_NOTES.md").write_text(notes(record), encoding="utf-8")
    rows = sorted((archive, out / name))
    (out / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in rows), encoding="utf-8")


def verify(archive: Path, path: Path, files: dict[str, bytes], out: Path) -> int:
    record = json.loads(path.read_text(encoding="utf-8"))
    data = archive.read_bytes()
    wrong = [] if archive.name == record["asset"] else [f"{archive.name} is not the asset of {path.name}"]
    if sha(data) != record["sha256"]:
        wrong.append("the archive's SHA-256 is not the record's")
    with tarfile.open(fileobj=io.BytesIO(data)) as bundle:
        inside = {m.name[len(record["tag"]) + 1:]: bundle.extractfile(m).read() for m in bundle.getmembers() if m.isfile()}
    if sorted(inside) != sorted(record["files"]):
        wrong.append("the archive's file list is not the record's")
    wrong += [f"{n} differs from the record" for n, b in inside.items() if n in record["files"] and sha(b) != record["files"][n]["sha256"]]
    wrong += [f"{n} differs from the commit" for n in TEXT if inside.get(n) != files[n]]
    for w in wrong:
        print(f"  {w}")
    if not wrong:
        release_files(out, archive, record)
        print(f"  {archive.name} {record['sha256']} matches {path.relative_to(REPO)}; wrote the release's side files to {out}")
    return 1 if wrong else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--built", type=Path, default=HERE / "dist" / "built")
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing here")
    parser.add_argument("--text-only", action="store_true", help="with --check: check what the committed text decides")
    parser.add_argument("--verify", type=Path, help="check a built archive against the committed record")
    args = parser.parse_args()
    files = committed(args.ref)
    spec = json.loads(files["ellie.json"])
    found = problems(spec, files)
    if found:
        raise SystemExit("form3d-ellie cannot be packed:\n  " + "\n  ".join(found))
    version = spec["version"]
    top = f"form3d-ellie-{version}"
    path = HERE / "records" / f"{top}.json"
    if (args.check or args.verify) and not path.is_file():
        print(f"  no record {path.relative_to(REPO)}; pack.py writes it")
        return 1
    if args.verify:
        return verify(args.verify, path, files, args.out)
    if args.check and args.text_only:
        rec = json.loads(path.read_text(encoding="utf-8"))
        wrong = [] if rec["version"] == version and rec["asset"] == f"{top}.tar" else ["version or asset"]
        wrong += [n for n, b in files.items() if rec["files"].get(n, {}).get("sha256") != sha(b)]
        for w in wrong:
            print(f"  {w}: the record and the committed text differ")
        if not wrong:
            print(f"  the committed text of {version} matches {path.relative_to(REPO)} (the characters need --built)")
        return 1 if wrong else 0
    files |= made(spec, args.built)
    archive = build(files, top)
    record = {
        "schema": 1,
        "library": "form3d-ellie",
        "version": version,
        "tag": top,
        "asset": f"{top}.tar",
        "url": f"{RELEASES}/{top}/{top}.tar",
        "sha256": sha(archive),
        "bytes": len(archive),
        "files": {n: {"sha256": sha(b), "bytes": len(b)} for n, b in sorted(files.items())},
        "characters": [c["id"] for c in spec["source"]["characters"]],
        "credit": spec["credit"],
        "licences": {"characters/**, thumbnail.png": f"{spec['credit']['licence']} ({spec['credit']['title']}, {spec['credit']['copyright']}), changed as NOTICE.md lists", "*": "Apache-2.0 (LICENSE), Copyright 2026 NodeAgentc, Inc."},
        "sources": {k: spec["source"][k] for k in ("zip", "note")},
        "source": {
            "repository": "nodemode-dev/formai-binaries",
            "path": FOLDER,
            "commit": git("log", "-1", "--format=%H", args.ref, "--", *[f"{FOLDER}/{n}" for n in (*TEXT, *TOOLS)]).decode().strip(),
            "note": "the commit that last changed a packed or build file when the record was written; a commit signed on merge gets a new hash, the sha256 is what binds the archive",
        },
    }
    if args.check:
        rec = json.loads(path.read_text(encoding="utf-8"))
        wrong = [k for k in CHECKED if rec.get(k) != record[k]]
        for k in wrong:
            print(f"  {k}: the record and a fresh pack differ")
        if not wrong:
            print(f"  {record['asset']} {record['sha256']} matches {path.relative_to(REPO)}")
        return 1 if wrong else 0
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(record, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / record["asset"]).write_bytes(archive)
    release_files(args.out, args.out / record["asset"], record)
    print(f"  packed {record['asset']}: {len(files)} files, sha256 {record['sha256']}, {len(archive)} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
