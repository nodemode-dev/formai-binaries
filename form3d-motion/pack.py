#!/usr/bin/env python3
"""Pack form3d-motion, the motion library form3d's frg-motion reads, into its release archive.

    python3 form3d-motion/pack.py [--clips DIR] [--out DIR] [--ref REF] [--check [--text-only]]
    python3 form3d-motion/pack.py --verify ARCHIVE [--out DIR]

The Rocketbox clips come from the neutral JSON intermediate (--clips, or the
FORM3D_MOTION_CLIPS environment variable, or form3d-motion/dist/cache/rocketbox-clips,
which git ignores). Its SHA256SUMS must have the SHA-256 motion.json pins, and every
file it lists must match it, before anything is read; a file that differs stops the
pack. convert.py turns the clips into F3CLIP files, the Rocketbox name map and the
index. The intermediate is not published anywhere a workflow can fetch, so the
archive is built where the intermediate is, and a workflow checks the rest.

The text files come from git at REF (HEAD by default), never from the working tree:
README.md, NOTICE.md, LICENSE, motion.json and licences/. The Rocketbox licence copy
must equal the upstream file motion.json pins, byte for byte. The archive is
form3d-motion-<version>.tar with one top folder form3d-motion-<version>/, an
uncompressed tar with entries sorted, every time 0, owner and group 0 with no names,
files 0644 and folders 0755, so the same commit and the same intermediate always give
the same SHA-256.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record to DIR
(form3d-motion/dist by default) and the record records/form3d-motion-<version>.json
here. --check writes nothing here and fails when the record's version, asset, SHA-256
or files differ from a fresh pack; with --text-only it needs no intermediate and checks
only what the text decides (the version, the formats, the licence copy, and the text
files against the record). --verify checks a built archive against the committed
record, file by file, and writes SHA256SUMS, the record copy and RELEASE_NOTES.md to
DIR for a release. Standard library only (Python 3.11 or later).
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import subprocess
import sys
import tarfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d-motion"
TEXT = ("README.md", "NOTICE.md", "LICENSE", "motion.json")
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


def text_problems(spec: dict, files: dict[str, bytes]) -> list[str]:
    found = []
    if spec.get("format") != convert.FORMAT:
        found.append(f"motion.json format {spec.get('format')} is not convert.py's {convert.FORMAT}")
    row = spec["rocketbox"]["licence_file"]
    copy = files.get(row["copy"])
    if copy is None or sha(copy) != row["sha256"]:
        found.append(f"{row['copy']} is not the Rocketbox licence motion.json pins")
    return found


def intermediate(spec: dict, root: Path) -> None:
    sums = root / "SHA256SUMS"
    if not sums.is_file():
        raise SystemExit(f"no intermediate at {root}: pass --clips or set FORM3D_MOTION_CLIPS")
    data = sums.read_bytes()
    if sha(data) != spec["intermediate"]["sha256sums"]:
        raise SystemExit(f"{sums}: its SHA-256 is not the one motion.json pins; nothing is packed")
    bad = []
    for line in data.decode("utf-8").splitlines():
        digest, name = line.split("  ", 1)
        if sha((root / name).read_bytes()) != digest:
            bad.append(name)
    if bad:
        raise SystemExit("intermediate files differ from its SHA256SUMS: " + ", ".join(bad[:5]))
    row = spec["rocketbox"]["licence_file"]
    if sha((root / row["intermediate"]).read_bytes()) != row["sha256"]:
        raise SystemExit("the intermediate's licence copy is not the Rocketbox licence motion.json pins")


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


def notes(version: str, asset: str, digest: str, stats: dict) -> str:
    return "\n".join([
        f"# form3d-motion {version} for the Form apps",
        "",
        f"The motion library form3d's `frg-motion` reads: {stats['clips']} Microsoft Rocketbox clips ({stats['frames']} frames,",
        f"{stats['seconds'] / 3600:.2f} hours at 30 fps) as F3CLIP files under `clips/static/` (in place), `clips/xy/` (ground-plane",
        "root motion) and `clips/xyz/` (full root motion), the Rocketbox name map `maps/rocketbox.f3map` and the index",
        "`index.f3midx` with each clip's category and length. The clips are MIT (Copyright (c) 2020 Microsoft), converted",
        "here; the licence and the statement of changes are in `NOTICE.md` and `licences/ROCKETBOX-LICENSE.md`.",
        "",
        f"An app downloads `{RELEASES}/form3d-motion-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{digest}`), unpacks the folder",
        f"`form3d-motion-{version}/` and hands the bytes of a file to `frg_motion::Clip::from_bytes`, `NameMap::from_bytes`",
        "or `Index::from_bytes`; if the hash differs, nothing is installed. By installing it the user receives these files",
        "under their own licences.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def release_files(out: Path, version: str, asset: str, archive_path: Path, record: dict) -> None:
    out.mkdir(parents=True, exist_ok=True)
    text = json.dumps(record, indent=2, ensure_ascii=False) + "\n"
    name = f"form3d-motion-{version}.json"
    (out / name).write_text(text, encoding="utf-8")
    (out / "RELEASE_NOTES.md").write_text(notes(version, asset, record["sha256"], record["clips"]), encoding="utf-8")
    made = sorted((archive_path, out / name))
    (out / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in made), encoding="utf-8")


def verify(archive: Path, out: Path) -> int:
    files = committed("HEAD")
    spec = json.loads(files["motion.json"])
    version = spec["version"]
    top = f"form3d-motion-{version}"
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
    wrong += [f"{n} differs from the commit" for n in (*TEXT, spec["rocketbox"]["licence_file"]["copy"]) if inside.get(n) != files.get(n)]
    for w in wrong:
        print(f"  {w}")
    if wrong:
        return 1
    release_files(out, version, record["asset"], archive, record)
    print(f"  {archive.name} {record['sha256']} matches {path.relative_to(REPO)}; wrote SHA256SUMS, the record and RELEASE_NOTES.md to {out}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--clips", type=Path, default=Path(os.environ.get("FORM3D_MOTION_CLIPS", HERE / "dist" / "cache" / "rocketbox-clips")))
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing here")
    parser.add_argument("--text-only", action="store_true", help="with --check: check what the committed text decides, without the intermediate")
    parser.add_argument("--verify", type=Path, help="check a built archive against the committed record")
    args = parser.parse_args()
    if args.verify:
        return verify(args.verify, args.out)
    files = committed(args.ref)
    spec = json.loads(files["motion.json"])
    version = spec["version"]
    top = f"form3d-motion-{version}"
    asset = f"{top}.tar"
    path = HERE / "records" / f"{top}.json"
    found = text_problems(spec, files)
    if found:
        raise SystemExit("form3d-motion cannot be packed:\n  " + "\n  ".join(found))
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
            print(f"  the committed text of {version} matches {path.relative_to(REPO)} (the clips need the intermediate: pack.py --check --clips DIR)")
        return 1 if wrong else 0
    intermediate(spec, args.clips)
    data, stats = convert.convert(args.clips)
    files.update(data)
    archive = build(files, top)
    digest = sha(archive)
    record = {
        "schema": 1,
        "library": "form3d-motion",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": digest,
        "bytes": len(archive),
        "files": {name: {"sha256": sha(b), "bytes": len(b)} for name, b in sorted(files.items())},
        "clips": stats,
        "formats": {"F3CLIP": convert.FORMAT, "F3MAP": convert.MAP_FORMAT, "F3MIDX": convert.INDEX_FORMAT},
        "reader": "form3d frg-motion (form3d 0.13.0 or later)",
        "sources": {"rocketbox": {k: spec["rocketbox"][k] for k in ("name", "repository", "licence")} | {"intermediate_sha256sums": spec["intermediate"]["sha256sums"]}},
        "licences": {"clips/**, maps/rocketbox.f3map, index.f3midx": "MIT, Copyright (c) 2020 Microsoft, NOTICE.md and licences/ROCKETBOX-LICENSE.md", "README.md, NOTICE.md, motion.json": "Apache-2.0 (LICENSE), Copyright 2026 NodeAgentc, Inc."},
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
