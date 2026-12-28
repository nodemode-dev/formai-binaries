import base64
import hashlib
import json
import math
import os
import platform
import re
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request
import zlib
import xml.etree.ElementTree as ElementTree
from dataclasses import dataclass, field
from pathlib import Path

NAME = "vectorimport"
VARIABLE = "VECTORIMPORT_BIN"
EXTENSIONS = (".cdr", ".cmx")
SVG = "http://www.w3.org/2000/svg"
XLINK = "http://www.w3.org/1999/xlink"
ANSWER_LIMIT = 8 << 20
ARCHIVE_LIMIT = 200 << 20

ELEMENTS = {
    "svg", "g", "defs", "title", "desc", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon",
    "text", "tspan", "linearGradient", "radialGradient", "stop", "pattern", "image", "clipPath", "mask", "marker", "use",
    "filter", "feColorMatrix", "feOffset", "feMerge", "feMergeNode",
}
PICTURE = re.compile(r"data:image/(png|jpeg|gif|bmp|tiff|vnd\.adobe\.photoshop);base64,([A-Za-z0-9+/=\s]*)\Z")
OWN = re.compile(r"#[^\s\"'()<>\\]+\Z")
OWN_URL = re.compile(r"url\(\s*#[^\s\"'()<>\\]+\s*\)")
UNSAFE_VALUE = re.compile(r"url\s*\(|\\|@|expression\s*\(|javascript\s*:|image-set\s*\(|/\*", re.I)
PAGE_NAME = re.compile(r"page-[1-9][0-9]{0,5}\.svg\Z")

MESSAGES = {
    "missing": "The drawing reader is not installed.",
    "not_a_drawing": "This is not a .cdr or .cmx drawing.",
    "unsupported": "This drawing could not be read: its version is not supported, or the file is damaged.",
    "limit": "This drawing is too large or too slow to read.",
    "file": "The drawing, or the folder for its pages, could not be opened.",
    "crash": "The drawing reader stopped before it was done. The file may be damaged.",
    "answer": "The drawing reader gave an answer that cannot be used.",
    "cancelled": "Reading the drawing was cancelled.",
    "install": "The drawing reader could not be installed.",
}
EXITS = {2: "not_a_drawing", 3: "unsupported", 4: "limit", 5: "file"}


class VectorImportError(Exception):
    def __init__(self, kind, message="", detail=""):
        super().__init__(message or MESSAGES[kind])
        self.kind = kind
        self.detail = detail


@dataclass
class Page:
    svg: str
    width: float
    height: float
    unit: str = "in"


@dataclass
class Drawing:
    pages: list
    warnings: list = field(default_factory=list)
    fonts: list = field(default_factory=list)
    format: str = ""
    version: int = 0


def program_name():
    return NAME + (".exe" if os.name == "nt" else "")


def triple():
    machine = platform.machine().lower()
    arch = {"amd64": "x86_64", "x86_64": "x86_64", "arm64": "aarch64", "aarch64": "aarch64"}.get(machine, machine)
    if sys.platform == "darwin":
        return f"{arch}-apple-darwin"
    if os.name == "nt":
        return "x86_64-pc-windows-msvc"
    return f"{arch}-unknown-linux-gnu"


def find(data_dir=None):
    named = os.environ.get(VARIABLE, "").strip()
    if named:
        path = Path(named)
        path = path / program_name() if path.is_dir() else path
        return path if usable(path) else None
    if data_dir is None:
        return None
    root = Path(data_dir) / NAME
    for path in [root / program_name()] + sorted(root.glob(f"{NAME}-*/{program_name()}"), key=release_key, reverse=True):
        if usable(path):
            return path
    return None


def usable(path):
    return path.is_file() and (os.name == "nt" or os.access(path, os.X_OK))


def release_key(path):
    match = re.match(NAME + r"-([0-9]+(?:[.\-][0-9]+)*)", path.parent.name)
    return [int(part) for part in re.findall(r"[0-9]+", match.group(1))] if match else []


def environment():
    kept = ("SYSTEMROOT", "WINDIR", "TEMP", "TMP", "TMPDIR", "PATH")
    return {**{name: os.environ[name] for name in kept if name in os.environ}, "LC_ALL": "C"}


def run(program, source, folder, seconds, pages, memory, cancelled):
    command = [str(program), "--max-seconds", str(seconds), "--max-pages", str(pages), "--max-memory", str(memory), str(source), str(folder / "out")]
    options = {"creationflags": getattr(subprocess, "CREATE_NO_WINDOW", 0)} if os.name == "nt" else {"start_new_session": True}
    with open(folder / "answer", "w+b") as answer:
        try:
            child = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=answer, stderr=subprocess.DEVNULL, cwd=folder, env=environment(), **options)
        except OSError as error:
            raise VectorImportError("crash", "The drawing reader could not be started.", str(error)) from error
        end = time.monotonic() + seconds + 10
        try:
            while True:
                try:
                    code = child.wait(0.1)
                    break
                except subprocess.TimeoutExpired:
                    pass
                if cancelled():
                    raise VectorImportError("cancelled")
                if time.monotonic() > end or os.fstat(answer.fileno()).st_size > ANSWER_LIMIT:
                    raise VectorImportError("limit")
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()
        if os.fstat(answer.fileno()).st_size > ANSWER_LIMIT:
            raise VectorImportError("answer")
        answer.seek(0)
        return code, answer.read()


def parse_answer(code, raw):
    try:
        answer = json.loads(raw.decode("utf-8"))
        if not isinstance(answer, dict):
            raise ValueError("not an object")
    except ValueError as error:
        if code == 0:
            raise VectorImportError("answer", detail=str(error)) from error
        answer = {}
    if code in EXITS:
        text = answer.get("error")
        raise VectorImportError(EXITS[code], text if isinstance(text, str) and len(text) < 500 else "")
    if code != 0:
        raise VectorImportError("crash", detail=f"exit {code}")
    return answer


def texts(value):
    return [str(item)[:500] for item in value[:500] if isinstance(item, str)] if isinstance(value, list) else []


def side(value):
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value) or value <= 0:
        raise VectorImportError("answer", detail="a page has no usable size")
    return float(value)


def read_drawing(source, data_dir=None, program=None, seconds=60, pages=200, memory=1024, cancelled=lambda: False):
    program = Path(program) if program else find(data_dir)
    if program is None or not usable(program):
        raise VectorImportError("missing")
    source = Path(source).resolve()
    if not source.is_file():
        raise VectorImportError("file", "There is no such file.")
    with tempfile.TemporaryDirectory(prefix="vectorimport-", ignore_cleanup_errors=True) as made:
        folder = Path(made).resolve()
        code, raw = run(program.resolve(), source, folder, int(seconds), int(pages), int(memory), cancelled)
        answer = parse_answer(code, raw)
        listed = answer.get("pages")
        if not isinstance(listed, list) or not listed or len(listed) > int(pages):
            raise VectorImportError("answer", detail="no pages")
        out = []
        for item in listed:
            name = item.get("file") if isinstance(item, dict) else None
            path = folder / "out" / name if isinstance(name, str) and PAGE_NAME.match(name) else None
            if path is None or path.is_symlink() or not path.is_file():
                raise VectorImportError("answer", detail="a page file is missing")
            if cancelled():
                raise VectorImportError("cancelled")
            out.append(Page(clean_svg(path.read_bytes()), side(item.get("width")), side(item.get("height")), "in"))
        version = answer.get("version")
        return Drawing(out, texts(answer.get("warnings")), texts(answer.get("fonts")), str(answer.get("format", ""))[:8], version if isinstance(version, int) else 0)


def split(tag):
    return tag[1:].split("}", 1) if tag.startswith("{") else ("", tag)


def clean_style(text):
    kept = []
    for part in text.split(";"):
        name, colon, value = part.partition(":")
        if colon and re.fullmatch(r"\s*[a-zA-Z-]+\s*", name) and not UNSAFE_VALUE.search(OWN_URL.sub("", value)):
            kept.append(f"{name.strip()}: {value.strip()}")
    return "; ".join(kept)


def clean_reference(value):
    value = value.strip()
    if OWN.match(value):
        return value
    match = PICTURE.match(value)
    if not match:
        return None
    data = "".join(match.group(2).split())
    try:
        raw = base64.b64decode(data, validate=True)
    except ValueError:
        return None
    picture = png(raw) if match.group(1) == "bmp" else None
    if picture:
        return "data:image/png;base64," + base64.b64encode(picture).decode("ascii")
    return f"data:image/{match.group(1)};base64,{data}"


def png(bitmap):
    if len(bitmap) < 54 or bitmap[:2] != b"BM":
        return None
    offset, header, width, height, planes, depth, packing = struct.unpack_from("<IIiiHHI", bitmap, 10)
    rows = abs(height)
    if header != 40 or depth != 32 or packing or width <= 0 or not rows or offset < 54 or len(bitmap) - offset < width * rows * 4:
        return None
    pixels = bytearray(bitmap[offset:offset + width * rows * 4])
    pixels[0::4], pixels[2::4] = pixels[2::4], pixels[0::4]
    if not any(pixels[3::4]):
        pixels[3::4] = b"\xff" * (width * rows)
    stride = width * 4
    order = range(rows - 1, -1, -1) if height > 0 else range(rows)
    lines = b"".join(b"\0" + pixels[row * stride:(row + 1) * stride] for row in order)
    out = b"\x89PNG\r\n\x1a\n"
    for name, data in ((b"IHDR", struct.pack(">IIBBBBB", width, rows, 8, 6, 0, 0, 0)), (b"IDAT", zlib.compress(lines, 6)), (b"IEND", b"")):
        out += struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    return out


def clean_svg(data):
    if isinstance(data, str):
        data = data.encode("utf-8")
    if b"\0" in data or re.search(rb"<!(DOCTYPE|ENTITY)", data, re.I):
        raise VectorImportError("answer", detail="the page is not plain SVG")
    try:
        root = ElementTree.fromstring(data)
    except ElementTree.ParseError as error:
        raise VectorImportError("answer", detail=str(error)) from error
    if split(root.tag) != [SVG, "svg"]:
        raise VectorImportError("answer", detail="the page is not SVG")
    waiting = [root]
    while waiting:
        element = waiting.pop()
        for name in list(element.attrib):
            space, plain = split(name)
            value = element.attrib[name]
            if plain == "href" and space in ("", XLINK):
                value = clean_reference(value) if split(element.tag)[1] != "use" or OWN.match(value.strip()) else None
            elif space:
                value = value if name == "{http://www.w3.org/XML/1998/namespace}space" else None
            elif plain.lower().startswith("on"):
                value = None
            elif plain == "style":
                value = clean_style(value) or None
            elif UNSAFE_VALUE.search(OWN_URL.sub("", value)) and plain not in ("id", "font-family"):
                value = None
            if value is None:
                del element.attrib[name]
            else:
                element.attrib[name] = value
        children = list(element)
        for child in children:
            if isinstance(child.tag, str) and split(child.tag)[0] == SVG and split(child.tag)[1] in ELEMENTS:
                waiting.append(child)
            else:
                element.remove(child)
    return plain_text(root)


def plain_text(root):
    ElementTree.register_namespace("", SVG)
    ElementTree.register_namespace("xlink", XLINK)
    return ElementTree.tostring(root, encoding="unicode")


def install(record, data_dir, archive=None, progress=lambda done, total: None, cancelled=lambda: False):
    if not isinstance(record, dict):
        record = json.loads(Path(record).read_text(encoding="utf-8"))
    here = triple()
    target = record.get("targets", {}).get(here)
    expected = {item["path"]: item["sha256"] for item in record.get("files", []) if item["triple"] == here}
    if not target or not expected:
        raise VectorImportError("missing", "There is no drawing reader for this computer.")
    root = Path(data_dir) / NAME
    root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".install-", dir=root, ignore_cleanup_errors=True) as made:
        work = Path(made)
        try:
            if archive is None:
                archive = work / "archive.tar.gz"
                download(record["url"].replace("{archive}", target["archive"]), archive, progress, cancelled)
            unpack(archive, target["folder"], expected, work / "files")
        except (OSError, tarfile.TarError, EOFError) as error:
            raise VectorImportError("install", detail=str(error)) from error
        final = root / target["folder"]
        if final.exists():
            shutil.rmtree(final)
        os.replace(work / "files", final)
    return final / target["program"]


def download(url, target, progress, cancelled):
    if not url.startswith("https://"):
        raise VectorImportError("install", detail="the record names no https address")
    with urllib.request.urlopen(url, timeout=60) as answer, open(target, "wb") as out:
        total = int(answer.headers.get("Content-Length") or 0)
        done = 0
        while chunk := answer.read(1 << 18):
            done += len(chunk)
            if cancelled():
                raise VectorImportError("cancelled")
            if done > ARCHIVE_LIMIT:
                raise VectorImportError("install", detail="the archive is too large")
            out.write(chunk)
            progress(done, total)


def unpack(archive, folder, expected, target):
    left = dict(expected)
    with tarfile.open(archive, "r:gz") as bundle:
        for member in bundle:
            name = member.name
            if member.isdir():
                continue
            path = name[len(folder) + 1:] if name.startswith(folder + "/") else None
            if not member.isfile() or path not in left or member.size > ARCHIVE_LIMIT:
                raise VectorImportError("install", detail=f"{name} is not in the record")
            data = bundle.extractfile(member).read()
            if hashlib.sha256(data).hexdigest() != left.pop(path):
                raise VectorImportError("install", detail=f"{path} does not match the record")
            place = target / path
            place.parent.mkdir(parents=True, exist_ok=True)
            place.write_bytes(data)
            place.chmod(0o755 if member.mode & 0o100 else 0o644)
    if left:
        raise VectorImportError("install", detail=f"{sorted(left)[0]} is missing")


def main(arguments):
    if len(arguments) != 2:
        sys.exit("usage: vectorimport.py DRAWING FOLDER")
    try:
        drawing = read_drawing(arguments[0])
    except VectorImportError as error:
        sys.exit(f"{error} {error.detail}".strip())
    folder = Path(arguments[1])
    folder.mkdir(parents=True, exist_ok=True)
    for number, page in enumerate(drawing.pages, 1):
        (folder / f"page-{number}.svg").write_text(page.svg, encoding="utf-8")
    for warning in drawing.warnings:
        print(warning)


if __name__ == "__main__":
    main(sys.argv[1:])
