#!/usr/bin/env python3
"""Installs formlink, the way the Form apps hand work to each other, from its pinned archive. An app copies this file to
setup/formlink.py and formlink's record to backend/formlink.json.

  python3 setup/formlink.py            fetch the pinned archive from formai-binaries' release, verify it, unpack it
  python3 setup/formlink.py --check    exit 1 unless the unpacked copies match the pin

The Python package goes to backend/vendor/formlink, so `import formlink` works once backend/vendor is on the path. In an
app with a frontend folder the TypeScript client goes to frontend/vendor/formlink. Git ignores both folders.

backend/formlink.json pins the version, the archive's name and its sha256. The archive is fetched from
https://github.com/nodemode-dev/formai-binaries/releases/download/formlink-<version>/<archive>, or read from
FORMLINK_ARCHIVE when that names a local file. Either way its sha256 must match the pin, or nothing is installed.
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
RECORD = REPO / "backend" / "formlink.json"
STAMP = ".formlink-sha256"
RELEASE_URL = "https://github.com/nodemode-dev/formai-binaries/releases/download/formlink-{version}/{asset}"
MAX_ARCHIVE = 16 * 1024 * 1024


def places() -> dict[str, Path]:
    found = {"python/formlink": REPO / "backend" / "vendor" / "formlink"}
    if (REPO / "frontend").is_dir():
        found["ts"] = REPO / "frontend" / "vendor" / "formlink"
    return found


def say(text: str) -> None:
    print(f"[formlink] {text}")


def pin() -> dict:
    name = RECORD.relative_to(REPO)
    try:
        record = json.loads(RECORD.read_text(encoding="utf-8"))
    except (OSError, ValueError) as err:
        raise SystemExit(f"[formlink] cannot read {name}: {err}")
    version, asset, digest = str(record.get("version") or ""), record.get("asset"), str(record.get("sha256", "")).lower()
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"[formlink] {name} has no version like 0.1.0")
    if asset != f"formlink-{version}.tar":
        raise SystemExit(f"[formlink] {name} names the archive {asset!r}, not formlink-{version}.tar")
    if not re.fullmatch(r"[0-9a-f]{64}", digest):
        raise SystemExit(f"[formlink] {name} has no sha256")
    return {"version": version, "asset": asset, "sha256": digest}


def installed(record: dict, dest: Path) -> bool:
    stamp = dest / STAMP
    return stamp.is_file() and stamp.read_text(encoding="utf-8").strip() == record["sha256"]


def fetch(url: str, tries: int = 5) -> bytes:
    for attempt in range(tries):
        try:
            with urllib.request.urlopen(url, timeout=120) as response:
                return response.read(MAX_ARCHIVE + 1)
        except urllib.error.HTTPError as err:
            if err.code == 404:
                raise SystemExit(f"[formlink] {url} is not published (404). Until the formlink release is tagged, "
                                 "build the archive with formai-binaries/formlink/pack.py and set FORMLINK_ARCHIVE to it.")
            if err.code not in (429, 500, 502, 503, 504) or attempt == tries - 1:
                raise SystemExit(f"[formlink] {url}: HTTP {err.code}")
        except urllib.error.URLError as err:
            if attempt == tries - 1:
                raise SystemExit(f"[formlink] {url}: {err.reason}")
        time.sleep(5 * (attempt + 1))
    raise SystemExit(f"[formlink] could not fetch {url}")


def archive_bytes(record: dict) -> bytes:
    local = os.environ.get("FORMLINK_ARCHIVE", "").strip()
    if local:
        say(f"reading {local} (FORMLINK_ARCHIVE)")
        try:
            return Path(local).expanduser().read_bytes()
        except OSError as err:
            raise SystemExit(f"[formlink] cannot read FORMLINK_ARCHIVE: {err}")
    url = RELEASE_URL.format(**record)
    say(f"fetching {url}")
    return fetch(url)


def unpack(data: bytes, record: dict, wanted: dict[str, Path]) -> None:
    top = f"formlink-{record['version']}"
    work = Path(tempfile.mkdtemp(prefix=".formlink-", dir=REPO / "backend"))
    try:
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:") as archive:
            members = archive.getmembers()
            roots = {Path(member.name).parts[0] for member in members if Path(member.name).parts}
            if roots != {top}:
                raise SystemExit(f"[formlink] the archive should hold one folder {top}/, it holds {sorted(roots)}")
            if not all(member.isfile() or member.isdir() for member in members):
                raise SystemExit("[formlink] the archive holds something that is not a plain file or folder")
            archive.extractall(work, filter="data")
        for source, dest in wanted.items():
            unpacked = work / top / source
            shutil.copyfile(work / top / "LICENSE", unpacked / "LICENSE")
            (unpacked / STAMP).write_text(record["sha256"] + "\n", encoding="utf-8")
            dest.parent.mkdir(parents=True, exist_ok=True)
            if dest.exists():
                shutil.rmtree(dest)
            shutil.move(unpacked, dest)
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description="Install the pinned formlink into backend/vendor and frontend/vendor")
    parser.add_argument("--check", action="store_true", help="exit 1 unless the unpacked copies match the pin; fetch nothing")
    args = parser.parse_args()
    record, wanted = pin(), places()
    if all(installed(record, dest) for dest in wanted.values()):
        say(f"formlink {record['version']} is installed ({record['sha256'][:12]})")
        return 0
    if args.check:
        say(f"the vendor folders do not hold formlink {record['version']} ({record['sha256'][:12]}); run python3 setup/formlink.py")
        return 1
    data = archive_bytes(record)
    digest = hashlib.sha256(data).hexdigest()
    if digest != record["sha256"]:
        say(f"sha256 mismatch: the archive is {digest}, backend/formlink.json pins {record['sha256']}; nothing was installed")
        return 1
    unpack(data, record, wanted)
    say(f"installed formlink {record['version']} into {', '.join(str(d.relative_to(REPO)) for d in wanted.values())} ({digest[:12]})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
