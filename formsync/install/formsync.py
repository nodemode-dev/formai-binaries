#!/usr/bin/env python3
"""Installs formsync, the library that lines recordings up by their sound, shared by the form apps, into
backend/vendor/formsync, where the engine imports it.

  python3 setup/formsync.py            fetch the pinned archive from formai-binaries' release, verify it, unpack it
  python3 setup/formsync.py --check    exit 1 unless the unpacked copy matches the pin

backend/formsync.json pins the version, the archive's name and its sha256. The archive is fetched from
https://github.com/nodemode-dev/formai-binaries/releases/download/formsync-<version>/<archive>, or read from
FORMSYNC_ARCHIVE when that names a local file. Either way its sha256 must match the pin, or nothing is installed.
A copy already unpacked from the pinned archive is left as it is.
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
RECORD = REPO / "backend" / "formsync.json"
VENDOR = REPO / "backend" / "vendor"
DEST = VENDOR / "formsync"
STAMP = ".formsync-sha256"
RELEASE_URL = "https://github.com/nodemode-dev/formai-binaries/releases/download/formsync-{version}/{asset}"


def say(text: str) -> None:
    print(f"[formsync] {text}")


def pin() -> dict:
    try:
        record = json.loads(RECORD.read_text(encoding="utf-8"))
    except (OSError, ValueError) as err:
        raise SystemExit(f"[formsync] cannot read {RECORD.relative_to(REPO)}: {err}")
    version, asset, digest = record.get("version"), record.get("asset"), str(record.get("sha256", "")).lower()
    if not version or not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"[formsync] {RECORD.relative_to(REPO)} has no version like 0.1.0")
    if asset != f"formsync-{version}.tar":
        raise SystemExit(f"[formsync] {RECORD.relative_to(REPO)} names the archive {asset!r}, not formsync-{version}.tar")
    if not re.fullmatch(r"[0-9a-f]{64}", digest):
        raise SystemExit(f"[formsync] {RECORD.relative_to(REPO)} has no sha256")
    return {"version": version, "asset": asset, "sha256": digest}


def installed(record: dict) -> bool:
    stamp = DEST / STAMP
    return stamp.is_file() and stamp.read_text(encoding="utf-8").strip() == record["sha256"]


def fetch(url: str, tries: int = 5) -> bytes:
    for attempt in range(tries):
        try:
            with urllib.request.urlopen(url, timeout=120) as response:
                return response.read()
        except urllib.error.HTTPError as err:
            if err.code == 404:
                raise SystemExit(f"[formsync] {url} is not published (404). Until the formsync release is tagged, "
                                 "build the archive with formai-binaries/formsync/pack.py and set FORMSYNC_ARCHIVE to it.")
            if err.code not in (429, 500, 502, 503, 504) or attempt == tries - 1:
                raise SystemExit(f"[formsync] {url}: HTTP {err.code}")
        except urllib.error.URLError as err:
            if attempt == tries - 1:
                raise SystemExit(f"[formsync] {url}: {err.reason}")
        time.sleep(5 * (attempt + 1))
    raise SystemExit(f"[formsync] could not fetch {url}")


def archive_bytes(record: dict) -> bytes:
    local = os.environ.get("FORMSYNC_ARCHIVE", "").strip()
    if local:
        say(f"reading {local} (FORMSYNC_ARCHIVE)")
        try:
            return Path(local).expanduser().read_bytes()
        except OSError as err:
            raise SystemExit(f"[formsync] cannot read FORMSYNC_ARCHIVE: {err}")
    url = RELEASE_URL.format(**record)
    say(f"fetching {url}")
    return fetch(url)


def unpack(data: bytes, record: dict) -> None:
    top = f"formsync-{record['version']}"
    VENDOR.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix=".formsync-", dir=VENDOR))
    try:
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:") as archive:
            roots = {Path(member.name).parts[0] for member in archive.getmembers() if Path(member.name).parts}
            if roots != {top}:
                raise SystemExit(f"[formsync] the archive should hold one folder {top}/, it holds {sorted(roots)}")
            archive.extractall(work, filter="data")
        unpacked = work / top
        (unpacked / STAMP).write_text(record["sha256"] + "\n", encoding="utf-8")
        if DEST.exists():
            shutil.rmtree(DEST)
        unpacked.rename(DEST)
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description="Install the pinned formsync library into backend/vendor/formsync")
    parser.add_argument("--check", action="store_true", help="exit 1 unless the unpacked copy matches the pin; fetch nothing")
    args = parser.parse_args()
    record = pin()
    if installed(record):
        say(f"formsync {record['version']} is installed ({record['sha256'][:12]})")
        return 0
    if args.check:
        say(f"backend/vendor/formsync is not formsync {record['version']} ({record['sha256'][:12]}); run python3 setup/formsync.py")
        return 1
    data = archive_bytes(record)
    digest = hashlib.sha256(data).hexdigest()
    if digest != record["sha256"]:
        say(f"sha256 mismatch: the archive is {digest}, backend/formsync.json pins {record['sha256']}; nothing was installed")
        return 1
    unpack(data, record)
    say(f"installed formsync {record['version']} into backend/vendor/formsync ({digest[:12]})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
