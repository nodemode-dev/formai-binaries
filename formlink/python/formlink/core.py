"""Presence, parcels and the calls an app makes. SPEC.md is the contract between the languages."""

from __future__ import annotations

import atexit
import errno
import hashlib
import os
import re
import secrets
import stat
import threading
import time
import unicodedata
from collections.abc import Iterable
from dataclasses import dataclass, field, replace
from datetime import datetime, timezone
from pathlib import Path
from typing import BinaryIO

from . import disk, portal, rules
from .rules import Accept, Back, Damaged, FileEntry, Full, Gone, LinkError, NotAccepted, Parcel, Refused, TooLarge, UnknownApp, Unsafe

PART_AGE = 24 * 3600
LEASE = 3600
PARCEL_AGE = 30 * 24 * 3600
TEMP_AGE = 3600
CHUNK = 1024 * 1024

_ID = r"[0-9]{8}t[0-9]{6}-[0-9a-f]{32}"
_WAITING = re.compile(_ID)
_PART = re.compile(rf"({_ID})\.([0-9]{{1,10}})\.part")
_TAKEN = re.compile(rf"({_ID})\.([0-9]{{1,10}})\.([0-9]{{1,12}})\.taken")
_GONE = re.compile(rf"({_ID})\.[0-9]{{1,10}}\.[0-9a-f]{{8}}\.gone")


@dataclass(frozen=True)
class App:
    app: str
    name: str
    version: str
    accepts: tuple[Accept, ...] = ()
    does: tuple[str, ...] = ()
    running: bool = False
    installed: bool = False
    ready: bool = False
    url: str | None = None
    pid: int | None = None
    path: Path | None = None

    def takes(self, kind: str, fmt: str | None = None) -> bool:
        return any(a.takes(kind, fmt) for a in self.accepts)

    def as_dict(self) -> dict:
        """What a window may see: no address, no process id, no path."""
        return {"app": self.app, "name": self.name, "version": self.version, "accepts": [a.as_dict() for a in self.accepts], "does": list(self.does),
                "running": self.running, "installed": self.installed, "ready": self.ready}


class Presence:
    """This app's record while it runs. `withdraw` takes it away; it also goes at interpreter exit."""

    def __init__(self, record: dict) -> None:
        self.app: str = record["app"]
        self._record = record
        self._pid = os.getpid()
        self._closed = False

    def _write(self) -> None:
        disk.write_whole(disk.folder("apps", make=True) / f"{self.app}.json", self._record)

    def refresh(self) -> None:
        """Writes the record again when it is gone or a dead process left another in its place."""
        if self._closed or self._pid != os.getpid():
            return
        try:
            found = _presence(self.app)
        except LinkError:
            found = None
        if found is None or not disk.alive(found["pid"]):
            self._write()

    def withdraw(self) -> None:
        if self._closed or self._pid != os.getpid():
            return
        self._closed = True
        if _OWN.get(self.app) is self:
            del _OWN[self.app]
        try:
            found = _presence(self.app)
            if found and found["pid"] == self._pid:
                (disk.folder("apps") / f"{self.app}.json").unlink(missing_ok=True)
        except (LinkError, OSError):
            pass

    def __enter__(self) -> Presence:
        return self

    def __exit__(self, *_) -> None:
        self.withdraw()


_OWN: dict[str, Presence] = {}
_LOCK = threading.RLock()


def _presence(app: str) -> dict | None:
    apps_folder = disk.folder("apps")
    if apps_folder is None:
        return None
    try:
        return rules.presence_of(disk.read_json(apps_folder / f"{app}.json", rules.MAX_RECORD), app)
    except FileNotFoundError:
        return None


def _profile(app: str) -> dict | None:
    known = disk.folder("known")
    if known is None:
        return None
    try:
        return rules.profile_of(disk.read_json(known / f"{app}.json", rules.MAX_RECORD), app)
    except FileNotFoundError:
        return None


def announce(app: str, name: str, version: str, url: str, accepts: Iterable = (), does: Iterable[str] = ()) -> Presence:
    """Says that this app runs, where, and what it takes. Call it once the engine's address is known."""
    record = {
        "schema": rules.SCHEMA, "app": rules.app_id(app), "name": rules.line(name, "the name", 80, empty=False),
        "version": rules.line(version, "the version", 40, empty=False), "url": rules.loopback(url), "pid": os.getpid(),
        "accepts": [a.as_dict() for a in rules.accept_list(list(accepts))], "does": list(rules.does_list(list(does))),
    }
    with _LOCK:
        presence = Presence(record)
        presence._write()
        disk.write_whole(disk.folder("known", make=True) / f"{app}.json", {k: v for k, v in record.items() if k not in ("url", "pid")})
        if not _OWN:
            atexit.unregister(withdraw)
            atexit.register(withdraw)
        _OWN[app] = presence
        inbox_folder = disk.folder("inbox", app)
        if inbox_folder:
            _tidy(inbox_folder)
        return presence


def withdraw() -> None:
    """Takes away every record this process wrote."""
    with _LOCK:
        for presence in list(_OWN.values()):
            presence.withdraw()


def _running(probe: bool) -> dict[str, dict]:
    here = disk.folder("apps")
    found: dict[str, dict] = {}
    for path in sorted(here.iterdir()) if here else ():
        if path.name.startswith(".") and path.name.endswith(".tmp"):
            _forget_temp(path)
            continue
        if path.suffix != ".json":
            continue
        try:
            record = _presence(rules.app_id(path.stem))
            if record is None:
                continue
            if not disk.alive(record["pid"]):
                again = _presence(path.stem)
                if again and again["pid"] == record["pid"]:
                    path.unlink(missing_ok=True)
                continue
        except (LinkError, OSError):
            continue
        if record["pid"] == os.getpid() or not probe or disk.answers(record["url"]):
            found[path.stem] = record
    return found


def _forget_temp(path: Path) -> None:
    try:
        if time.time() - os.lstat(path).st_mtime > TEMP_AGE:
            path.unlink(missing_ok=True)
    except OSError:
        pass


def apps(kind: str | None = None, format: str | None = None, *, probe: bool = True) -> list[App]:
    """The running apps and the ones FormPortal installed, by name. With a kind, only those that take it."""
    if kind is not None:
        rules.kind_name(kind)
    running, installs = _running(probe), portal.installs()
    found = []
    for app in sorted({*running, *installs} - {"formportal"}):
        install = installs.get(app)
        try:
            profile = running.get(app) or _profile(rules.app_id(app))
        except (LinkError, OSError):
            profile = None
        base = App(app, app, install["version"] if install else "", installed=install is not None, path=install["path"] if install else None)
        if profile:
            base = replace(base, name=profile["name"], version=profile["version"] if app in running else base.version, accepts=profile["accepts"], does=profile["does"],
                           ready=True, running=app in running, url=profile.get("url"), pid=profile.get("pid"))
        if kind is None or base.takes(kind, format):
            found.append(base)
    return sorted(found, key=lambda a: (a.name.lower(), a.app))


def _me(sender: str | None) -> str:
    if sender is not None:
        return rules.app_id(sender)
    with _LOCK:
        if len(_OWN) == 1:
            return next(iter(_OWN))
    raise Refused("this process has not announced one app; announce it, or name the sender")


@dataclass
class _Item:
    name: str
    format: str
    data: bytes | None = None
    path: Path | None = None
    stream: BinaryIO | None = None


def _item(value: object) -> _Item:
    if isinstance(value, (str, os.PathLike)):
        value = {"path": value}
    elif isinstance(value, tuple) and len(value) == 2:
        value = {"name": value[0], "data": value[1]}
    if not isinstance(value, dict):
        raise Refused("a file is a path, (name, data), or {name, format, data or path}")
    data, path = value.get("data"), value.get("path")
    if isinstance(data, os.PathLike):
        data, path = None, data
    if isinstance(data, str):
        data = data.encode("utf-8")
    source = Path(path) if path is not None else None
    if (data is None) == (source is None):
        raise Refused("a file needs its data or a path, and not both")
    name = value.get("name") or (source.name if source else None)
    name = rules.file_name(unicodedata.normalize("NFC", name) if isinstance(name, str) else name)
    item = _Item(name, rules.format_name(value.get("format") or rules.suffix_format(name)), path=source)
    if isinstance(data, (bytes, bytearray, memoryview)):
        item.data = bytes(data)
    elif data is not None:
        if not hasattr(data, "read"):
            raise Refused("a file's data is bytes, text or an open binary file")
        item.stream = data
    return item


def _source(item: _Item) -> BinaryIO:
    if item.stream is not None:
        return item.stream
    if item.data is not None:
        from io import BytesIO
        return BytesIO(item.data)
    handle = open(item.path, "rb")
    if not stat.S_ISREG(os.fstat(handle.fileno()).st_mode):
        handle.close()
        raise Refused(f"{item.name} is not a file")
    return handle


def _copy(item: _Item, target: Path, room: int) -> tuple[FileEntry, int]:
    digest, size, source = hashlib.sha256(), 0, _source(item)
    try:
        with os.fdopen(disk.create(target), "wb") as out:
            while block := source.read(CHUNK):
                size += len(block)
                if size > room:
                    raise TooLarge("a parcel holds at most 2 GB")
                digest.update(block)
                out.write(block)
            out.flush()
            os.fsync(out.fileno())
    finally:
        if source is not item.stream:
            source.close()
    return FileEntry(item.name, item.format, digest.hexdigest(), size), size


def send(to: str, kind: str, files: Iterable, title: str = "", back: Back | dict | None = None, *, sender: str | None = None) -> str:
    """Puts a parcel in the inbox of the app `to` and answers its id. The app takes it when it runs.

    A file is a path, `(name, bytes)`, or `{"name", "format", "data" or "path"}`. `back` names this app's own object when an
    answer is wanted, or the other app's object when this is the answer."""
    to, kind, me = rules.app_id(to), rules.kind_name(kind), _me(sender)
    if to == me:
        raise Refused("an app cannot send to itself")
    title, back = rules.line(title, "the title", rules.MAX_TITLE), rules.back_of(back)
    if back and back.app not in (me, to):
        raise Refused("back names a third app")
    items = [_item(f) for f in files]
    if not 0 < len(items) <= rules.MAX_FILES:
        raise Refused(f"a parcel holds 1 to {rules.MAX_FILES} files")
    rules.distinct([i.name for i in items])
    profile = _presence(to) or _profile(to)
    if profile is None:
        raise UnknownApp(f"{to} has not run on this computer with this feature yet")
    if not (back and back.app == to):
        for item in items:
            if not any(a.takes(kind, item.format) for a in profile["accepts"]):
                raise NotAccepted(f"{profile['name']} does not take {item.format} as {kind}")
    inbox_folder = disk.folder("inbox", to, make=True)
    _tidy(inbox_folder)
    if sum(1 for entry in os.scandir(inbox_folder) if _WAITING.fullmatch(entry.name)) >= rules.MAX_WAITING:
        raise Full(f"{rules.MAX_WAITING} parcels already wait for {profile['name']}")
    now = datetime.now(timezone.utc)
    ident = f"{now:%Y%m%dt%H%M%S}-{secrets.token_hex(16)}"
    part = inbox_folder / f"{ident}.{os.getpid()}.part"
    os.mkdir(part, 0o700)
    try:
        entries, room = [], rules.MAX_BYTES
        for item in items:
            entry, size = _copy(item, part / item.name, room)
            room -= size
            entries.append(entry)
        parcel = Parcel(ident, me, to, kind, title, tuple(entries), back, f"{now:%Y-%m-%dT%H:%M:%SZ}")
        disk.write_new(part / rules.PARCEL_FILE, disk.encode(parcel.as_dict()))
        if not disk.move(part, inbox_folder / ident):
            raise Refused("the parcel was removed while it was written")
    except OSError as err:
        disk.erase(part)
        if err.errno in (errno.ENOSPC, errno.EDQUOT):
            raise Full("the disk is full") from None
        raise
    except BaseException:
        disk.erase(part)
        raise
    return ident


def _tidy(here: Path) -> None:
    """Puts back what a dead receiver had taken, and removes half-written, dropped and month-old parcels."""
    now = time.time()
    for entry in list(os.scandir(here)):
        try:
            st = entry.stat(follow_symlinks=False)
            if disk.is_link(st) or not stat.S_ISDIR(st.st_mode):
                continue
            path = here / entry.name
            if part := _PART.fullmatch(entry.name):
                if not disk.alive(int(part[2])) or now - st.st_mtime > PART_AGE:
                    disk.erase(path)
            elif taken := _TAKEN.fullmatch(entry.name):
                if not disk.alive(int(taken[2])) or not -60 <= now - int(taken[3]) <= LEASE:
                    disk.move(path, here / taken[1])
            elif _GONE.fullmatch(entry.name):
                disk.erase(path)
            elif _WAITING.fullmatch(entry.name) and now - st.st_mtime > PARCEL_AGE:
                _discard(path, entry.name)
        except OSError:
            continue


def _discard(path: Path, ident: str) -> bool:
    gone = path.with_name(f"{ident}.{os.getpid()}.{secrets.token_hex(4)}.gone")
    if not disk.move(path, gone):
        return False
    disk.erase(gone)
    return True


def _load(path: Path, app: str, ident: str) -> Parcel:
    st = os.lstat(path)
    if disk.is_link(st) or not stat.S_ISDIR(st.st_mode):
        raise Unsafe("a parcel is a plain folder")
    parcel = rules.parcel_of(disk.read_json(path / rules.PARCEL_FILE, rules.MAX_PARCEL_RECORD), app, ident)
    entries, total = [], 0
    for one in parcel.files:
        found = os.lstat(path / one.name)
        if disk.is_link(found) or not stat.S_ISREG(found.st_mode):
            raise Unsafe(f"{one.name} is not a plain file")
        total += found.st_size
        entries.append(replace(one, size=found.st_size))
    if total > rules.MAX_BYTES:
        raise TooLarge("a parcel holds at most 2 GB")
    return replace(parcel, files=tuple(entries))


def inbox(app: str) -> list[Parcel]:
    """The parcels that wait for this app, oldest first. A folder that breaks a rule is left out."""
    with _LOCK:
        presence = _OWN.get(rules.app_id(app))
    if presence:
        presence.refresh()
    here = disk.folder("inbox", app)
    if here is None:
        return []
    _tidy(here)
    found = []
    for entry in list(os.scandir(here)):
        if not _WAITING.fullmatch(entry.name):
            continue
        try:
            found.append(_load(here / entry.name, app, entry.name))
        except (LinkError, OSError):
            continue
    return sorted(found, key=lambda p: p.id)


@dataclass(frozen=True)
class Taken(Parcel):
    """A parcel this process holds. As a context manager it is dropped at the end, or put back after an error."""

    folder: Path = field(default=Path(), repr=False)

    def path(self, index: int = 0) -> Path:
        return self.folder / self.files[index].name

    def read(self, index: int = 0) -> bytes:
        with os.fdopen(disk.open_plain(self.path(index)), "rb") as handle:
            data = handle.read()
        if hashlib.sha256(data).hexdigest() != self.files[index].sha256:
            raise Damaged(f"{self.files[index].name} changed after it was taken")
        return data

    def __enter__(self) -> Taken:
        return self

    def __exit__(self, kind, *_) -> None:
        (release if kind else drop)(self.to, self.id)


def _verify(folder: Path, one: FileEntry) -> None:
    digest, size = hashlib.sha256(), 0
    with os.fdopen(disk.open_plain(folder / one.name), "rb") as handle:
        while block := handle.read(CHUNK):
            size += len(block)
            if size > rules.MAX_BYTES:
                raise TooLarge("a parcel holds at most 2 GB")
            digest.update(block)
    if digest.hexdigest() != one.sha256:
        raise Damaged(f"{one.name} is not the file that was sent")


def _held(app: str, ident: str) -> Path | None:
    here = disk.folder("inbox", rules.app_id(app))
    for entry in os.scandir(here) if here else ():
        claim = _TAKEN.fullmatch(entry.name)
        if claim and claim[1] == ident and int(claim[2]) == os.getpid():
            return here / entry.name
    return None


def take(app: str, id: str) -> Taken:
    """Takes a parcel for this process alone and checks every file. Drop it when it is open, release it when it could not be.

    Of two processes that take the same parcel one gets it and the other gets Gone. A parcel whose files do not match is
    removed and Damaged is raised."""
    here, ident = disk.folder("inbox", rules.app_id(app)), rules.parcel_id(id)
    if here is None:
        raise Gone("no such parcel")
    try:
        if disk.is_link(os.lstat(here / ident)):
            raise Unsafe("a parcel is a plain folder")
    except FileNotFoundError:
        raise Gone("the parcel was already opened or removed") from None
    claim = here / f"{ident}.{os.getpid()}.{int(time.time())}.taken"
    if not disk.move(here / ident, claim):
        raise Gone("the parcel was already opened or removed")
    try:
        parcel = _load(claim, app, ident)
        for one in parcel.files:
            _verify(claim, one)
    except (LinkError, FileNotFoundError) as err:
        _discard(claim, ident)
        raise Damaged(f"the parcel was damaged and has been removed: {err}") from None
    except BaseException:
        disk.move(claim, here / ident)
        raise
    return Taken(**{k: getattr(parcel, k) for k in Parcel.__dataclass_fields__}, folder=claim)


def held(app: str, id: str) -> Taken:
    """The parcel again, while this process holds it."""
    path = _held(app, rules.parcel_id(id))
    if path is None:
        raise Gone("this app does not hold that parcel")
    parcel = _load(path, app, id)
    return Taken(**{k: getattr(parcel, k) for k in Parcel.__dataclass_fields__}, folder=path)


def release(app: str, id: str) -> bool:
    """Puts a parcel this process holds back in the inbox."""
    path = _held(app, rules.parcel_id(id))
    return bool(path) and disk.move(path, path.with_name(id))


def drop(app: str, id: str) -> bool:
    """Deletes a parcel, one that waits or one this process holds. False when there is none."""
    here, ident = disk.folder("inbox", rules.app_id(app)), rules.parcel_id(id)
    if here is None:
        return False
    path = _held(app, ident) or here / ident
    try:
        if disk.is_link(os.lstat(path)):
            raise Unsafe("a parcel is a plain folder")
    except FileNotFoundError:
        return False
    return _discard(path, ident)
