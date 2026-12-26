"""What a presence record, a parcel and a file name may hold. SPEC.md says the same in words."""

from __future__ import annotations

import ipaddress
import re
import unicodedata
from dataclasses import dataclass, field
from pathlib import Path
from urllib.parse import urlsplit

SCHEMA = 1
KINDS: dict[str, tuple[str, ...]] = {
    "vector": ("svg", "fpth"),
    "picture": ("png", "tiff", "psd"),
    "layout": ("idml", "pdf"),
    "document": ("pdf", "docx", "md"),
    "audio": ("wav", "flac", "mp3"),
    "video": ("mp4", "mov", "webm"),
    "timeline": ("otio",),
}
MAX_BYTES = 2 * 1024 ** 3
MAX_FILES = 256
MAX_RECORD = 64 * 1024
MAX_PARCEL_RECORD = 1024 * 1024
MAX_WAITING = 200
MAX_NAME = 200
MAX_TITLE = 200
MAX_REFERENCE = 512
MAX_APP = 32
PARCEL_FILE = "parcel.json"

_APP = re.compile(r"[a-z][a-z0-9]*(?:[.-][a-z0-9]+)*")
_ID = re.compile(r"[0-9]{8}t[0-9]{6}-[0-9a-f]{32}")
_FORMAT = re.compile(r"[a-z0-9]{1,16}")
_DOES = re.compile(r"[a-z0-9][a-z0-9-]{0,63}")
_SHA = re.compile(r"[0-9a-f]{64}")
_MADE = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z")
_RESERVED = re.compile(r"(?:con|prn|aux|nul|com[0-9\u00b9\u00b2\u00b3]|lpt[0-9\u00b9\u00b2\u00b3])", re.I)
_FORBIDDEN = set('/\\:*?"<>|')
_BIDI = {chr(c) for c in (0x200E, 0x200F, 0x061C, *range(0x202A, 0x202F), *range(0x2066, 0x206A))}


class LinkError(Exception):
    code = "link"
    status = 422


class Refused(LinkError):
    """Something breaks a rule: a name, a record, a size, a kind."""

    code = "refused"


class Unsafe(LinkError):
    """A folder or file is a link, belongs to somebody else or is not what it should be."""

    code = "unsafe"
    status = 403


class UnknownApp(LinkError):
    """The app never said that it can receive."""

    code = "unknown-app"
    status = 404


class NotAccepted(LinkError):
    """The app does not take this kind or format."""

    code = "not-accepted"


class TooLarge(LinkError):
    code = "too-large"
    status = 413


class Full(LinkError):
    """Too many parcels wait for that app, or the disk is full."""

    code = "full"
    status = 507


class Gone(LinkError):
    """No such parcel: it was taken, removed, or never there."""

    code = "gone"
    status = 404


class Damaged(LinkError):
    """The parcel's files are not the ones that were sent. It has been removed."""

    code = "damaged"
    status = 409


@dataclass(frozen=True)
class Accept:
    kind: str
    formats: tuple[str, ...] = ()

    def takes(self, kind: str, fmt: str | None = None) -> bool:
        return self.kind == kind and (fmt is None or fmt in self.formats)

    def as_dict(self) -> dict:
        return {"kind": self.kind, "formats": list(self.formats)}


@dataclass(frozen=True)
class Back:
    app: str
    document: str
    object: str = ""

    def as_dict(self) -> dict:
        return {"app": self.app, "document": self.document, "object": self.object}


@dataclass(frozen=True)
class FileEntry:
    name: str
    format: str
    sha256: str
    size: int = field(default=0, compare=False)

    def as_dict(self) -> dict:
        return {"name": self.name, "format": self.format, "sha256": self.sha256}


@dataclass(frozen=True)
class Parcel:
    id: str
    sender: str
    to: str
    kind: str
    title: str
    files: tuple[FileEntry, ...]
    back: Back | None
    made: str

    @property
    def returned(self) -> bool:
        """True when this is an answer: `back` names an object of the app that receives it."""
        return self.back is not None and self.back.app == self.to

    def as_dict(self) -> dict:
        return {
            "schema": SCHEMA, "id": self.id, "from": self.sender, "to": self.to, "kind": self.kind, "title": self.title,
            "files": [f.as_dict() for f in self.files], "back": self.back.as_dict() if self.back else None, "made": self.made,
        }


def app_id(value: object) -> str:
    if not isinstance(value, str) or len(value) > MAX_APP or not _APP.fullmatch(value) or _RESERVED.fullmatch(value.split(".")[0]):
        raise Refused(f"not an app id: {str(value)[:60]!r}")
    return value


def parcel_id(value: object) -> str:
    if not isinstance(value, str) or not _ID.fullmatch(value):
        raise Refused("not a parcel id")
    return value


def kind_name(value: object) -> str:
    if not isinstance(value, str) or value not in KINDS:
        raise Refused(f"not a kind: {str(value)[:60]!r}")
    return value


def format_name(value: object) -> str:
    if not isinstance(value, str) or not _FORMAT.fullmatch(value):
        raise Refused(f"not a format: {str(value)[:60]!r}")
    return value


def line(value: object, what: str, limit: int, empty: bool = True) -> str:
    if not isinstance(value, str) or len(value) > limit or (not empty and not value.strip()):
        raise Refused(f"{what} is missing or too long")
    if any(unicodedata.category(c) in ("Cc", "Cs") or c in _BIDI for c in value):
        raise Refused(f"{what} holds a control character")
    return value


def file_name(value: object) -> str:
    name = line(value, "a file name", MAX_NAME, empty=False)
    if len(name.encode("utf-8")) > MAX_NAME:
        raise Refused("a file name is too long")
    if _FORBIDDEN & set(name) or ".." in name:
        raise Refused(f"a file name holds a separator, two dots or a forbidden character: {name!r}")
    if name[0] in ". " or name[-1] in ". ":
        raise Refused(f"a file name starts or ends with a dot or a space: {name!r}")
    if _RESERVED.fullmatch(name.split(".", 1)[0].rstrip()) or name.lower() == PARCEL_FILE:
        raise Refused(f"a reserved file name: {name!r}")
    return name


def safe_name(title: str, fmt: str = "") -> str:
    """A file name made from any text, for example a document's title."""
    suffix = f".{format_name(fmt)}" if fmt else ""
    text = "".join(" " if c in _FORBIDDEN or c in _BIDI or unicodedata.category(c) in ("Cc", "Cs") else c for c in unicodedata.normalize("NFC", title))
    text = re.sub(r"\.{2,}", ".", re.sub(r"\s+", " ", text)).strip(". ")
    text = text.encode("utf-8")[: MAX_NAME - 32].decode("utf-8", "ignore").strip(". ") or "untitled"
    if _RESERVED.fullmatch(text.split(".", 1)[0].rstrip()) or (text + suffix).lower() == PARCEL_FILE:
        text = f"_{text}"
    return file_name(text + suffix)


def distinct(names: list[str]) -> None:
    seen = {unicodedata.normalize("NFC", n).lower() for n in names}
    if len(seen) != len(names):
        raise Refused("two files have the same name")


def loopback(value: object) -> str:
    """The address `http://<this computer>:<port>`, or Refused."""
    try:
        parts = urlsplit(value if isinstance(value, str) else "")
        host, port = parts.hostname or "", parts.port
    except ValueError:
        raise Refused("not an address on this computer") from None
    if parts.scheme != "http" or not port or parts.username is not None or parts.password is not None or parts.path not in ("", "/") or parts.query or parts.fragment:
        raise Refused("not an address on this computer")
    if host != "localhost":
        try:
            here = ipaddress.ip_address(host).is_loopback
        except ValueError:
            here = False
        if not here:
            raise Refused("not an address on this computer")
    return f"http://[{host}]:{port}" if ":" in host else f"http://{host}:{port}"


def accept_list(value: object, strict: bool = True) -> tuple[Accept, ...]:
    """With strict off, an entry this version does not know is left out, so a newer app's record still reads."""
    if not isinstance(value, (list, tuple)) or len(value) > 64:
        raise Refused("accepts is not a list")
    found = []
    for item in value:
        try:
            if isinstance(item, Accept):
                kind, formats = item.kind, item.formats
            elif isinstance(item, dict):
                kind, formats = item.get("kind"), item.get("formats")
            elif isinstance(item, (list, tuple)) and len(item) == 2:
                kind, formats = item
            else:
                raise Refused("accepts holds something that is not a kind and its formats")
            if not isinstance(formats, (list, tuple)) or not 0 < len(formats) <= 64:
                raise Refused("a kind has no formats")
            found.append(Accept(kind_name(kind), tuple(dict.fromkeys(format_name(f) for f in formats))))
        except Refused:
            if strict:
                raise
    return tuple(found)


def does_list(value: object, strict: bool = True) -> tuple[str, ...]:
    if not isinstance(value, (list, tuple)) or len(value) > 64:
        raise Refused("does is not a list")
    good = tuple(d for d in value if isinstance(d, str) and _DOES.fullmatch(d))
    if strict and len(good) != len(value):
        raise Refused("does holds something that is not a word like photo-edit")
    return good


def back_of(value: object) -> Back | None:
    if value is None:
        return None
    if isinstance(value, Back):
        value = value.as_dict()
    if not isinstance(value, dict):
        raise Refused("back is not an object")
    return Back(app_id(value.get("app")), line(value.get("document"), "back's document", MAX_REFERENCE, empty=False),
                line(value.get("object") or "", "back's object", MAX_REFERENCE))


def _schema(data: object) -> dict:
    if not isinstance(data, dict) or type(data.get("schema")) is not int or data["schema"] != SCHEMA:
        raise Refused("not a record this version reads")
    return data


def presence_of(data: object, app: str) -> dict:
    record = _schema(data)
    if app_id(record.get("app")) != app:
        raise Refused("the record names another app")
    pid = record.get("pid")
    if type(pid) is not int or not 0 < pid < 2 ** 32:
        raise Refused("the record has no pid")
    return {**profile_of(record, app), "url": loopback(record.get("url")), "pid": pid}


def profile_of(data: object, app: str) -> dict:
    record = _schema(data)
    if app_id(record.get("app")) != app:
        raise Refused("the record names another app")
    return {
        "app": app, "name": line(record.get("name"), "the name", 80, empty=False), "version": line(record.get("version"), "the version", 40, empty=False),
        "accepts": accept_list(record.get("accepts", []), strict=False), "does": does_list(record.get("does", []), strict=False),
    }


def parcel_of(data: object, app: str, ident: str) -> Parcel:
    record = _schema(data)
    if parcel_id(record.get("id")) != ident or app_id(record.get("to")) != app:
        raise Refused("the parcel is not for this place")
    files = record.get("files")
    if not isinstance(files, list) or not 0 < len(files) <= MAX_FILES or not all(isinstance(f, dict) for f in files):
        raise Refused("the parcel has no files, or too many")
    entries = []
    for one in files:
        sha = one.get("sha256")
        if not isinstance(sha, str) or not _SHA.fullmatch(sha):
            raise Refused("a file has no sha256")
        entries.append(FileEntry(file_name(one.get("name")), format_name(one.get("format")), sha))
    distinct([e.name for e in entries])
    made = record.get("made")
    if not isinstance(made, str) or not _MADE.fullmatch(made):
        raise Refused("the parcel has no date")
    sender, back = app_id(record.get("from")), back_of(record.get("back"))
    if back and back.app not in (sender, app):
        raise Refused("back names a third app")
    return Parcel(ident, sender, app, kind_name(record.get("kind")), line(record.get("title"), "the title", MAX_TITLE), tuple(entries), back, made)


def suffix_format(name: str) -> str:
    ext = Path(name).suffix.lstrip(".").lower()
    return {"tif": "tiff", "markdown": "md", "htm": "html", "jpeg": "jpg"}.get(ext, ext)
