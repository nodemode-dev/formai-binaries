"""Fetches the pinned Android packages of engine.json from Google and lays them out as an SDK folder.

Nothing from Google is kept in git or published here. Every archive is checked against its SHA-256 before it is unpacked.
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
SOURCE = "https://dl.google.com/android/repository/"
CHUNK = 1 << 20


class Stop(Exception):
    """The engine itself cannot go on. It says nothing about the app under test."""


def say(text: str) -> None:
    print(f"== {text}", file=sys.stderr, flush=True)


def config() -> dict:
    return json.loads((HERE / "engine.json").read_text(encoding="utf-8"))


def home() -> Path:
    given = os.environ.get("FORMAI_EMULATION_HOME")
    return Path(given).expanduser().resolve() if given else Path.home() / ".cache" / "formai" / "android-emulation-engine"


def sdk_root() -> Path:
    return home() / "sdk"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        while block := handle.read(CHUNK):
            digest.update(block)
    return digest.hexdigest()


def download(address: str, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    part = target.with_name(target.name + ".part")
    with urllib.request.urlopen(address, timeout=120) as answer, part.open("wb") as out:
        shutil.copyfileobj(answer, out, CHUNK)
    part.replace(target)


def install(name: str, package: dict) -> Path:
    folder = sdk_root() / package["folder"]
    mark = folder / ".formai-package"
    if mark.is_file() and mark.read_text(encoding="utf-8").strip() == package["sha256"]:
        return folder
    archive = home() / "downloads" / package["archive"].rsplit("/", 1)[-1]
    if not archive.is_file() or sha256(archive) != package["sha256"]:
        say(f"downloading {name} {package['version']} ({package['size'] // (1 << 20)} MB)")
        download(SOURCE + package["archive"], archive)
    found = sha256(archive)
    if found != package["sha256"]:
        archive.unlink()
        raise Stop(f"{name}: the archive's SHA-256 is {found}, not {package['sha256']}; nothing was installed")
    shutil.rmtree(folder, ignore_errors=True)
    staging = home() / "unpack"
    shutil.rmtree(staging, ignore_errors=True)
    staging.mkdir(parents=True)
    say(f"unpacking {name}")
    done = subprocess.run(["unzip", "-q", str(archive), "-d", str(staging)], capture_output=True, text=True)
    if done.returncode:
        raise Stop(f"{name}: unzip failed: {done.stderr.strip()[-300:]}")
    top = staging / package["top"]
    if not top.is_dir():
        raise Stop(f"{name}: the archive has no folder {package['top']}")
    folder.parent.mkdir(parents=True, exist_ok=True)
    top.rename(folder)
    shutil.rmtree(staging, ignore_errors=True)
    mark.write_text(package["sha256"] + "\n", encoding="utf-8")
    archive.unlink()
    return folder


def setup(names: list[str]) -> Path:
    packages = config()["packages"]
    for name in names:
        if name not in packages:
            raise Stop(f"engine.json has no package {name}")
        install(name, packages[name])
    (sdk_root() / "platforms").mkdir(parents=True, exist_ok=True)
    return sdk_root()


def tool(name: str) -> Path:
    places = {
        "adb": sdk_root() / "platform-tools" / "adb",
        "emulator": sdk_root() / "emulator" / "emulator",
        "aapt2": sdk_root() / "build-tools" / "35.0.0" / "aapt2",
        "zipalign": sdk_root() / "build-tools" / "35.0.0" / "zipalign",
    }
    return places[name]
