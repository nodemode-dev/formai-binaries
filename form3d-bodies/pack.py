#!/usr/bin/env python3
"""Pack form3d-bodies, the body data form3d's frg-body reads, into its release archive.

    python3 form3d-bodies/pack.py [--out DIR] [--cache DIR] [--ref REF] [--local-mhr DIR] [--local-mpfb2 DIR] [--check]

The upstream files named in bodies.json (the Momentum Human Rig v1.2.2 release
bundles and one names file at its commit, and the MPFB2 assets at their commit)
are taken from the cache (form3d-bodies/dist/cache by default, which git
ignores), from a local copy (--local-mhr, a folder holding the MHR bundles;
--local-mpfb2, an MPFB2 checkout) or downloaded, and every one is checked
against its SHA-256 in bodies.json before it is used; a file that differs stops
the pack. convert.py turns them into the F3BODY files that go into bodies/.

The text files come from git at REF (HEAD by default), never from the working
tree: README.md, NOTICE.md, LICENSE, bodies.json and licences/. The licence copies must
equal the upstream licence files byte for byte. The archive is
form3d-bodies-<version>.tar with one top folder form3d-bodies-<version>/, an
uncompressed tar with entries sorted, every time 0, owner and group 0 with no
names, files 0644 and folders 0755, so the same commit and the same upstream
files always give the same SHA-256.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record to
DIR (form3d-bodies/dist by default) and the record
records/form3d-bodies-<version>.json here: the version, the asset, its SHA-256
and size, every file with its SHA-256 and size, each body's kind and counts,
the upstream sources with their hashes and licences, and the source commit.
With --check it writes nothing here and fails when the record's version, asset,
SHA-256 or files differ from a fresh pack. Standard library only (Python 3.11
or later).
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
import tempfile
import urllib.request
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d-bodies"
TEXT = ("README.md", "NOTICE.md", "LICENSE", "bodies.json", "sliders.json")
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


def fetch(url: str, want: str | None, cache: Path, local: Path | None) -> Path:
    cache.parent.mkdir(parents=True, exist_ok=True)
    if cache.is_file() and (want is None or sha(cache.read_bytes()) == want):
        return cache
    if local is not None and local.is_file():
        if want is not None and sha(local.read_bytes()) != want:
            raise SystemExit(f"{local}: its SHA-256 is not the one bodies.json names")
        shutil.copyfile(local, cache)
        return cache
    print(f"  downloading {url}")
    part = cache.with_name(cache.name + ".part")
    with urllib.request.urlopen(url, timeout=120) as response, open(part, "wb") as out:
        shutil.copyfileobj(response, out, 1 << 20)
    got = sha(part.read_bytes())
    if want is not None and got != want:
        part.unlink()
        raise SystemExit(f"{url}: SHA-256 {got}, bodies.json names {want}; nothing is packed")
    part.replace(cache)
    return cache


def sources(spec: dict, cache: Path, local_mhr: Path | None, local_mpfb2: Path | None) -> tuple[dict[str, Path], Path]:
    needed = {"mhr-assets-v1-common.zip", "face_expression.py"} | {f"mhr-assets-v1-lod{b['lod']}.zip" for b in spec["bodies"].values() if b["source"] == "mhr"}
    mhr = {}
    for name, row in spec["mhr"]["files"].items():
        if name not in needed:
            continue
        local = local_mhr / name if local_mhr else None
        mhr[name] = fetch(row["url"], row["sha256"], cache / "mhr" / spec["mhr"]["release"] / name, local)
    m = spec["mpfb2"]
    root = cache / "mpfb2" / m["commit"]
    wanted = {m["prefix"] + rel: digest for rel, digest in m["files"].items()}
    pinned = m.get("pinned", {"count": 0, "sha256": sha(b"")})
    grouped = sorted(set(convert.mpfb2_files()) - set(wanted))
    wanted[m["licence_file"]["path"]] = m["licence_file"]["sha256"]
    if len(grouped) != pinned["count"] or sorted(set(wanted) - {m["licence_file"]["path"]} | set(grouped)) != convert.mpfb2_files():
        raise SystemExit("bodies.json does not list exactly the MPFB2 files convert.py reads")
    for rel, digest in sorted(wanted.items()):
        fetch(m["raw"] + rel, digest, root / rel, local_mpfb2 / rel if local_mpfb2 else None)
    lines = []
    for rel in grouped:
        path = fetch(m["raw"] + rel, None, root / rel, local_mpfb2 / rel if local_mpfb2 else None)
        lines.append(f"{rel}  {sha(path.read_bytes())}\n")
    if sha("".join(lines).encode("utf-8")) != pinned["sha256"]:
        for rel in grouped:
            (root / rel).unlink(missing_ok=True)
        raise SystemExit(f"the {len(grouped)} MPFB2 files bodies.json pins by digest do not match it; nothing is packed (their copies in the cache were removed)")
    return mhr, root


def licences(spec: dict, files: dict[str, bytes], mhr: dict[str, Path], mpfb_root: Path) -> list[str]:
    found = []
    row = spec["mhr"]["licence_file"]
    with zipfile.ZipFile(mhr[row["archive"]]) as bundle:
        upstream = bundle.read(row["member"])
    if sha(upstream) != row["sha256"] or files.get(row["copy"]) != upstream:
        found.append(f"{row['copy']} is not the {row['member']} of {row['archive']}")
    row = spec["mpfb2"]["licence_file"]
    if files.get(row["copy"]) != (mpfb_root / row["path"]).read_bytes():
        found.append(f"{row['copy']} is not MPFB2's {row['path']}")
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


def summary(data: bytes) -> dict:
    count = int.from_bytes(data[8:12], "little")
    table = {data[12 + 12 * k:16 + 12 * k]: (int.from_bytes(data[16 + 12 * k:20 + 12 * k], "little"), int.from_bytes(data[20 + 12 * k:24 + 12 * k], "little")) for k in range(count)}
    offset, length = table[b"META"]
    info = json.loads(data[offset:offset + length])
    groups: dict[str, int] = {}
    for c in info["components"]:
        groups[c["group"]] = groups.get(c["group"], 0) + 1
    return {
        "kind": info["kind"], "format": info["format"], "vertices": info["mesh_vertices"], "triangles": info["triangles"], "quads": info["quads"],
        "joints": len(info["joints"]), "components": groups, "controls": len(info["controls"]), "parameters": len(info["parameters"]),
        "correctives": bool(info.get("correctives")), "licence": info["source"]["licence"],
    }


def sliders(data: bytes) -> dict:
    table = json.loads(data)
    if table.get("format") != 1 or len({s["id"] for s in table["sliders"]}) != len(table["sliders"]):
        raise SystemExit("sliders.json is not a format 1 slider table with unique ids")
    age = next((s for s in table["sliders"] if s["id"] == "age"), None)
    if age is not None and age["min"] < 18:
        raise SystemExit("sliders.json lets the age go below 18 years")
    return {"format": table["format"], "version": table["version"], "sliders": [s["id"] for s in table["sliders"]], "rows": len(table["rows"]), "limits": len(table.get("limits", []))}


def source_commit(ref: str) -> str:
    paths = [f"{FOLDER}/{name}" for name in (*TEXT, "convert.py", "pack.py")] + [f"{FOLDER}/licences/"]
    return git("log", "-1", "--format=%H", ref, "--", *paths).decode().strip()


def notes(version: str, asset: str, digest: str, bodies: list[str]) -> str:
    return "\n".join([
        f"# form3d-bodies {version} for the Form apps",
        "",
        "The body data form3d's `frg-body` reads, as F3BODY files: " + ", ".join(f"`bodies/{b}.f3body`" for b in bodies) + ".",
        "The Momentum Human Rig data is Apache-2.0 (Meta Platforms, Inc. and affiliates), converted and quantized here; its",
        "licence and the statement of changes are in `NOTICE.md` and `licences/MHR-LICENSE.txt`. The MPFB2 (MakeHuman) base",
        "mesh, rig, weights and targets are CC0 1.0 (`licences/MPFB2-LICENSE.ASSETS.md`).",
        "",
        f"An app downloads `{RELEASES}/form3d-bodies-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{digest}`), unpacks the folder",
        f"`form3d-bodies-{version}/` and hands the bytes of a `.f3body` file to `frg_body::BodyModel::from_bytes`;",
        "if the hash differs, nothing is installed. By installing it the user receives these files under their own licences.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--cache", type=Path, default=HERE / "dist" / "cache")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--local-mhr", type=Path)
    parser.add_argument("--local-mpfb2", type=Path)
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing here")
    args = parser.parse_args()
    files = committed(args.ref)
    spec = json.loads(files["bodies.json"])
    version = spec["version"]
    if spec.get("format") != convert.FORMAT:
        raise SystemExit(f"bodies.json format {spec.get('format')} is not convert.py's {convert.FORMAT}")
    mhr, mpfb_root = sources(spec, args.cache, args.local_mhr, args.local_mpfb2)
    found = licences(spec, files, mhr, mpfb_root)
    if found:
        raise SystemExit("form3d-bodies cannot be packed:\n  " + "\n  ".join(found))
    bodies = {}
    for name, body in sorted(spec["bodies"].items()):
        if body["source"] == "mhr":
            with tempfile.TemporaryDirectory(dir=args.cache) as work:
                data = convert.convert_mhr(mhr["mhr-assets-v1-common.zip"], mhr[f"mhr-assets-v1-lod{body['lod']}.zip"], body["lod"], mhr["face_expression.py"], Path(work))
        else:
            data = convert.convert_mpfb2(mpfb_root)
        files[f"bodies/{name}.f3body"] = data
        bodies[name] = summary(data)
    top = f"form3d-bodies-{version}"
    asset = f"{top}.tar"
    archive = build(files, top)
    digest = sha(archive)
    record = {
        "schema": 1,
        "library": "form3d-bodies",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": digest,
        "bytes": len(archive),
        "files": {name: {"sha256": sha(data), "bytes": len(data)} for name, data in sorted(files.items())},
        "bodies": bodies,
        "reader": "form3d frg-body, F3BODY format " + str(convert.FORMAT) + "; sliders.json through frg-body's SliderTable (form3d 0.5.0 or later)",
        "sources": {
            "mhr": {k: spec["mhr"][k] for k in ("name", "repository", "release", "commit", "licence")} | {"files": {n: {"url": r["url"], "sha256": r["sha256"]} for n, r in spec["mhr"]["files"].items() if n in mhr}},
            "mpfb2": {k: spec["mpfb2"][k] for k in ("name", "repository", "commit", "licence")} | {"files": len(spec["mpfb2"]["files"]) + spec["mpfb2"].get("pinned", {}).get("count", 0), "pinned": spec["mpfb2"].get("pinned")},
        },
        "sliders": sliders(files["sliders.json"]),
        "licences": {"bodies/mhr-*.f3body": "Apache-2.0, NOTICE.md and licences/MHR-LICENSE.txt", "bodies/mpfb2.f3body": "CC0-1.0, licences/MPFB2-LICENSE.ASSETS.md", "README.md, NOTICE.md, bodies.json, sliders.json": "Apache-2.0 (LICENSE), Copyright 2026 NodeAgentc, Inc."},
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
    (args.out / "RELEASE_NOTES.md").write_text(notes(version, asset, digest, sorted(bodies)), encoding="utf-8")
    made = sorted((args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files, sha256 {digest}, {len(archive)} bytes")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
