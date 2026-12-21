#!/usr/bin/env python3
"""Pack form3d-gnm, the GNM Head data form3d's frg-gnm reads, into its release archive.

    python3 form3d-gnm/pack.py [--out DIR] [--cache DIR] [--ref REF] [--local-weights DIR] [--local-code DIR] [--check]

The upstream files named in gnm.json (Google's GNM Head v4.0 weights at a pinned
Hugging Face revision, and the landmark file, the two semantic sampler decoders
and the licence of the GNM code at a pinned commit) are taken from the cache
(form3d-gnm/dist/cache by default, which git ignores), from a local copy
(--local-weights, a folder holding the revision's files such as v4_0/gnm_head.npz;
--local-code, a GNM checkout) or downloaded, and every one is checked against
its SHA-256 in gnm.json before it is used; a file that differs stops the pack.
convert.py turns them into the F3GNM files that go into gnm/.

The text files come from git at REF (HEAD by default), never from the working
tree: README.md, NOTICE.md, LICENSE, gnm.json and licences/. The licence copy
must equal the GNM repository's LICENSE byte for byte. The archive is
form3d-gnm-<version>.tar with one top folder form3d-gnm-<version>/, an
uncompressed tar with entries sorted, every time 0, owner and group 0 with no
names, files 0644 and folders 0755, so the same commit and the same upstream
files always give the same SHA-256.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record to
DIR (form3d-gnm/dist by default) and the record records/form3d-gnm-<version>.json
here: the version, the asset, its SHA-256 and size, every file with its SHA-256
and size, each model's counts, the upstream sources with their hashes and
licences, and the source commit. With --check it writes nothing here and fails
when the record's version, asset, SHA-256 or files differ from a fresh pack.
Standard library only (Python 3.11 or later).
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import shutil
import struct
import subprocess
import sys
import tarfile
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d-gnm"
TEXT = ("README.md", "NOTICE.md", "LICENSE", "gnm.json")
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
CHECKED = ("version", "asset", "sha256", "files")
LANDMARKS = "gnm/shape/data/landmarks/head_sparse_68.txt"
TONGUE = "licences/Medina-tongue-MIT.txt"
DECODERS = ("gnm/shape/data/semantic_sampler/identity_decoder_model.npz", "gnm/shape/data/semantic_sampler/expression_decoder_model.npz")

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
            raise SystemExit(f"{local}: its SHA-256 is not the one gnm.json names")
        shutil.copyfile(local, cache)
        return cache
    print(f"  downloading {url}")
    part = cache.with_name(cache.name + ".part")
    with urllib.request.urlopen(url, timeout=300) as response, open(part, "wb") as out:
        shutil.copyfileobj(response, out, 1 << 20)
    got = sha(part.read_bytes())
    if got != want:
        part.unlink()
        raise SystemExit(f"{url}: SHA-256 {got}, gnm.json names {want}; nothing is packed")
    part.replace(cache)
    return cache


def sources(spec: dict, cache: Path, local_weights: Path | None, local_code: Path | None) -> dict[str, Path]:
    got = {}
    for part, local in (("weights", local_weights), ("code", local_code)):
        pin = spec[part]["revision" if part == "weights" else "commit"]
        for rel, row in spec[part]["files"].items():
            got[f"{part}:{rel}"] = fetch(row["url"], row["sha256"], cache / part / pin / rel, local / rel if local else None)
    return got


def summary(data: bytes) -> dict:
    count = struct.unpack("<I", data[8:12])[0]
    table = {data[12 + 12 * k:16 + 12 * k]: struct.unpack("<II", data[16 + 12 * k:24 + 12 * k]) for k in range(count)}
    offset, length = table[b"META"]
    info = json.loads(data[offset:offset + length])
    return {
        "variant": info["variant"], "gnm_version": info["gnm_version"], "format": info["format"], "vertices": info["vertices"], "quads": info["quads"],
        "joints": [j["name"] for j in info["joints"]], "identity": len(info["identity_names"]), "expression": len(info["expression_names"]),
        "components": info["components"], "groups": len(info["groups"]), "landmarks": info["landmarks"],
        "samplers": [k for k in ("identity_sampler", "expression_sampler") if k in info], "pose_correctives": False, "licence": "Apache-2.0",
    }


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


def notes(version: str, asset: str, digest: str, models: list[str]) -> str:
    return "\n".join([
        f"# form3d-gnm {version} for the Form apps",
        "",
        "Google's GNM Head v4.0 for form3d's `frg-gnm`, as F3GNM files: " + ", ".join(f"`gnm/{m}.f3gnm`" for m in models) + ".",
        "The weights, the landmark set and the semantic sampler decoders are Apache-2.0 (Google LLC), converted here without",
        "quantization; the tongue was adapted by Google from tongue meshes Copyright (c) 2022 Salvador Medina (MIT). The",
        "licences and the statement of changes are in `NOTICE.md` and `licences/`.",
        "",
        f"An app downloads `{RELEASES}/form3d-gnm-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{digest}`), unpacks the folder",
        f"`form3d-gnm-{version}/` and hands the bytes of a `.f3gnm` file to `frg_gnm::GnmModel::from_bytes`;",
        "if the hash differs, nothing is installed. By installing it the user receives these files under their own licences.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--cache", type=Path, default=HERE / "dist" / "cache")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--local-weights", type=Path)
    parser.add_argument("--local-code", type=Path)
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing here")
    args = parser.parse_args()
    files = committed(args.ref)
    spec = json.loads(files["gnm.json"])
    version = spec["version"]
    if spec.get("format") != convert.FORMAT:
        raise SystemExit(f"gnm.json format {spec.get('format')} is not convert.py's {convert.FORMAT}")
    got = sources(spec, args.cache, args.local_weights, args.local_code)
    licence = spec["code"]["licence_file"]
    if files.get(licence["copy"]) != got[f"code:{licence['path']}"].read_bytes():
        raise SystemExit(f"form3d-gnm cannot be packed: {licence['copy']} is not the GNM repository's {licence['path']}")
    if b"Copyright (c) 2022 Salvador Medina" not in files.get(TONGUE, b""):
        raise SystemExit(f"form3d-gnm cannot be packed: {TONGUE} does not carry the tongue meshes' MIT licence")
    models = {}
    for name, row in sorted(spec["models"].items()):
        source = {
            "weights": {"repository": spec["weights"]["repository"], "revision": spec["weights"]["revision"], "file": row["weights"], "sha256": spec["weights"]["files"][row["weights"]]["sha256"]},
            "code": {"repository": spec["code"]["repository"], "commit": spec["code"]["commit"], "files": {rel: spec["code"]["files"][rel]["sha256"] for rel in (LANDMARKS, *(DECODERS if row["decoders"] else ()))}},
            "licence": "Apache-2.0",
            "copyright": "Copyright 2026 Google LLC",
        }
        data = convert.convert(
            got[f"weights:{row['weights']}"], got[f"code:{LANDMARKS}"], name, source,
            got[f"code:{DECODERS[0]}"] if row["decoders"] else None, got[f"code:{DECODERS[1]}"] if row["decoders"] else None,
        )
        files[f"gnm/{name}.f3gnm"] = data
        models[name] = summary(data)
    top = f"form3d-gnm-{version}"
    asset = f"{top}.tar"
    archive = build(files, top)
    digest = sha(archive)
    record = {
        "schema": 1,
        "library": "form3d-gnm",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": digest,
        "bytes": len(archive),
        "files": {name: {"sha256": sha(data), "bytes": len(data)} for name, data in sorted(files.items())},
        "models": models,
        "reader": f"form3d frg-gnm, F3GNM format {convert.FORMAT} (form3d 0.17.0 or later)",
        "sources": {
            "weights": {k: spec["weights"][k] for k in ("name", "repository", "revision", "licence")} | {"files": {n: {"url": r["url"], "sha256": r["sha256"]} for n, r in spec["weights"]["files"].items()}},
            "code": {k: spec["code"][k] for k in ("name", "repository", "commit", "licence")} | {"files": {n: {"url": r["url"], "sha256": r["sha256"]} for n, r in spec["code"]["files"].items()}},
        },
        "licences": {"gnm/*.f3gnm": "Apache-2.0 (Copyright 2026 Google LLC), NOTICE.md and licences/GNM-LICENSE.txt", "gnm/*.f3gnm, the tongue": "MIT (Copyright (c) 2022 Salvador Medina, tongue animation meshes adapted by Google), licences/Medina-tongue-MIT.txt", "README.md, NOTICE.md, gnm.json": "Apache-2.0 (LICENSE), Copyright 2026 NodeAgentc, Inc."},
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
    (args.out / asset).write_bytes(archive)
    (args.out / path.name).write_text(text, encoding="utf-8")
    (args.out / "RELEASE_NOTES.md").write_text(notes(version, asset, digest, sorted(models)), encoding="utf-8")
    made = sorted((args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files, sha256 {digest}, {len(archive)} bytes")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
