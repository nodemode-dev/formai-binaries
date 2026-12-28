#!/usr/bin/env python3
import argparse
import gzip
import hashlib
import io
import json
import os
import re
import shutil
import sys
import tarfile
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
REPO = "https://github.com/nodemode-dev/formai-binaries"
RECORD = HERE / "records" / "vectorimport-licence.json"
WINDOWS = "x86_64-pc-windows-msvc"
TRIPLES = ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-unknown-linux-gnu", WINDOWS)
TAG = "vectorimport-{release}"
FOLDER = "vectorimport-{release}-{triple}"
ARCHIVE = FOLDER + ".tar.gz"
SOURCE_ASSET = "vectorimport-source-{release}.tar.gz"
APP_RECORD = "vectorimport.json"
OWN_SOURCES = ("CMakeLists.txt", "LICENSE", "README.md", "SOURCES.md", "SOURCE-OFFER.txt", "build", "licences", "records", "src", "templates", "tools")
DOCUMENTS = {
    "LICENSE.txt": HERE / "LICENSE",
    "MPL-2.0.txt": HERE / "licences" / "MPL-2.0.txt",
    "LCMS2-LICENSE.txt": HERE / "licences" / "LCMS2-LICENSE.txt",
    "ZLIB-LICENSE.txt": HERE / "licences" / "ZLIB-LICENSE.txt",
    "BOOST-LICENSE_1_0.txt": HERE / "licences" / "BOOST-LICENSE_1_0.txt",
    "SOURCE-OFFER.txt": HERE / "SOURCE-OFFER.txt",
}
WINDOWS_DOCUMENTS = {
    "MINGW-W64-RUNTIME.txt": HERE / "licences" / "MINGW-W64-RUNTIME.txt",
    "WINPTHREADS-COPYING.txt": HERE / "licences" / "WINPTHREADS-COPYING.txt",
}
MINIMUM_OS = {
    "aarch64-apple-darwin": "macOS 11",
    "x86_64-apple-darwin": "macOS 10.15",
    "x86_64-unknown-linux-gnu": "glibc 2.35 and the libstdc++ of GCC 12",
    WINDOWS: "Windows 10",
}
EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "315532800"))


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def dump(path, data):
    Path(path).write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def program(triple):
    return "vectorimport.exe" if triple == WINDOWS else "vectorimport"


def documents(triple):
    return {**DOCUMENTS, **(WINDOWS_DOCUMENTS if triple == WINDOWS else {})}


def walk_files(root):
    return sorted(p.relative_to(root).as_posix() for p in Path(root).rglob("*") if p.is_file() and "__pycache__" not in p.parts)


def file_entries(root, first):
    entries = [{"path": rel, "sha256": sha256_file(Path(root) / rel), "bytes": (Path(root) / rel).stat().st_size} for rel in walk_files(root)]
    return sorted(entries, key=lambda e: (e["path"] != first, e["path"]))


def verify_folder(folder, expected):
    present = set(walk_files(folder))
    listed = {e["path"]: e["sha256"] for e in expected}
    problems = [f"{rel} is missing" for rel in listed if rel not in present]
    problems += [f"{rel} is not in the record" for rel in present if rel not in listed]
    problems += [f"{rel} does not match its recorded sha256" for rel in present if rel in listed and sha256_file(Path(folder) / rel) != listed[rel]]
    return sorted(problems)


def reproducible_tar(files, target, programs=()):
    folders = sorted({str(parent) for name in files for parent in Path(name).parents if str(parent) != "."})
    with open(target, "wb") as out, gzip.GzipFile(filename="", mode="wb", fileobj=out, mtime=0, compresslevel=6) as packed:
        with tarfile.open(fileobj=packed, mode="w", format=tarfile.GNU_FORMAT) as tar:
            for name in sorted([*folders, *files]):
                info = tarfile.TarInfo(name)
                info.mtime = EPOCH
                if name in files:
                    content = files[name]
                    data = content if isinstance(content, bytes) else content.read_bytes()
                    info.size = len(data)
                    info.mode = 0o755 if name in programs else 0o644
                    tar.addfile(info, io.BytesIO(data))
                else:
                    info.type = tarfile.DIRTYPE
                    info.mode = 0o755
                    tar.addfile(info)


def fill(template, record, triple=""):
    text = (HERE / "templates" / template).read_text(encoding="utf-8")
    values = {"release": record["release"], "triple": triple, **{p["key"]: p["version"] for p in record["source"]["upstream"]}}
    for key, value in values.items():
        text = text.replace("{" + key + "}", value)
    return text


def stage(args):
    record = load(args.record)
    triple = args.triple
    built = Path(args.built)
    if not (built / program(triple)).is_file():
        sys.exit(f"no built program in {built}")
    folder = Path(args.out) / FOLDER.format(release=record["release"], triple=triple)
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    for rel in walk_files(built):
        (folder / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(built / rel, folder / rel)
        (folder / rel).chmod(0o755)
    texts = {name: path.read_bytes() for name, path in documents(triple).items()}
    texts["THIRD-PARTY-NOTICES.txt"] = fill("THIRD-PARTY-NOTICES.txt", record, triple).encode("utf-8")
    texts["README.md"] = fill("README.md", record, triple).encode("utf-8")
    for name, data in texts.items():
        (folder / name).write_bytes(data)
        (folder / name).chmod(0o644)
    print(f"staged {folder}")


def record_cmd(args):
    record = load(args.record)
    triple, release = args.triple, record["release"]
    folder = Path(args.stage)
    if folder.name != FOLDER.format(release=release, triple=triple):
        sys.exit(f"{folder.name} is not the folder name the record expects for {triple}")
    for rel in walk_files(folder):
        if any(name.lower() in rel.lower() for name in record["licence_gates"]["forbidden_names"]):
            sys.exit(f"{rel} matches a forbidden name of the licence gates")
    for name in documents(triple):
        record["documents"][name] = sha256_file(folder / name)
    record["documents"] = dict(sorted(record["documents"].items()))
    record["targets"][triple] = {
        "archive": ARCHIVE.format(release=release, triple=triple),
        "folder": folder.name,
        "programs": [program(triple)],
        "library_dir": "" if triple == WINDOWS else "lib",
        "minimum_os": MINIMUM_OS[triple],
        "toolchain": args.toolchain,
        "verification": args.verification,
        "files": file_entries(folder, program(triple)),
    }
    record["targets"] = {t: record["targets"][t] for t in TRIPLES if t in record["targets"]}
    dump(args.record, record)
    print(f"recorded {triple}: {len(record['targets'][triple]['files'])} files")


def flat(record):
    return {
        "schema": 1,
        "program": record["program"],
        "release": record["release"],
        "licence": record["licence"],
        "url": f"{REPO}/releases/download/{TAG.format(release=record['release'])}/" + "{archive}",
        "targets": {t: {"archive": v["archive"], "folder": v["folder"], "program": v["programs"][0]} for t, v in record["targets"].items()},
        "files": [{"triple": t, "path": f["path"], "sha256": f["sha256"]} for t, v in record["targets"].items() for f in v["files"]],
    }


def pack(args):
    record = load(args.record)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    made = []
    for triple, target in record["targets"].items():
        folder = Path(args.stage_root) / target["folder"]
        problems = verify_folder(folder, target["files"]) if folder.is_dir() else [f"no staged folder {folder}"]
        if problems:
            sys.exit(f"{triple}: {problems[:3]}")
        archive = out / target["archive"]
        reproducible_tar({f"{target['folder']}/{e['path']}": folder / e["path"] for e in target["files"]}, archive,
                         {f"{target['folder']}/{e['path']}" for e in target["files"] if e["path"] in target["programs"] or e["path"].startswith("lib/")})
        check = out / ".verify"
        shutil.rmtree(check, ignore_errors=True)
        check.mkdir()
        with tarfile.open(archive) as bundle:
            bundle.extractall(check, filter="data")
        problems = verify_folder(check / target["folder"], target["files"])
        shutil.rmtree(check)
        if problems:
            sys.exit(f"{triple}: the re-extracted archive does not match the record: {problems[:3]}")
        print(f"packed {archive.name}, re-extracted and verified {len(target['files'])} files")
        made.append(archive)
    if not made:
        sys.exit("the record has no targets, so nothing was packed")
    files = {}
    for part in record["source"]["upstream"]:
        name = Path(part["url"]).name
        if part["key"] == "boost":
            files["upstream/boost.txt"] = f"{part['name']} {part['version']}, headers used while building, is {part['url']}\nsha256 {part['sha256']}\n".encode()
            continue
        local = Path(args.sources) / name if args.sources else out / ".sources" / name
        if not local.is_file():
            local.parent.mkdir(parents=True, exist_ok=True)
            urllib.request.urlretrieve(part["url"], local)
        if sha256_file(local) != part["sha256"]:
            sys.exit(f"{name} does not match its pinned sha256")
        files[f"upstream/{name}"] = local
    for name in OWN_SOURCES:
        path = HERE / name
        for real in [path] if path.is_file() else [path / rel for rel in walk_files(path)]:
            if real != RECORD:
                files[f"formai-binaries/vectorimport/{real.relative_to(HERE).as_posix()}"] = real
    files[f"formai-binaries/vectorimport/records/{RECORD.name}"] = Path(args.record).read_bytes()
    source = out / SOURCE_ASSET.format(release=record["release"])
    reproducible_tar(files, source, {"formai-binaries/vectorimport/build/vectorimport.sh"})
    shutil.rmtree(out / ".sources", ignore_errors=True)
    shutil.copyfile(args.record, out / RECORD.name)
    dump(out / APP_RECORD, flat(record))
    made += [source, out / RECORD.name, out / APP_RECORD]
    (out / "SHA256SUMS").write_text("".join(f"{sha256_file(p)}  {p.name}\n" for p in sorted(made, key=lambda p: p.name)), encoding="utf-8")
    (out / "RELEASE_NOTES.md").write_text(fill("RELEASE_NOTES.md", record), encoding="utf-8")
    print(f"wrote {source.name}, {APP_RECORD}, SHA256SUMS and RELEASE_NOTES.md for {TAG.format(release=record['release'])}")


def app_record(args):
    data = flat(load(args.record))
    dump(args.out, data)
    print(f"wrote {args.out}: {len(data['files'])} pinned files over {len(data['targets'])} triples")


def check(args):
    record = load(args.record)
    problems = []
    if record.get("schema") != 2 or record.get("program") != "vectorimport":
        problems.append("schema 2 record of vectorimport expected")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(-[0-9]+)?", record.get("release", "")):
        problems.append("the release is not a version number")
    if record["source"]["asset"] != SOURCE_ASSET.format(release=record["release"]):
        problems.append("the source asset does not carry the release's name")
    for part in record["source"]["upstream"]:
        if not re.fullmatch(r"[0-9a-f]{64}", part.get("sha256", "")) or not part["url"].startswith("https://"):
            problems.append(f"{part['name']} has no pin")
    for name, path in {**DOCUMENTS, **WINDOWS_DOCUMENTS}.items():
        if not path.is_file():
            problems.append(f"{name} is missing at {path}")
        elif record["documents"].get(name, sha256_file(path)) != sha256_file(path):
            problems.append(f"{name} differs from the one recorded")
    problems += [f"{triple} is not a known triple" for triple in record["targets"] if triple not in TRIPLES]
    print("\n".join(problems) if problems else "record and documents are in order")
    return 1 if problems else 0


def main():
    ap = argparse.ArgumentParser(prog="vibin", description="vectorimport releases: stage, record, pack and the app's record")
    sub = ap.add_subparsers(dest="cmd", required=True)
    commands = {}
    for name, fn, text in (
        ("stage", stage, "make the archive folder from a built program and the notices"),
        ("record", record_cmd, "write one triple's files into the record"),
        ("pack", pack, "pack every recorded triple, the source asset, the records, SHA256SUMS and the notes"),
        ("app-record", app_record, "the flat record an app ships and checks downloads against"),
        ("check", check, "the record's pins and the notice files are in place"),
    ):
        commands[name] = sub.add_parser(name, help=text)
        commands[name].add_argument("--record", default=str(RECORD))
        commands[name].set_defaults(fn=fn)
    for name in ("stage", "record"):
        commands[name].add_argument("--triple", choices=TRIPLES, required=True)
    commands["stage"].add_argument("--built", required=True, help="the build script's stage folder")
    commands["record"].add_argument("--stage", required=True)
    commands["record"].add_argument("--toolchain", default="")
    commands["record"].add_argument("--verification", default="")
    commands["pack"].add_argument("--stage-root", required=True)
    commands["pack"].add_argument("--sources", help="a folder that already holds the pinned upstream archives")
    for name in ("stage", "pack", "app-record"):
        commands[name].add_argument("--out", required=True)
    args = ap.parse_args()
    sys.exit(args.fn(args) or 0)


if __name__ == "__main__":
    main()
