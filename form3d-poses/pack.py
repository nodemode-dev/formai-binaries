#!/usr/bin/env python3
"""Pack form3d-poses, the pose library form3d's frg-pose reads, into its release archive.

    python3 form3d-poses/pack.py [--out DIR] [--ref REF] [--check]

The library is text in git: neutral.json holds the poses as convert.py read them from the upstream .blend (turns
from rest on a skeleton with directions and no lengths, and face moves as fractions), and poses.json holds what
bake/ made of them (rotations for the MHR and MPFB2 bodies and the posable base meshes, face control values, the credit). Both steps are
offline and neither runs here, so a workflow rebuilds the archive from the commit alone. Every file is taken from
git at REF (HEAD by default), never from the working tree, and checked: the formats, unique ids, the same poses in
both files, unit rotations, control values between 0 and 1, rotations for every full and hand pose on every base,
the credit of library.json in poses.json, neutral.json, NOTICE.md and README.md, no lengths in the neutral skeleton, no U+2014. The archive
is form3d-poses-<version>.tar with one top folder form3d-poses-<version>/, an uncompressed tar with entries sorted,
every time 0, owner and group 0 with no names, files 0644 and folders 0755, so the same commit always gives the
same SHA-256.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record to DIR (form3d-poses/dist by default)
and the record records/form3d-poses-<version>.json here. With --check it writes nothing here and fails when the
record's version, asset, SHA-256 or files differ from a fresh pack. Standard library only (Python 3.11 or later).
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import math
import subprocess
import sys
import tarfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d-poses"
PACKED = ("README.md", "NOTICE.md", "LICENSE", "library.json", "neutral.json", "poses.json", "licences/README.md")
TOOLS = ("convert.py", "pack.py", "bake/Cargo.toml", "bake/src/main.rs", "bake/src/face.rs")
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
CHECKED = ("version", "asset", "sha256", "files")
CATEGORIES = ("full", "hands", "face", "eyes", "mouth")
BASES = ("mhr", "mpfb", "body-female-realistic", "body-male-realistic", "body-female-stylized", "body-male-stylized")


def git(*args: str) -> bytes:
    return subprocess.run(["git", "-C", str(REPO), *args], check=True, capture_output=True).stdout


def committed(ref: str) -> dict[str, bytes]:
    files = {}
    for name in PACKED:
        try:
            files[name] = git("show", f"{ref}:{FOLDER}/{name}")
        except subprocess.CalledProcessError:
            raise SystemExit(f"not committed at {ref}: {FOLDER}/{name}")
    return files


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def turn(q) -> bool:
    return isinstance(q, list) and len(q) == 4 and all(math.isfinite(x) for x in q) and abs(math.hypot(*q) - 1.0) < 1e-3


def problems(files: dict[str, bytes]) -> list[str]:
    found = [f"{name}: holds an em dash" for name, data in files.items() if "\u2014".encode() in data]
    spec, neutral, poses = (json.loads(files[n]) for n in ("library.json", "neutral.json", "poses.json"))
    for name, data in (("neutral.json", neutral), ("poses.json", poses)):
        if data.get("format") != spec["format"]:
            found.append(f"{name}: format {data.get('format')} is not library.json's {spec['format']}")
    if poses["credit"] != spec["credit"] or neutral.get("credit") != spec["credit"]["line"]:
        found.append("poses.json and neutral.json must both hold library.json's credit")
    if spec["credit"]["line"].encode() not in files["NOTICE.md"] or spec["credit"]["line"].encode() not in files["README.md"]:
        found.append("NOTICE.md and README.md must both hold library.json's credit line")
    names = [j["name"] for j in neutral["skeleton"]]
    for j in neutral["skeleton"]:
        if set(j) != {"name", "parent", "slot", "direction"} or (j["direction"] and abs(math.hypot(*j["direction"]) - 1.0) > 1e-3):
            found.append(f"neutral.json: {j['name']} must hold a unit direction and nothing else")
    made = [p["id"] for p in poses["poses"]]
    if len(set(made)) != len(made):
        found.append("poses.json: an id is used twice")
    if made != [p["id"] for p in neutral["poses"]]:
        found.append("poses.json and neutral.json do not hold the same poses in the same order")
    for p in neutral["poses"]:
        if any(n not in names or not turn(q) for n, q in p.get("joints", {}).items()):
            found.append(f"neutral.json: {p['id']} has a joint the skeleton lacks or a value that is not a rotation")
    known = set()
    for ids in poses["scopes"].values():
        known.update(ids)
    for p in poses["poses"]:
        if p["category"] not in CATEGORIES:
            found.append(f"{p['id']}: category {p['category']}")
        controls = p.get("face", {}).get("controls", {})
        if any(not 0.0 <= v <= 1.0 for v in controls.values()):
            found.append(f"{p['id']}: a face control outside 0 to 1")
        if p["category"] in poses["scopes"] and set(controls) - set(poses["scopes"][p["category"]]):
            found.append(f"{p['id']}: a control its category does not own")
        for base in BASES if p["category"] in ("full", "hands") else ():
            rows = poses["targets"].get(base, {}).get(p["id"])
            if not rows or not all(turn(q) for q in rows.values()):
                found.append(f"{p['id']}: no usable rotations for {base}")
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


def source_commit(ref: str) -> str:
    paths = [f"{FOLDER}/{name}" for name in (*PACKED, *TOOLS)]
    return git("log", "-1", "--format=%H", ref, "--", *paths).decode().strip()


def notes(version: str, asset: str, digest: str, counts: dict[str, int], credit: dict, reader: dict) -> str:
    return "\n".join([
        f"# form3d-poses {version} for the Form apps",
        "",
        f"The pose library form3d's `frg-pose` reads: {counts['full']} full-body poses, {counts['hands']} hand poses, {counts['face']} faces,",
        f"{counts['eyes']} eye and {counts['mouth']} mouth poses, for the MHR and MPFB2 bodies and any skeleton with a name map.",
        "",
        f"{credit['line']} Any app that offers these poses shows that line in its About panel.",
        "",
        f"An app downloads `{RELEASES}/form3d-poses-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{digest}`), unpacks the folder",
        f"`form3d-poses-{version}/` and hands the bytes of `poses.json` to `frg_pose::PoseLibrary::from_bytes` (form3d {reader['form3d']}",
        "or later); if the hash differs, nothing is installed.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing here")
    args = parser.parse_args()
    files = committed(args.ref)
    found = problems(files)
    if found:
        raise SystemExit("form3d-poses cannot be packed:\n  " + "\n  ".join(found))
    spec = json.loads(files["library.json"])
    version = spec["version"]
    counts = {c: 0 for c in CATEGORIES}
    for p in json.loads(files["poses.json"])["poses"]:
        counts[p["category"]] += 1
    top = f"form3d-poses-{version}"
    asset = f"{top}.tar"
    archive = build(files, top)
    digest = sha(archive)
    record = {
        "schema": 1,
        "library": "form3d-poses",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": digest,
        "bytes": len(archive),
        "files": {name: {"sha256": sha(data), "bytes": len(data)} for name, data in sorted(files.items())},
        "poses": counts,
        "bases": list(BASES),
        "reader": spec["reader"],
        "credit": spec["credit"],
        "licences": {"poses.json, neutral.json": f"{spec['credit']['licence']} ({spec['credit']['title']}, {spec['credit']['author']}), changed as NOTICE.md lists", "*": "Apache-2.0 (LICENSE), Copyright 2026 NodeAgentc, Inc."},
        "sources": spec["source"],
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
    (args.out / "RELEASE_NOTES.md").write_text(notes(version, asset, digest, counts, spec["credit"], spec["reader"]), encoding="utf-8")
    made = sorted((args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files, {sum(counts.values())} poses, sha256 {digest}, {len(archive)} bytes")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
