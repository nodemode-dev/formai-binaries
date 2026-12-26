#!/usr/bin/env python3
"""formremote's releases: licences, notices, stage, record and pack.

    python3 formremote/pack.py licences
    python3 formremote/pack.py stage --triple T --built FOLDER --out FOLDER
    python3 formremote/pack.py record --triple T --stage FOLDER [--toolchain S] [--verification S]
    python3 formremote/pack.py pack --stage-root FOLDER --out FOLDER
    python3 formremote/pack.py check

licences reads the locked dependency tree of every triple with cargo metadata
and fails when a crate has no permissive licence to choose. stage makes the
archive folder: the program, README.md, THREAT_MODEL.md, LICENSE, NOTICE.md and
THIRD-PARTY-NOTICES.txt with the licence texts of every crate in that build,
read from the crates themselves. record writes the SHA-256 of each file into
records/formremote-licence.json; pack checks the staged folders against the
record and writes reproducible archives, SHA256SUMS, the record and the release
notes. check looks at the record alone. Standard library only.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
RECORD = HERE / "records" / "formremote-licence.json"
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
TRIPLES = ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc")
MINIMUM_OS = {
    "aarch64-apple-darwin": "macOS 11",
    "x86_64-apple-darwin": "macOS 10.15",
    "x86_64-unknown-linux-gnu": "glibc 2.35",
    "x86_64-pc-windows-msvc": "Windows 10",
}
DOCUMENTS = ("README.md", "THREAT_MODEL.md", "LICENSE", "NOTICE.md")
ALLOWED = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD", "Unicode-3.0"}
TEXTS = re.compile(r"^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE)", re.I)
EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "315532800"))


def version() -> str:
    return tomllib.loads((HERE / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["metadata"]["formremote"]["version"]


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def dump(path: Path, data: dict) -> None:
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def permissive(expression: str) -> bool:
    tokens = re.findall(r"\(|\)|[^\s()]+", expression.replace("/", " OR "))

    def either(at: int) -> tuple[bool, int]:
        good, at = both(at)
        while at < len(tokens) and tokens[at] == "OR":
            other, at = both(at + 1)
            good = good or other
        return good, at

    def both(at: int) -> tuple[bool, int]:
        good, at = one(at)
        while at < len(tokens) and tokens[at] == "AND":
            other, at = one(at + 1)
            good = good and other
        return good, at

    def one(at: int) -> tuple[bool, int]:
        if tokens[at] == "(":
            good, at = either(at + 1)
            return good, at + 1
        good, at = tokens[at] in ALLOWED, at + 1
        if at < len(tokens) and tokens[at] == "WITH":
            at += 2
        return good, at

    return bool(tokens) and either(0)[0]


def crates(triple: str) -> list[dict]:
    """Every registry crate that is linked into the program or runs to build it."""
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", triple]
    data = json.loads(subprocess.run(command, cwd=HERE, check=True, capture_output=True).stdout)
    packages = {package["id"]: package for package in data["packages"]}
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    todo = [package["id"] for package in data["packages"] if package["name"] == "formremote"]
    seen = set(todo)
    while todo:
        for dependency in nodes[todo.pop()]["deps"]:
            if any(kind["kind"] != "dev" for kind in dependency["dep_kinds"]) and dependency["pkg"] not in seen:
                seen.add(dependency["pkg"])
                todo.append(dependency["pkg"])
    return sorted((packages[key] for key in seen if packages[key]["source"]), key=lambda p: (p["name"], p["version"]))


def refused(found: list[dict]) -> list[str]:
    return [f"{c['name']} {c['version']}: {c['license']}" for c in found if not permissive(c["license"] or "")]


def licences(_: argparse.Namespace) -> int:
    bad = {}
    for triple in TRIPLES:
        found = crates(triple)
        bad.update(dict.fromkeys(refused(found)))
        print(f"{triple}: {len(found)} crates")
    print("\n".join(["not permissive:", *bad]) if bad else "every crate has a permissive licence")
    return 1 if bad else 0


def notices(triple: str) -> str:
    found = crates(triple)
    if refused(found):
        sys.exit(f"not permissive: {refused(found)}")
    out = [
        f"formremote {version()} for {triple}: the crates in this build and their licences.\n"
        "Where a crate offers a choice, it is used under the MIT, Apache-2.0, BSD, ISC or zlib licence it offers.\n"
    ]
    texts: dict[str, list[str]] = {}
    for crate in found:
        name = f"{crate['name']} {crate['version']}"
        out.append(f"{name}\n    {crate['license']}\n    {crate['repository'] or 'https://crates.io/crates/' + crate['name']}\n")
        folder = Path(crate["manifest_path"]).parent
        files = sorted(path for path in folder.iterdir() if path.is_file() and TEXTS.match(path.name))
        if not files:
            who = ", ".join(crate["authors"]) or "its authors"
            texts.setdefault(f"The crate carries no licence file. Copyright {who}. Licence: {crate['license']}; the Apache-2.0 text is in LICENSE.", []).append(name)
        for path in files:
            texts.setdefault(path.read_text(encoding="utf-8", errors="replace").strip(), []).append(name)
    for text, names in texts.items():
        out.append("=" * 78 + "\n" + ", ".join(names) + "\n" + "=" * 78 + "\n\n" + text + "\n")
    return "\n".join(out)


def program(triple: str) -> str:
    return "formremote.exe" if "windows" in triple else "formremote"


def folder_name(triple: str) -> str:
    return f"formremote-{version()}-{triple}"


def files_of(folder: Path) -> list[dict]:
    paths = sorted(path for path in folder.rglob("*") if path.is_file())
    return [{"path": p.relative_to(folder).as_posix(), "sha256": sha256(p), "bytes": p.stat().st_size} for p in paths]


def stage(args: argparse.Namespace) -> int:
    built = Path(args.built) / program(args.triple)
    if not built.is_file():
        sys.exit(f"no built program at {built}")
    folder = Path(args.out) / folder_name(args.triple)
    if folder.exists():
        sys.exit(f"{folder} is there already")
    folder.mkdir(parents=True)
    shutil.copyfile(built, folder / built.name)
    (folder / built.name).chmod(0o755)
    for name in DOCUMENTS:
        shutil.copyfile(HERE / name, folder / name)
    (folder / "THIRD-PARTY-NOTICES.txt").write_text(notices(args.triple), encoding="utf-8")
    print(f"staged {folder}")
    return 0


def record(args: argparse.Namespace) -> int:
    folder = Path(args.stage)
    if folder.name != folder_name(args.triple):
        sys.exit(f"{folder.name} is not the folder for {args.triple}")
    data = load(RECORD)
    data["release"] = version()
    data["documents"] = {name: sha256(HERE / name) for name in DOCUMENTS}
    data["source"] = {"commit": subprocess.run(["git", "-C", str(HERE), "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip(), "cargo_lock_sha256": sha256(HERE / "Cargo.lock")}
    data["targets"][args.triple] = {
        "archive": f"{folder.name}.tar.gz",
        "folder": folder.name,
        "programs": [program(args.triple)],
        "minimum_os": MINIMUM_OS[args.triple],
        "toolchain": args.toolchain,
        "verification": args.verification,
        "files": files_of(folder),
    }
    data["targets"] = {triple: data["targets"][triple] for triple in TRIPLES if triple in data["targets"]}
    dump(RECORD, data)
    print(f"recorded {args.triple}: {len(files_of(folder))} files")
    return 0


def archive(folder: Path, target: Path, programs: list[str]) -> None:
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as tar:
        top = tarfile.TarInfo(folder.name)
        top.type, top.mode, top.mtime = tarfile.DIRTYPE, 0o755, EPOCH
        tar.addfile(top)
        for entry in files_of(folder):
            info = tarfile.TarInfo(f"{folder.name}/{entry['path']}")
            info.size, info.mtime = entry["bytes"], EPOCH
            info.mode = 0o755 if entry["path"] in programs else 0o644
            tar.addfile(info, io.BytesIO((folder / entry["path"]).read_bytes()))
    with open(target, "wb") as out, gzip.GzipFile(filename="", mode="wb", fileobj=out, mtime=0, compresslevel=6) as packed:
        packed.write(raw.getvalue())


def pack(args: argparse.Namespace) -> int:
    data = load(RECORD)
    if data["release"] != version() or not data["targets"]:
        sys.exit("the record has no targets for this version")
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    made = []
    for triple, target in data["targets"].items():
        folder = Path(args.stage_root) / target["folder"]
        if not folder.is_dir() or files_of(folder) != target["files"]:
            sys.exit(f"{triple}: the staged folder is missing or differs from the record")
        archive(folder, out / target["archive"], target["programs"])
        with tarfile.open(out / target["archive"]) as bundle:
            for entry in target["files"]:
                handle = bundle.extractfile(f"{target['folder']}/{entry['path']}")
                if handle is None or hashlib.sha256(handle.read()).hexdigest() != entry["sha256"]:
                    sys.exit(f"{triple}: {entry['path']} in the archive differs from the record")
        made.append(out / target["archive"])
    shutil.copyfile(RECORD, out / RECORD.name)
    made.append(out / RECORD.name)
    (out / "SHA256SUMS").write_text("".join(f"{sha256(p)}  {p.name}\n" for p in sorted(made)), encoding="utf-8")
    (out / "RELEASE_NOTES.md").write_text(
        f"formremote {version()}, the program FormTools starts when one person helps another on the same private network.\n\n"
        "FormTools downloads the archive for its computer when it is first needed and checks every file against the record it carries. "
        "What the program does and does not protect against is in THREAT_MODEL.md inside each archive. Apache-2.0.\n",
        encoding="utf-8",
    )
    print(f"packed {len(made) - 1} archives into {out}; tag formremote-{version()}, address {RELEASES}/formremote-{version()}/")
    return 0


def check(_: argparse.Namespace) -> int:
    data = load(RECORD)
    problems = []
    if data.get("schema") != 2 or data.get("program") != "formremote" or data.get("release") != version():
        problems.append(f"a schema 2 record of formremote {version()} is expected")
    if data["targets"]:
        problems += [f"{name} changed since the record" for name, value in data["documents"].items() if sha256(HERE / name) != value]
        if data["source"]["cargo_lock_sha256"] != sha256(HERE / "Cargo.lock"):
            problems.append("Cargo.lock changed since the record")
    for triple, target in data["targets"].items():
        if triple not in TRIPLES or target["archive"] != f"{folder_name(triple)}.tar.gz":
            problems.append(f"{triple} is not a target of this version")
        if target["files"] and not all(re.fullmatch(r"[0-9a-f]{64}", entry["sha256"]) for entry in target["files"]):
            problems.append(f"{triple} has a file without a hash")
    problems += [f"{name} is missing" for name in DOCUMENTS if not (HERE / name).is_file()]
    print("\n".join(problems) if problems else "the record and the documents are in order")
    return 1 if problems else 0


def main() -> int:
    parser = argparse.ArgumentParser(prog="pack.py", description="formremote's licences, record and archives")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("licences").set_defaults(run=licences)
    commands.add_parser("check").set_defaults(run=check)
    one = commands.add_parser("stage")
    one.add_argument("--triple", choices=TRIPLES, required=True)
    one.add_argument("--built", required=True)
    one.add_argument("--out", required=True)
    one.set_defaults(run=stage)
    one = commands.add_parser("record")
    one.add_argument("--triple", choices=TRIPLES, required=True)
    one.add_argument("--stage", required=True)
    one.add_argument("--toolchain", default="")
    one.add_argument("--verification", default="")
    one.set_defaults(run=record)
    one = commands.add_parser("pack")
    one.add_argument("--stage-root", required=True)
    one.add_argument("--out", required=True)
    one.set_defaults(run=pack)
    args = parser.parse_args()
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
