#!/usr/bin/env python3
"""Installs formtranslate, the translation library the Form apps share, from its pinned archive. An app copies this file to
setup/formtranslate.py and formtranslate's record to backend/formtranslate.json.

  python3 setup/formtranslate.py            fetch the pinned archive from formai-binaries' release, verify it, unpack it
  python3 setup/formtranslate.py --check    exit 1 unless the unpacked copy matches the pin

The Python package goes to backend/vendor/formtranslate, so `import formtranslate` works once backend/vendor is on the
path. Git ignores the folder. The runtime it needs to translate (ctranslate2 and sentencepiece) is in the
requirements.txt beside it, which the app installs; everything but machine translation works without it.

backend/formtranslate.json pins the version, the archive's name and its sha256. The archive is fetched from
https://github.com/nodemode-dev/formai-binaries/releases/download/formtranslate-<version>/<archive>, or read from
FORMTRANSLATE_ARCHIVE when that names a local file. Either way its sha256 must match the pin, or nothing is installed.
A copy already unpacked from the pinned archive is left as it is. Standard library only.
"""
import argparse
import hashlib
import io
import json
import os
import re
import shutil
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

sys.dont_write_bytecode = True

REPO = Path(__file__).resolve().parent.parent
RECORD = REPO / "backend" / "formtranslate.json"
DEST = REPO / "backend" / "vendor" / "formtranslate"
BESIDE = ("LICENSE", "NOTICE.md", "requirements.txt")
STAMP = ".formtranslate-sha256"
RELEASE_URL = "https://github.com/nodemode-dev/formai-binaries/releases/download/formtranslate-{version}/{asset}"
MAX_ARCHIVE = 16 * 1024 * 1024


def say(text: str) -> None:
    print(f"[formtranslate] {text}")


def pin() -> dict:
    name = RECORD.relative_to(REPO)
    try:
        record = json.loads(RECORD.read_text(encoding="utf-8"))
    except (OSError, ValueError) as err:
        raise SystemExit(f"[formtranslate] cannot read {name}: {err}")
    version, asset, digest = str(record.get("version") or ""), record.get("asset"), str(record.get("sha256", "")).lower()
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"[formtranslate] {name} has no version like 0.1.0")
    if asset != f"formtranslate-{version}.tar":
        raise SystemExit(f"[formtranslate] {name} names the archive {asset!r}, not formtranslate-{version}.tar")
    if not re.fullmatch(r"[0-9a-f]{64}", digest):
        raise SystemExit(f"[formtranslate] {name} has no sha256")
    return {"version": version, "asset": asset, "sha256": digest}


def installed(record: dict) -> bool:
    stamp = DEST / STAMP
    return stamp.is_file() and stamp.read_text(encoding="utf-8").strip() == record["sha256"]


def fetch(url: str, tries: int = 5) -> bytes:
    for attempt in range(tries):
        try:
            with urllib.request.urlopen(url, timeout=120) as response:
                return response.read(MAX_ARCHIVE + 1)
        except urllib.error.HTTPError as err:
            if err.code == 404:
                raise SystemExit(f"[formtranslate] {url} is not published (404). Until the formtranslate release is tagged, "
                                 "build the archive with formai-binaries/formtranslate/pack.py and set FORMTRANSLATE_ARCHIVE to it.")
            if err.code not in (429, 500, 502, 503, 504) or attempt == tries - 1:
                raise SystemExit(f"[formtranslate] {url}: HTTP {err.code}")
        except urllib.error.URLError as err:
            if attempt == tries - 1:
                raise SystemExit(f"[formtranslate] {url}: {err.reason}")
        time.sleep(5 * (attempt + 1))
    raise SystemExit(f"[formtranslate] could not fetch {url}")


def archive_bytes(record: dict) -> bytes:
    local = os.environ.get("FORMTRANSLATE_ARCHIVE", "").strip()
    if local:
        say(f"reading {local} (FORMTRANSLATE_ARCHIVE)")
        try:
            return Path(local).expanduser().read_bytes()
        except OSError as err:
            raise SystemExit(f"[formtranslate] cannot read FORMTRANSLATE_ARCHIVE: {err}")
    url = RELEASE_URL.format(**record)
    say(f"fetching {url}")
    return fetch(url)


def unpack(data: bytes, record: dict) -> None:
    top = f"formtranslate-{record['version']}"
    work = Path(tempfile.mkdtemp(prefix=".formtranslate-", dir=REPO / "backend"))
    try:
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:") as archive:
            members = archive.getmembers()
            roots = {Path(member.name).parts[0] for member in members if Path(member.name).parts}
            if roots != {top}:
                raise SystemExit(f"[formtranslate] the archive should hold one folder {top}/, it holds {sorted(roots)}")
            if not all(member.isfile() or member.isdir() for member in members):
                raise SystemExit("[formtranslate] the archive holds something that is not a plain file or folder")
            archive.extractall(work, filter="data")
        unpacked = work / top / "formtranslate"
        for name in BESIDE:
            shutil.copyfile(work / top / name, unpacked / name)
        (unpacked / STAMP).write_text(record["sha256"] + "\n", encoding="utf-8")
        DEST.parent.mkdir(parents=True, exist_ok=True)
        if DEST.exists():
            shutil.rmtree(DEST)
        shutil.move(unpacked, DEST)
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description="Install the pinned formtranslate into backend/vendor")
    parser.add_argument("--check", action="store_true", help="exit 1 unless the unpacked copy matches the pin; fetch nothing")
    args = parser.parse_args()
    record = pin()
    if installed(record):
        say(f"formtranslate {record['version']} is installed ({record['sha256'][:12]})")
        return 0
    if args.check:
        say(f"backend/vendor/formtranslate is not formtranslate {record['version']} ({record['sha256'][:12]}); run python3 setup/formtranslate.py")
        return 1
    data = archive_bytes(record)
    digest = hashlib.sha256(data).hexdigest()
    if digest != record["sha256"]:
        say(f"sha256 mismatch: the archive is {digest}, backend/formtranslate.json pins {record['sha256']}; nothing was installed")
        return 1
    unpack(data, record)
    say(f"installed formtranslate {record['version']} into {DEST.relative_to(REPO)} ({digest[:12]})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
