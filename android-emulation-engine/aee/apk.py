"""What an APK says about itself, read without a device: its manifest, its native files, its alignment."""

from __future__ import annotations

import io
import re
import struct
import subprocess
import zipfile
from pathlib import Path

from .sdk import Stop, tool

PAGE = 16384
AARCH64 = 183


def aapt(*args: str) -> str:
    done = subprocess.run([str(tool("aapt2")), *args], capture_output=True, text=True, errors="replace")
    if done.returncode:
        raise Stop(f"aapt2 {args[0]} failed: {done.stderr.strip()[-300:]}")
    return done.stdout


def elf_faults(data: bytes) -> list[str]:
    if data[:4] != b"\x7fELF" or data[4] != 2:
        return ["not a 64-bit ELF file"]
    faults = []
    if struct.unpack_from("<H", data, 18)[0] != AARCH64:
        faults.append("not built for arm64")
    offset, size, count = struct.unpack_from("<Q", data, 32)[0], *struct.unpack_from("<HH", data, 54)
    for index in range(count):
        kind = struct.unpack_from("<I", data, offset + index * size)[0]
        align = struct.unpack_from("<Q", data, offset + index * size + 48)[0]
        if kind == 1 and align % PAGE:
            faults.append(f"a LOAD segment is aligned to {align}, not {PAGE}")
            break
    return faults


def native_files(archive: zipfile.ZipFile, inside: str = ""):
    """Every .so of the APK, those in Chaquopy's nested .imy archives (numpy and the other wheels) included."""
    for entry in archive.infolist():
        if entry.filename.endswith(".so"):
            yield inside + entry.filename, archive.read(entry)
        elif entry.filename.endswith(".imy"):
            with zipfile.ZipFile(io.BytesIO(archive.read(entry))) as nested:
                yield from native_files(nested, f"{inside}{entry.filename}!")


def read(path: Path) -> dict:
    badging = aapt("dump", "badging", str(path))
    head = re.search(r"package: name='([^']+)' versionCode='(\d+)' versionName='([^']*)'", badging)
    if not head:
        raise Stop(f"{path.name} is not an APK aapt2 can read")
    minimum = re.search(r"minSdkVersion:'(\d+)'", badging) or re.search(r"sdkVersion:'(\d+)'", badging)
    target = re.search(r"targetSdkVersion:'(\d+)'", badging)
    tree = aapt("dump", "xmltree", str(path), "--file", "AndroidManifest.xml")
    natives, faults = [], {}
    with zipfile.ZipFile(path) as archive:
        for name, data in native_files(archive):
            natives.append(name)
            found = elf_faults(data)
            if found:
                faults[name] = found
    aligned = subprocess.run([str(tool("zipalign")), "-c", "-P", "16", "4", str(path)], capture_output=True, text=True).returncode == 0
    return {
        "package": head.group(1), "version_code": int(head.group(2)), "version": head.group(3),
        "min_sdk": int(minimum.group(1)) if minimum else 0, "target_sdk": int(target.group(1)) if target else 0,
        "abis": sorted({n.split("/")[1] for n in natives if n.startswith("lib/")}),
        "permissions": sorted(set(re.findall(r"uses-permission: name='([^']+)'", badging))),
        "schemes": sorted(set(re.findall(r"android:scheme\(0x[0-9a-f]+\)=\"([^\"]+)\"", tree))),
        "backup": not re.search(r"allowBackup\(0x[0-9a-f]+\)=false", tree),
        "debuggable": bool(re.search(r"debuggable\(0x[0-9a-f]+\)=true", tree)),
        "natives": len(natives), "native_faults": faults, "zip_aligned_16k": aligned,
    }
