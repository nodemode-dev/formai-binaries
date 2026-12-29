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
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
REPO = "https://github.com/nodemode-dev/formai-binaries"
TRIPLES = ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc")
NAME = "formtranslate-worker"
TAG = "formtranslate-worker-{release}"
ARCHIVE = "formtranslate-worker-{release}-{triple}.tar.gz"
FOLDER = "formtranslate-worker-{release}-{triple}"
RECORD = HERE / "records" / "formtranslate-worker-licence.json"
SHIPPED_RECORD = "formtranslate-worker-licence.json"
APP_RECORD = "formtranslate-worker.json"
TEXTS = ("CTRANSLATE2-LICENSE.txt", "ONEDNN-LICENSE.txt", "ONEDNN-THIRD-PARTY-PROGRAMS.txt", "LLVM-OPENMP-LICENSE.txt", "SPDLOG-LICENSE.txt", "SENTENCEPIECE-LICENSE.txt", "GCC-OFFER.txt")
BUILT_TEXTS = ("PYTHON-LICENSE.txt", "NUMPY-LICENSE.txt", "PYYAML-LICENSE.txt")
FROM_SOURCE = ("onednn", "llvm-openmp")
DOCUMENTS = ("LICENSE", "README.md", "THIRD-PARTY-NOTICES.txt")
MINIMUM_OS = {
    "aarch64-apple-darwin": "macOS 14",
    "x86_64-apple-darwin": "macOS 14",
    "x86_64-unknown-linux-gnu": "glibc 2.35",
    "x86_64-pc-windows-msvc": "Windows 10",
}
PLATFORMS = {
    "aarch64-apple-darwin": "macOS on Apple silicon",
    "x86_64-apple-darwin": "macOS on Intel",
    "x86_64-unknown-linux-gnu": "Linux on 64-bit Intel or AMD",
    "x86_64-pc-windows-msvc": "Windows on 64-bit Intel or AMD",
}
EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "315532800"))


def version():
    text = (HERE / "formtranslate" / "version.py").read_text(encoding="utf-8")
    return re.search(r'^VERSION = "(\d+\.\d+\.\d+)"$', text, re.M).group(1)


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
    return NAME + (".exe" if "windows" in triple else "")


def walk_files(root):
    out = []
    for folder, dirs, files in os.walk(root):
        dirs.sort()
        links = [name for name in dirs + files if (Path(folder) / name).is_symlink()]
        if links:
            sys.exit(f"{folder} holds a link, {links[0]}; the archives hold plain files only")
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
                info.mode = 0o755 if arc in (f"{folder}/{NAME}", f"{folder}/{NAME}.exe") else 0o644
                with open(real, "rb") as handle:
                    tar.addfile(info, handle)
    with open(target, "wb") as out:
        with gzip.GzipFile(filename="", mode="wb", fileobj=out, mtime=0, compresslevel=6) as gz:
            gz.write(raw.getvalue())


def fill(template, release, triple="", platforms=""):
    text = (HERE / "templates" / template).read_text(encoding="utf-8")
    return text.replace("{release}", release).replace("{triple}", triple).replace("{program}", program(triple)).replace("{platforms}", platforms)


def plain_copy(built, folder):
    root = Path(built).resolve()
    for path in Path(built).rglob("*"):
        if path.is_symlink() and not path.resolve().is_relative_to(root):
            sys.exit(f"{path} points outside the build")
    second = lambda at, names: [n for n in names if (Path(at) / n).is_symlink() and (Path(at) / n).resolve().parent.name.endswith(".libs")]
    shutil.copytree(built, folder, symlinks=False, ignore=second)


def stage(args):
    triple, release = args.triple, version()
    built = Path(args.built)
    if not (built / "stage" / NAME / program(triple)).is_file():
        sys.exit(f"no built worker at {built / 'stage' / NAME}")
    folder = Path(args.out) / FOLDER.format(release=release, triple=triple)
    if folder.exists():
        shutil.rmtree(folder)
    folder.parent.mkdir(parents=True, exist_ok=True)
    plain_copy(built / "stage" / NAME, folder)
    (folder / "licences").mkdir()
    for name in TEXTS:
        shutil.copyfile(HERE / "licences" / name, folder / "licences" / name)
    for name in BUILT_TEXTS:
        shutil.copyfile(built / "licences" / name, folder / "licences" / name)
    shutil.copyfile(HERE / "LICENSE", folder / "LICENSE")
    (folder / "THIRD-PARTY-NOTICES.txt").write_text(fill("THIRD-PARTY-NOTICES-worker.txt", release, triple), encoding="utf-8", newline="\n")
    (folder / "README.md").write_text(fill("README-worker.md", release, triple), encoding="utf-8", newline="\n")
    print(f"staged {folder}")


def record_cmd(args):
    record = load(args.record)
    triple, release = args.triple, version()
    if record["release"] != release:
        record["release"], record["targets"], record["documents"] = release, {}, {}
    folder = Path(args.stage)
    if folder.name != FOLDER.format(release=release, triple=triple):
        sys.exit(f"{folder.name} is not the folder name the record expects for {triple}")
    gates = record.get("licence_gates", {}).get("forbidden_names", [])
    for rel in walk_files(folder):
        if any(name.lower() in rel.lower() for name in gates):
            sys.exit(f"{rel} matches a forbidden name of the licence gates")
    record["documents"] = {f"licences/{name}": sha256_file(HERE / "licences" / name) for name in TEXTS}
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
    if record["release"] != version():
        sys.exit(f"the record is of {record['release']}, the source is {version()}")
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
    shutil.copyfile(args.record, out / SHIPPED_RECORD)
    dump(out / APP_RECORD, flat(record, {p.name: p for p in made}))
    made += [out / SHIPPED_RECORD, out / APP_RECORD]
    sums = "".join(f"{sha256_file(p)}  {p.name}\n" for p in sorted(made, key=lambda p: p.name))
    (out / "SHA256SUMS").write_text(sums, encoding="utf-8")
    tag = TAG.format(release=record["release"])
    notes = fill("RELEASE_NOTES-worker.md", record["release"], platforms=", ".join(PLATFORMS[t] for t in record["targets"]))
    (out / "RELEASE_NOTES.md").write_text(notes, encoding="utf-8")
    print(f"wrote SHA256SUMS and RELEASE_NOTES.md; publish with: gh release create {tag} {out}/* -R nodemode-dev/formai-binaries --title \"formtranslate worker {record['release']} for the Form apps\" --notes-file {out}/RELEASE_NOTES.md")


def flat(record, archives):
    return {
        "schema": 1,
        "program": record["program"],
        "release": record["release"],
        "licence": record["licence"],
        "url": f"{REPO}/releases/download/{TAG.format(release=record['release'])}/" + "{archive}",
        "targets": {
            t: {"archive": v["archive"], "sha256": sha256_file(archives[v["archive"]]), "bytes": archives[v["archive"]].stat().st_size, "folder": v["folder"], "program": v["programs"][0]}
            for t, v in record["targets"].items()
        },
        "files": [{"triple": t, "path": f["path"], "sha256": f["sha256"]} for t, v in record["targets"].items() for f in v["files"]],
    }


def check(args):
    record = load(args.record)
    problems = []
    if record.get("schema") != 2 or record.get("program") != NAME:
        problems.append(f"schema 2 record of {NAME} expected")
    if record.get("release") != version():
        problems.append(f"the record is of {record.get('release')}, the source is {version()}")
    pins = (HERE / "requirements.txt").read_text(encoding="utf-8") + (HERE / "requirements-build.txt").read_text(encoding="utf-8")
    engine = (HERE / "build" / "engine.sh").read_text(encoding="utf-8")
    for part in record["source"]["upstream"]:
        if part["key"] not in ("python", *FROM_SOURCE) and f"{part['key']}=={part['version']}" not in pins:
            problems.append(f"{part['name']} {part['version']} is not what the requirements pin")
        if part["key"] in ("ctranslate2", *FROM_SOURCE) and (part["version"] not in engine or part.get("commit", part.get("sha256", "no pin")) not in engine):
            problems.append(f"{part['name']} {part['version']} is not what build/engine.sh pins")
    problems += [f"{name} is missing" for name in TEXTS if not (HERE / "licences" / name).is_file()]
    problems += [f"{triple} is not a known triple" for triple in record["targets"] if triple not in TRIPLES]
    print("\n".join(problems) if problems else "record and documents are in order")
    return 1 if problems else 0


def main():
    ap = argparse.ArgumentParser(prog="ftworker", description="formtranslate's worker releases: stage, record, pack and check")
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("stage", help="make the archive folder from a built program and the notices")
    p.add_argument("--triple", choices=TRIPLES, required=True)
    p.add_argument("--built", required=True, help="the build folder worker.sh made for this triple")
    p.add_argument("--out", required=True)
    p.set_defaults(fn=stage)
    p = sub.add_parser("record", help="write one triple's files into the record")
    p.add_argument("--record", default=str(RECORD))
    p.add_argument("--triple", choices=TRIPLES, required=True)
    p.add_argument("--stage", required=True)
    p.add_argument("--toolchain", default="")
    p.add_argument("--verification", default="")
    p.set_defaults(fn=record_cmd)
    p = sub.add_parser("pack", help="pack every recorded triple, the records, SHA256SUMS and the notes")
    p.add_argument("--record", default=str(RECORD))
    p.add_argument("--stage-root", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(fn=pack)
    p = sub.add_parser("check", help="the record, the pins and the notice files agree")
    p.add_argument("--record", default=str(RECORD))
    p.set_defaults(fn=check)
    args = ap.parse_args()
    sys.exit(args.fn(args) or 0)


if __name__ == "__main__":
    main()
