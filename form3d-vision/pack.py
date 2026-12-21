#!/usr/bin/env python3
"""Pack form3d-vision, the face models form3d's frg-photofit runs, into its release archive.

    python3 form3d-vision/pack.py [--out DIR] [--cache DIR] [--ref REF] [--local-wheel DIR] [--local-models DIR] [--check]

The two MediaPipe models named in vision.json are taken from the cache
(form3d-vision/dist/cache by default, which git ignores), from a folder holding
them (--local-models, for example the two files downloaded from the addresses
vision.json names), or out of the MediaPipe 0.10.21 wheel on PyPI (--local-wheel,
a folder holding the wheel, or downloaded); every file is checked against its
SHA-256 in vision.json before it is used, so the same bytes go in whichever way
they come. The models are shipped unchanged.

The text files come from git at REF (HEAD by default), never from the working
tree: README.md, NOTICE.md, LICENSE, vision.json and licences/. The licence copy
must equal MediaPipe's LICENSE at the tag byte for byte. The archive is
form3d-vision-<version>.tar with one top folder form3d-vision-<version>/, an
uncompressed tar with entries sorted, every time 0, owner and group 0 with no
names, files 0644 and folders 0755, so the same commit always gives the same
SHA-256.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record to
DIR (form3d-vision/dist by default) and the record
records/form3d-vision-<version>.json here. With --check it writes nothing here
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
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d-vision"
TEXT = ("README.md", "NOTICE.md", "LICENSE", "vision.json")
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


def download(url: str, want: str, target: Path) -> Path:
    target.parent.mkdir(parents=True, exist_ok=True)
    print(f"  downloading {url}")
    part = target.with_name(target.name + ".part")
    with urllib.request.urlopen(url, timeout=300) as response, open(part, "wb") as out:
        shutil.copyfileobj(response, out, 1 << 20)
    got = sha(part.read_bytes())
    if got != want:
        part.unlink()
        raise SystemExit(f"{url}: SHA-256 {got}, vision.json names {want}; nothing is packed")
    part.replace(target)
    return target


def models(spec: dict, cache: Path, local_wheel: Path | None, local_models: Path | None) -> dict[str, bytes]:
    mp = spec["mediapipe"]
    out: dict[str, bytes] = {}
    missing = []
    for name, row in mp["models"].items():
        for place in (cache / "models" / name, local_models / name if local_models else None):
            if place is not None and place.is_file() and sha(place.read_bytes()) == row["sha256"]:
                out[name] = place.read_bytes()
                break
        else:
            missing.append(name)
    if missing:
        wheel = mp["wheel"]
        path = cache / "wheel" / wheel["file"]
        if not (path.is_file() and sha(path.read_bytes()) == wheel["sha256"]):
            local = local_wheel / wheel["file"] if local_wheel else None
            if local is not None and local.is_file():
                if sha(local.read_bytes()) != wheel["sha256"]:
                    raise SystemExit(f"{local}: its SHA-256 is not the one vision.json names")
                path.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(local, path)
            else:
                download(wheel["url"], wheel["sha256"], path)
        with zipfile.ZipFile(path) as bundle:
            for name in missing:
                row = mp["models"][name]
                data = bundle.read(row["member"])
                if sha(data) != row["sha256"]:
                    raise SystemExit(f"{row['member']} in the wheel is not the model vision.json names")
                (cache / "models").mkdir(parents=True, exist_ok=True)
                (cache / "models" / name).write_bytes(data)
                out[name] = data
    return out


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
    paths = [f"{FOLDER}/{name}" for name in (*TEXT, "pack.py")] + [f"{FOLDER}/licences/"]
    return git("log", "-1", "--format=%H", ref, "--", *paths).decode().strip()


def notes(version: str, asset: str, digest: str) -> str:
    return "\n".join([
        f"# form3d-vision {version} for the Form apps",
        "",
        "The face models form3d's `frg-photofit` runs for photo fitting: MediaPipe's short-range face detector",
        "(`models/face_detection_short_range.tflite`) and face landmark model (`models/face_landmark.tflite`), unchanged.",
        "Apache-2.0, Copyright Google LLC (`licences/MediaPipe-LICENSE`); `NOTICE.md` says where they come from.",
        "",
        f"An app downloads `{RELEASES}/form3d-vision-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{digest}`), unpacks the folder",
        f"`form3d-vision-{version}/` and hands the model bytes to `frg_photofit::Detector::from_bytes` and",
        "`frg_photofit::Landmarker::from_bytes`; if the hash differs, nothing is installed.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--cache", type=Path, default=HERE / "dist" / "cache")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--local-wheel", type=Path)
    parser.add_argument("--local-models", type=Path)
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing here")
    args = parser.parse_args()
    files = committed(args.ref)
    spec = json.loads(files["vision.json"])
    version = spec["version"]
    mp = spec["mediapipe"]
    row = mp["licence_file"]
    if sha(files.get(row["copy"], b"")) != row["sha256"]:
        raise SystemExit(f"form3d-vision cannot be packed: {row['copy']} is not MediaPipe's LICENSE at {mp['tag']}")
    for name, data in models(spec, args.cache, args.local_wheel, args.local_models).items():
        files[f"models/{name}"] = data
    top = f"form3d-vision-{version}"
    asset = f"{top}.tar"
    packed = build(files, top)
    digest = sha(packed)
    record = {
        "schema": 1,
        "library": "form3d-vision",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": digest,
        "bytes": len(packed),
        "files": {name: {"sha256": sha(blob), "bytes": len(blob)} for name, blob in sorted(files.items())},
        "reader": "form3d frg-photofit (its own TensorFlow Lite reader)",
        "sources": {"mediapipe": {k: mp[k] for k in ("name", "repository", "tag", "commit", "licence", "pins")} | {"wheel": mp["wheel"], "models": mp["models"]}},
        "licences": {"models/*.tflite": "Apache-2.0, Copyright Google LLC, licences/MediaPipe-LICENSE", "README.md, NOTICE.md, vision.json": "Apache-2.0 (LICENSE), Copyright 2026 NodeAgentc, Inc."},
        "source": {
            "repository": "nodemode-dev/formai-binaries",
            "path": FOLDER,
            "commit": source_commit(args.ref),
            "note": "the commit that last changed a packed file when the record was written; a commit signed on merge gets a new hash, the sha256 is what binds the archive",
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
    (args.out / "RELEASE_NOTES.md").write_text(notes(version, asset, digest), encoding="utf-8")
    made = sorted((args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files, sha256 {digest}, {len(packed)} bytes")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
