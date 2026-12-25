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
TRIPLES = ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "aarch64-linux-android")
TAG = "ttfautohint-{release}"
ARCHIVE = "ttfautohint-{release}-{triple}.tar.gz"
FOLDER = "ttfautohint-{release}-{triple}"
SOURCE_ASSET = "ttfautohint-source-{release}.tar.gz"
APP_RECORD = "ttfautohint-licence.json"
DOCUMENTS = {
    "FTL.TXT": HERE / "licences" / "FTL.TXT",
    "LGPL-2.1.txt": HERE.parent / "LGPL-2.1.txt",
    "HARFBUZZ-COPYING.txt": HERE / "licences" / "HARFBUZZ-COPYING.txt",
    "LGPL-OFFER.txt": HERE / "LGPL-OFFER.txt",
}
MINIMUM_OS = {
    "aarch64-apple-darwin": "macOS 11",
    "x86_64-apple-darwin": "macOS 10.15",
    "x86_64-unknown-linux-gnu": "glibc 2.35",
    "x86_64-pc-windows-msvc": "Windows 10",
    "aarch64-linux-android": "Android 14 (API level 34), arm64-v8a",
}
EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "315532800"))


def release_arg(value):
    if not re.fullmatch(r"[0-9A-Za-z][0-9A-Za-z.\-]{0,40}", value):
        raise argparse.ArgumentTypeError("a release number holds letters, digits, dots and hyphens")
    return value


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
    return "ttfautohint.exe" if "windows" in triple else "ttfautohint"


def walk_files(root):
    out = []
    for folder, dirs, files in os.walk(root):
        dirs.sort()
        for name in sorted(files):
            out.append((Path(folder) / name).relative_to(root).as_posix())
    return sorted(out)


def file_entries(root, first):
    entries = [{"path": rel, "sha256": sha256_file(Path(root) / rel), "bytes": (Path(root) / rel).stat().st_size} for rel in walk_files(root)]
    entries.sort(key=lambda e: (e["path"] != first, e["path"]))
    return entries


def verify_folder(folder, expected):
    present = {rel: Path(folder) / rel for rel in walk_files(folder)}
    problems = []
    for entry in expected:
        rel = entry["path"]
        if rel not in present:
            problems.append(f"{rel} is missing")
        elif sha256_file(present[rel]) != entry["sha256"]:
            problems.append(f"{rel} does not match its recorded sha256")
    listed = {e["path"] for e in expected}
    problems += [f"{rel} is not in the record" for rel in present if rel not in listed]
    return problems


def reproducible_tar(source_dir, folder, target):
    source_dir = Path(source_dir)
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as tar:
        names = [folder] + [folder + "/" + rel for rel in walk_files(source_dir)]
        for arc in names:
            real = source_dir if arc == folder else source_dir / arc[len(folder) + 1:]
            info = tarfile.TarInfo(arc)
            info.mtime = EPOCH
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            if real.is_dir():
                info.type = tarfile.DIRTYPE
                info.mode = 0o755
                tar.addfile(info)
            else:
                info.size = real.stat().st_size
                info.mode = 0o755 if os.access(real, os.X_OK) else 0o644
                with open(real, "rb") as handle:
                    tar.addfile(info, handle)
    with open(target, "wb") as out:
        with gzip.GzipFile(filename="", mode="wb", fileobj=out, mtime=0, compresslevel=6) as gz:
            gz.write(raw.getvalue())


def fill(template, record, triple=""):
    text = (HERE / "templates" / template).read_text(encoding="utf-8")
    parts = {p["key"]: p for p in record["source"]["upstream"]}
    return (text.replace("{release}", record["release"]).replace("{triple}", triple)
            .replace("{freetype}", parts["freetype"]["version"]).replace("{harfbuzz}", parts["harfbuzz"]["version"]))


def stage(args):
    record = load(args.record)
    triple, release = args.triple, record["release"]
    built = Path(args.built) / program(triple)
    if not built.is_file():
        sys.exit(f"no built program at {built}")
    folder = Path(args.out) / FOLDER.format(release=release, triple=triple)
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    shutil.copy2(built, folder / program(triple))
    for name, source in DOCUMENTS.items():
        shutil.copyfile(source, folder / name)
    (folder / "THIRD-PARTY-NOTICES.txt").write_text(fill("THIRD-PARTY-NOTICES-ttfautohint.txt", record, triple), encoding="utf-8")
    (folder / "README.md").write_text(fill("README-ttfautohint.md", record, triple), encoding="utf-8")
    print(f"staged {folder}")


def record_cmd(args):
    record = load(args.record)
    triple, release = args.triple, record["release"]
    folder = Path(args.stage)
    if folder.name != FOLDER.format(release=release, triple=triple):
        sys.exit(f"{folder.name} is not the folder name the record expects for {triple}")
    gates = record.get("licence_gates", {}).get("forbidden_names", [])
    for rel in walk_files(folder):
        if any(name.lower() in rel.lower() for name in gates):
            sys.exit(f"{rel} matches a forbidden name of the licence gates")
    record["documents"] = {name: sha256_file(folder / name) for name in (*DOCUMENTS, "THIRD-PARTY-NOTICES.txt")}
    record["targets"][triple] = {
        "archive": ARCHIVE.format(release=release, triple=triple),
        "folder": folder.name,
        "programs": [program(triple)],
        "minimum_os": MINIMUM_OS[triple],
        "toolchain": args.toolchain,
        "verification": args.verification,
        "files": file_entries(folder, program(triple)),
    }
    record["targets"] = {t: record["targets"][t] for t in TRIPLES if t in record["targets"]}
    dump(args.record, record)
    print(f"recorded {triple}: {len(record['targets'][triple]['files'])} files")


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
        reproducible_tar(folder, target["folder"], archive)
        check = out / ".verify"
        if check.exists():
            shutil.rmtree(check)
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
    source = out / SOURCE_ASSET.format(release=record["release"])
    with tarfile.open(source, "w:gz") as bundle:
        for part in record["source"]["upstream"]:
            if "sha256" in part:
                name = Path(part["url"]).name
                local = Path(args.sources) / name if args.sources else None
                if not local or not local.is_file():
                    local = out / name
                    urllib.request.urlretrieve(part["url"], local)
                if sha256_file(local) != part["sha256"]:
                    sys.exit(f"{name} does not match its pinned sha256")
                bundle.add(local, arcname=f"upstream/{name}")
            else:
                note = f"{part['name']} {part['version']} is git {part['url']} at commit {part['commit']}\n"
                data = note.encode()
                info = tarfile.TarInfo(f"upstream/{part['key']}-COMMIT.txt")
                info.size = len(data)
                bundle.addfile(info, io.BytesIO(data))
        for extra in ("build/ttfautohint.sh", "records/ttfautohint-licence.json", "SOURCES.md"):
            bundle.add(HERE / extra, arcname=f"formai-binaries/formmark/{extra}")
    shutil.copyfile(args.record, out / APP_RECORD)
    made += [source, out / APP_RECORD]
    sums = "".join(f"{sha256_file(p)}  {p.name}\n" for p in sorted(made, key=lambda p: p.name))
    (out / "SHA256SUMS").write_text(sums, encoding="utf-8")
    tag = TAG.format(release=record["release"])
    notes = fill("RELEASE_NOTES-ttfautohint.md", record)
    (out / "RELEASE_NOTES.md").write_text(notes, encoding="utf-8")
    print(f"wrote SHA256SUMS and RELEASE_NOTES.md; publish with: gh release create {tag} {out}/* -R nodemode-dev/formai-binaries --title \"ttfautohint {record['release']} for FormMark\" --notes-file {out}/RELEASE_NOTES.md")


def app_record(args):
    record = load(args.record)
    if not record["targets"]:
        sys.exit("the record has no targets, so no app record was written")
    flat = {
        "schema": 1,
        "program": record["program"],
        "release": record["release"],
        "licence": record["licence"],
        "url": f"{REPO}/releases/download/{TAG.format(release=record['release'])}/" + "{archive}",
        "targets": {t: {"archive": v["archive"], "folder": v["folder"], "program": v["programs"][0]} for t, v in record["targets"].items()},
        "files": [{"triple": t, "path": f["path"], "sha256": f["sha256"]} for t, v in record["targets"].items() for f in v["files"]],
    }
    dump(args.out, flat)
    print(f"wrote {args.out}: {len(flat['files'])} pinned files over {len(flat['targets'])} triples")


def check(args):
    record = load(args.record)
    problems = []
    if record.get("schema") != 2 or record.get("program") != "ttfautohint":
        problems.append("schema 2 record of ttfautohint expected")
    for part in record["source"]["upstream"]:
        if not (re.fullmatch(r"[0-9a-f]{64}", part.get("sha256") or "") or re.fullmatch(r"[0-9a-f]{40}", part.get("commit") or "")):
            problems.append(f"{part['name']} has no pin")
    for name, path in DOCUMENTS.items():
        if not path.is_file():
            problems.append(f"{name} is missing at {path}")
    for triple in record["targets"]:
        if triple not in TRIPLES:
            problems.append(f"{triple} is not a known triple")
    print("\n".join(problems) if problems else "record and documents are in order")
    return 1 if problems else 0


def main():
    ap = argparse.ArgumentParser(prog="fmbin", description="FormMark's ttfautohint releases: stage, record, pack and the app's record")
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("stage", help="make the archive folder from a built program and the notices")
    p.add_argument("--record", default=str(HERE / "records" / "ttfautohint-licence.json"))
    p.add_argument("--triple", choices=TRIPLES, required=True)
    p.add_argument("--built", required=True, help="the folder that holds the built program")
    p.add_argument("--out", required=True)
    p.set_defaults(fn=stage)
    p = sub.add_parser("record", help="write one triple's files into the record")
    p.add_argument("--record", default=str(HERE / "records" / "ttfautohint-licence.json"))
    p.add_argument("--triple", choices=TRIPLES, required=True)
    p.add_argument("--stage", required=True)
    p.add_argument("--toolchain", default="")
    p.add_argument("--verification", default="")
    p.set_defaults(fn=record_cmd)
    p = sub.add_parser("pack", help="pack every recorded triple, the source asset, SHA256SUMS and the notes")
    p.add_argument("--record", default=str(HERE / "records" / "ttfautohint-licence.json"))
    p.add_argument("--stage-root", required=True)
    p.add_argument("--sources", help="a folder that already holds the pinned upstream archives")
    p.add_argument("--out", required=True)
    p.set_defaults(fn=pack)
    p = sub.add_parser("app-record", help="the flat record FormMark ships and checks downloads against")
    p.add_argument("--record", default=str(HERE / "records" / "ttfautohint-licence.json"))
    p.add_argument("--out", required=True)
    p.set_defaults(fn=app_record)
    p = sub.add_parser("check", help="the record's pins and the notice files are in place")
    p.add_argument("--record", default=str(HERE / "records" / "ttfautohint-licence.json"))
    p.set_defaults(fn=check)
    args = ap.parse_args()
    sys.exit(args.fn(args) or 0)


if __name__ == "__main__":
    main()
