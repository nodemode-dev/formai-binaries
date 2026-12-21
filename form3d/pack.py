#!/usr/bin/env python3
"""Pack form3d, the Form apps' shared 3D Rust engine, into its release archive.

    python3 form3d/pack.py [--out DIR] [--ref REF] [--check]

The files come from git, from REF (HEAD by default), never from the working
tree, so the same commit always gives the same archive: entries sorted, every
time 0, owner and group 0 with no names, files 0644 and folders 0755. The
archive is an uncompressed tar, because gzip's bytes depend on the zlib that
writes them and the record must match the archive CI publishes. It is
form3d-<version>.tar with one top folder form3d-<version>/ holding Cargo.toml,
Cargo.lock, rust-toolchain.toml, README.md, CLAUDE.md, LICENSE, NOTICE.md,
THIRD-PARTY-NOTICES.txt and the folder crates. The version is
[workspace.metadata.form3d] version in Cargo.toml; the crates keep the
version FormRig gave them.

Before packing, the tree must hold no build script and no C or C++ file,
every crate must be a member of the workspace, every path dependency, #[path]
and include_bytes!/include_str! must stay inside the archive, every registry
dependency must be one the record names, and every package in Cargo.lock must
have a licence row here; otherwise nothing is packed.

It writes the archive, SHA256SUMS, RELEASE_NOTES.md and a copy of the record
to DIR (form3d/dist by default, which git ignores), and writes the record
records/form3d-<version>.json here: the version, the asset, its SHA-256, the
file count, the crates, the bundled data, the locked dependencies, the source
commit and the licence. With --check it writes nothing here and fails when the
record's version, asset, SHA-256 or file count differ from a fresh pack.
Standard library only (Python 3.11 or later, for tomllib).
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import posixpath
import re
import subprocess
import sys
import tarfile
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
FOLDER = "form3d"
TOP_FILES = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "README.md", "CLAUDE.md", "LICENSE", "NOTICE.md", "THIRD-PARTY-NOTICES.txt")
TOP_FOLDERS = ("crates",)
REQUIRED = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "LICENSE", "NOTICE.md", "THIRD-PARTY-NOTICES.txt")
REGISTRY = ("glam", "serde", "serde_json", "wgpu")
LOCKED = {
    "allocator-api2": "MIT OR Apache-2.0",
    "android_system_properties": "MIT OR Apache-2.0",
    "arrayvec": "MIT OR Apache-2.0",
    "ash": "MIT OR Apache-2.0",
    "autocfg": "Apache-2.0 OR MIT",
    "bit-set": "Apache-2.0 OR MIT",
    "bit-vec": "Apache-2.0 OR MIT",
    "bitflags": "MIT OR Apache-2.0",
    "block2": "MIT",
    "bumpalo": "MIT OR Apache-2.0",
    "bytemuck": "Zlib OR Apache-2.0 OR MIT",
    "bytemuck_derive": "Zlib OR Apache-2.0 OR MIT",
    "cfg-if": "MIT OR Apache-2.0",
    "cfg_aliases": "MIT",
    "codespan-reporting": "Apache-2.0",
    "crunchy": "MIT",
    "dispatch2": "Zlib OR Apache-2.0 OR MIT",
    "dlib": "MIT",
    "document-features": "MIT OR Apache-2.0",
    "equivalent": "Apache-2.0 OR MIT",
    "foldhash": "Zlib",
    "futures-core": "MIT OR Apache-2.0",
    "futures-task": "MIT OR Apache-2.0",
    "futures-util": "MIT OR Apache-2.0",
    "gl_generator": "Apache-2.0",
    "glam": "MIT OR Apache-2.0",
    "glow": "MIT OR Apache-2.0 OR Zlib",
    "glutin_wgl_sys": "Apache-2.0",
    "gpu-allocator": "MIT OR Apache-2.0",
    "half": "MIT OR Apache-2.0",
    "hashbrown": "MIT OR Apache-2.0",
    "indexmap": "Apache-2.0 OR MIT",
    "itoa": "MIT OR Apache-2.0",
    "jni-sys": "MIT OR Apache-2.0",
    "jni-sys-macros": "MIT OR Apache-2.0",
    "js-sys": "MIT OR Apache-2.0",
    "khronos-egl": "MIT OR Apache-2.0",
    "khronos_api": "Apache-2.0",
    "libc": "MIT OR Apache-2.0",
    "libloading": "ISC",
    "libm": "MIT",
    "litrs": "MIT OR Apache-2.0",
    "lock_api": "MIT OR Apache-2.0",
    "log": "MIT OR Apache-2.0",
    "memchr": "Unlicense OR MIT",
    "naga": "MIT OR Apache-2.0",
    "naga-types": "MIT OR Apache-2.0",
    "ndk-sys": "MIT OR Apache-2.0",
    "num-traits": "MIT OR Apache-2.0",
    "objc2": "MIT",
    "objc2-core-foundation": "Zlib OR Apache-2.0 OR MIT",
    "objc2-core-graphics": "Zlib OR Apache-2.0 OR MIT",
    "objc2-encode": "MIT",
    "objc2-foundation": "MIT",
    "objc2-io-surface": "Zlib OR Apache-2.0 OR MIT",
    "objc2-metal": "Zlib OR Apache-2.0 OR MIT",
    "objc2-quartz-core": "Zlib OR Apache-2.0 OR MIT",
    "once_cell": "MIT OR Apache-2.0",
    "ordered-float": "MIT",
    "parking_lot": "MIT OR Apache-2.0",
    "parking_lot_core": "MIT OR Apache-2.0",
    "pin-project-lite": "Apache-2.0 OR MIT",
    "pkg-config": "MIT OR Apache-2.0",
    "portable-atomic": "Apache-2.0 OR MIT",
    "portable-atomic-util": "Apache-2.0 OR MIT",
    "presser": "MIT OR Apache-2.0",
    "proc-macro2": "MIT OR Apache-2.0",
    "profiling": "MIT OR Apache-2.0",
    "quote": "MIT OR Apache-2.0",
    "range-alloc": "MIT OR Apache-2.0",
    "raw-window-handle": "MIT OR Apache-2.0 OR Zlib",
    "raw-window-metal": "MIT OR Apache-2.0",
    "redox_syscall": "MIT",
    "renderdoc-sys": "MIT OR Apache-2.0",
    "rustc-hash": "Apache-2.0 OR MIT",
    "rustversion": "MIT OR Apache-2.0",
    "scopeguard": "MIT OR Apache-2.0",
    "serde": "MIT OR Apache-2.0",
    "serde_core": "MIT OR Apache-2.0",
    "serde_derive": "MIT OR Apache-2.0",
    "serde_json": "MIT OR Apache-2.0",
    "slab": "MIT",
    "slotmap": "Zlib",
    "smallvec": "MIT OR Apache-2.0",
    "spirv": "Apache-2.0",
    "static_assertions": "MIT OR Apache-2.0",
    "syn": "MIT OR Apache-2.0",
    "thiserror": "MIT OR Apache-2.0",
    "thiserror-impl": "MIT OR Apache-2.0",
    "tokio": "MIT",
    "unicode-ident": "(MIT OR Apache-2.0) AND Unicode-3.0",
    "unicode-width": "MIT OR Apache-2.0",
    "version_check": "MIT OR Apache-2.0",
    "wasm-bindgen": "MIT OR Apache-2.0",
    "wasm-bindgen-futures": "MIT OR Apache-2.0",
    "wasm-bindgen-macro": "MIT OR Apache-2.0",
    "wasm-bindgen-macro-support": "MIT OR Apache-2.0",
    "wasm-bindgen-shared": "MIT OR Apache-2.0",
    "wayland-sys": "MIT",
    "web-sys": "MIT OR Apache-2.0",
    "wgpu": "MIT OR Apache-2.0",
    "wgpu-core": "MIT OR Apache-2.0",
    "wgpu-core-deps-apple": "MIT OR Apache-2.0",
    "wgpu-core-deps-emscripten": "MIT OR Apache-2.0",
    "wgpu-core-deps-windows-linux-android": "MIT OR Apache-2.0",
    "wgpu-hal": "MIT OR Apache-2.0",
    "wgpu-naga-bridge": "MIT OR Apache-2.0",
    "wgpu-types": "MIT OR Apache-2.0",
    "windows": "MIT OR Apache-2.0",
    "windows-collections": "MIT OR Apache-2.0",
    "windows-core": "MIT OR Apache-2.0",
    "windows-future": "MIT OR Apache-2.0",
    "windows-implement": "MIT OR Apache-2.0",
    "windows-interface": "MIT OR Apache-2.0",
    "windows-link": "MIT OR Apache-2.0",
    "windows-numerics": "MIT OR Apache-2.0",
    "windows-result": "MIT OR Apache-2.0",
    "windows-strings": "MIT OR Apache-2.0",
    "windows-threading": "MIT OR Apache-2.0",
    "xml-rs": "MIT",
    "zerocopy": "BSD-2-Clause OR Apache-2.0 OR MIT",
    "zerocopy-derive": "BSD-2-Clause OR Apache-2.0 OR MIT",
    "zmij": "MIT",
}
DATA = {
    "crates/frg-facefit/assets/ict_face.bin": {
        "licence": "MIT",
        "source": "ICT-FaceKit Light, https://github.com/ICT-VGL/ICT-FaceKit, Copyright (c) 2020 USC Institute for Creative Technologies",
        "notice": "THIRD-PARTY-NOTICES.txt and crates/frg-facefit/assets/CREDITS.md; an app that links frg-facefit carries the notice and change list",
    },
    "crates/frg-pose/data/mhr.json": {
        "licence": "Apache-2.0",
        "source": "Momentum Human Rig v1.2.2 joint limits and twist shares, derived from rig.npz, https://github.com/facebookresearch/MHR, Copyright (c) Meta Platforms, Inc. and affiliates",
        "notice": "THIRD-PARTY-NOTICES.txt and NOTICE.md; an app that links frg-pose carries the notice and change list",
    },
}
NATIVE = re.compile(r"\.(c|h|cc|cpp|cxx|hpp|hh|m|mm|s|S|asm)$")
INCLUDE = re.compile(r"""\binclude_(?:bytes|str)!\s*\(\s*"([^"]+)"\s*\)""")
PATH_ATTR = re.compile(r"""#\[path\s*=\s*"([^"]+)"\s*\]""")
RELEASES = "https://github.com/nodemode-dev/formai-binaries/releases/download"
CHECKED = ("version", "asset", "sha256", "files")


def git(*args: str) -> bytes:
    return subprocess.run(["git", "-C", str(REPO), *args], check=True, capture_output=True).stdout


def packed(path: str) -> bool:
    inner = path[len(FOLDER) + 1:]
    if posixpath.basename(inner) == "HASHOUT_LOG.md":
        return False
    return inner in TOP_FILES or inner.split("/", 1)[0] in TOP_FOLDERS and "/" in inner


def tree(ref: str) -> dict[str, bytes]:
    listing = git("ls-tree", "-r", "-z", "--full-tree", ref, "--", FOLDER + "/").split(b"\0")
    files: dict[str, bytes] = {}
    for line in filter(None, listing):
        meta, path = line.decode("utf-8").split("\t", 1)
        mode, kind, blob = meta.split()
        if kind != "blob" or not packed(path):
            continue
        if mode not in ("100644", "100755"):
            raise SystemExit(f"{path}: mode {mode} is not a plain file")
        files[path[len(FOLDER) + 1:]] = git("cat-file", "blob", blob)
    missing = [name for name in REQUIRED if name not in files]
    if missing:
        raise SystemExit(f"not committed at {ref}: {', '.join(missing)}")
    return files


def crates(files: dict[str, bytes]) -> dict[str, dict]:
    found = {}
    for name in sorted(files):
        parts = name.split("/")
        if len(parts) == 3 and parts[0] == "crates" and parts[2] == "Cargo.toml":
            found[parts[1]] = tomllib.loads(files[name].decode("utf-8"))
    return found


def problems(files: dict[str, bytes], workspace: dict, members: dict[str, dict]) -> list[str]:
    names = set(files)
    found = []
    for name in sorted(names):
        if NATIVE.search(name):
            found.append(f"{name}: C, C++ or assembly source")
        if posixpath.basename(name) == "build.rs" and name.count("/") == 2:
            found.append(f"{name}: a build script")
    if workspace.get("workspace", {}).get("members") != ["crates/*"]:
        found.append("Cargo.toml: members must be [\"crates/*\"]")
    table = workspace.get("workspace", {}).get("dependencies", {})
    for dep, spec in sorted(table.items()):
        if isinstance(spec, dict) and "path" in spec:
            target = posixpath.normpath(spec["path"])
            if target.startswith("..") or f"{target}/Cargo.toml" not in names:
                found.append(f"Cargo.toml: {dep} points at {spec['path']}, which is not in the archive")
            elif posixpath.basename(target) != dep:
                found.append(f"Cargo.toml: {dep} points at {spec['path']}")
        elif dep not in REGISTRY:
            found.append(f"Cargo.toml: {dep} is not a dependency the record names")
    for crate, manifest in members.items():
        if manifest.get("package", {}).get("name") != crate:
            found.append(f"crates/{crate}: the package name is not the folder name")
        if "build" in manifest.get("package", {}):
            found.append(f"crates/{crate}: a build script")
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            for dep, spec in manifest.get(section, {}).items():
                if not (isinstance(spec, dict) and spec.get("workspace") is True):
                    found.append(f"crates/{crate}: {section} {dep} does not come from the workspace table")
                elif dep not in table:
                    found.append(f"crates/{crate}: {dep} is not in the workspace table")
    for name, data in sorted(files.items()):
        if not name.endswith(".rs"):
            continue
        text = data.decode("utf-8")
        for pattern, what in ((INCLUDE, "includes"), (PATH_ATTR, "takes the module")):
            for match in pattern.finditer(text):
                target = posixpath.normpath(posixpath.join(posixpath.dirname(name), match.group(1)))
                if target.startswith("..") or target not in names:
                    found.append(f"{name}: {what} {match.group(1)}, which is not in the archive")
    return found


def locked(files: dict[str, bytes], members: dict[str, dict]) -> tuple[dict, list[str]]:
    lock = tomllib.loads(files["Cargo.lock"].decode("utf-8"))
    deps, found = {}, []
    for package in lock.get("package", []):
        name, version = package["name"], package["version"]
        if name in members:
            if "source" in package:
                found.append(f"Cargo.lock: {name} comes from {package['source']}, not from crates/")
            continue
        if package.get("source") != "registry+https://github.com/rust-lang/crates.io-index":
            found.append(f"Cargo.lock: {name} {version} is not from crates.io")
        if name not in LOCKED:
            found.append(f"Cargo.lock: {name} {version} has no licence row in pack.py and no NOTICE row")
            continue
        deps[name if name not in deps else f"{name} {version}"] = {"version": version, "licence": LOCKED[name], "inside": False}
    missing = sorted(set(members) - {p["name"] for p in lock.get("package", [])})
    if missing:
        found.append(f"Cargo.lock: no entry for {', '.join(missing)}; run cargo in form3d/")
    return deps, found


def crate_version(manifest: dict, workspace: dict) -> str:
    version = manifest["package"].get("version")
    if isinstance(version, str):
        return version
    return workspace["workspace"]["package"]["version"]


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


def recheck(archive: bytes, files: dict[str, bytes], top: str) -> list[str]:
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:") as bundle:
        found = {}
        for info in bundle.getmembers():
            if not (info.name == top or info.name.startswith(top + "/")):
                return [f"{info.name} is outside {top}/"]
            if info.isfile():
                handle = bundle.extractfile(info)
                found[info.name[len(top) + 1:]] = handle.read() if handle else b""
    return [] if found == files else ["the archive does not hold exactly the packed files"]


def source_commit(ref: str) -> str:
    paths = [f"{FOLDER}/{name}" for name in TOP_FILES] + [f"{FOLDER}/{name}/" for name in TOP_FOLDERS]
    return git("log", "-1", "--format=%H", ref, "--", *paths).decode().strip()


def notes(version: str, asset: str, sha: str, names: list[str]) -> str:
    return "\n".join([
        f"# form3d {version} for the Form apps",
        "",
        "The 3D Rust engine crates the Form apps share, as source: " + ", ".join(f"`{n}`" for n in names) + ".",
        "Apache-2.0. The face template inside `frg-facefit` is derived from ICT-FaceKit Light (MIT); its notice and",
        "change list are in `THIRD-PARTY-NOTICES.txt`. The crates.io dependencies are downloaded by cargo and are not inside.",
        "",
        f"An app downloads `{RELEASES}/form3d-{version}/{asset}`,",
        f"checks its SHA-256 against the record it carries (`{sha}`), unpacks the folder",
        f"`form3d-{version}/` to `vendor/form3d-{version}/` and uses the crates through Cargo path dependencies;",
        "if the hash differs, nothing is installed.",
        "",
        "Verify with `sha256sum -c SHA256SUMS` (on macOS, `shasum -a 256 -c SHA256SUMS`).",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "dist")
    parser.add_argument("--ref", default="HEAD")
    parser.add_argument("--check", action="store_true", help="compare a fresh pack with the committed record and write nothing")
    args = parser.parse_args()
    files = tree(args.ref)
    workspace = tomllib.loads(files["Cargo.toml"].decode("utf-8"))
    version = workspace.get("workspace", {}).get("metadata", {}).get("form3d", {}).get("version", "")
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"Cargo.toml [workspace.metadata.form3d] version {version!r} is not x.y.z")
    members = crates(files)
    found = problems(files, workspace, members)
    deps, more = locked(files, members)
    found += more
    found += [f"{name}: bundled data with no record row" for name in sorted(files) if "/assets/" in name and name.endswith(".bin") and name not in DATA]
    found += [f"{name}: recorded data that is not committed" for name in DATA if name not in files]
    if found:
        raise SystemExit("form3d cannot be packed:\n  " + "\n  ".join(found))
    top = f"form3d-{version}"
    asset = f"{top}.tar"
    archive = build(files, top)
    found = recheck(archive, files, top)
    if found:
        raise SystemExit("; ".join(found))
    sha = hashlib.sha256(archive).hexdigest()
    toolchain = tomllib.loads(files["rust-toolchain.toml"].decode("utf-8"))["toolchain"]["channel"]
    names = sorted(members)
    record = {
        "schema": 1,
        "library": "form3d",
        "version": version,
        "tag": top,
        "asset": asset,
        "url": f"{RELEASES}/{top}/{asset}",
        "sha256": sha,
        "bytes": len(archive),
        "files": len(files),
        "crates": {name: crate_version(members[name], workspace) for name in names},
        "toolchain": toolchain,
        "source": {
            "repository": "nodemode-dev/formai-binaries",
            "path": FOLDER,
            "commit": source_commit(args.ref),
            "note": "the commit that last changed a packed file when the record was written; a commit signed on merge gets a new hash, the sha256 is what binds the archive",
            "origin": workspace["workspace"]["metadata"]["form3d"].get("origin", ""),
        },
        "licence": "Apache-2.0",
        "documents": {name: hashlib.sha256(files[name]).hexdigest() for name in ("LICENSE", "NOTICE.md", "THIRD-PARTY-NOTICES.txt")},
        "data": {name: {"sha256": hashlib.sha256(files[name]).hexdigest(), "bytes": len(files[name]), **row} for name, row in DATA.items()},
        "dependencies": deps,
    }
    path = HERE / "records" / f"{top}.json"
    if args.check:
        if not path.is_file():
            print(f"  no record {path.relative_to(REPO)}; pack.py writes it")
            return 1
        committed = json.loads(path.read_text(encoding="utf-8"))
        wrong = [key for key in CHECKED if committed.get(key) != record[key]]
        for key in wrong:
            print(f"  {key}: record {committed.get(key)}, fresh pack {record[key]}")
        if not wrong:
            print(f"  {asset} {sha} matches {path.relative_to(REPO)}")
        return 1 if wrong else 0
    text = json.dumps(record, indent=2, ensure_ascii=False) + "\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / asset).write_bytes(archive)
    (args.out / path.name).write_text(text, encoding="utf-8")
    (args.out / "RELEASE_NOTES.md").write_text(notes(version, asset, sha, names), encoding="utf-8")
    made = sorted(p for p in (args.out / asset, args.out / path.name))
    (args.out / "SHA256SUMS").write_text("".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in made), encoding="utf-8")
    print(f"  packed {asset}: {len(files)} files from {args.ref}, sha256 {sha}")
    print(f"  wrote {asset}, {path.name}, SHA256SUMS and RELEASE_NOTES.md to {args.out}, and {path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
