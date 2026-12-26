"""The shared folder on disk: private folders and files, no links followed, whole or not there at all."""

from __future__ import annotations

import errno
import json
import os
import secrets
import shutil
import socket
import stat
import sys
import time
from pathlib import Path
from urllib.parse import urlsplit

from .rules import Refused, Unsafe

WINDOWS = sys.platform == "win32"
_READ = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_CLOEXEC", 0) | getattr(os, "O_BINARY", 0)
_MAKE = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_CLOEXEC", 0) | getattr(os, "O_BINARY", 0)


def family() -> Path:
    own = os.environ.get("FORMAI_LINK_DIR", "").strip()
    if own:
        if not os.path.isabs(own):
            raise Refused("FORMAI_LINK_DIR is not a full path")
        return Path(own)
    home = Path(os.path.expanduser("~"))
    if sys.platform == "darwin":
        return home / "Library" / "Application Support" / "formai"
    if WINDOWS:
        return Path(os.environ.get("LOCALAPPDATA") or home / "AppData" / "Local") / "formai"
    data = os.environ.get("XDG_DATA_HOME", "")
    return (Path(data) if os.path.isabs(data) else home / ".local" / "share") / "formai"


def is_link(st: os.stat_result) -> bool:
    return stat.S_ISLNK(st.st_mode) or bool(getattr(st, "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400))


def _mine(st: os.stat_result) -> bool:
    return WINDOWS or st.st_uid == os.geteuid()


def _check(path: Path) -> None:
    st = os.lstat(path)
    if is_link(st) or not stat.S_ISDIR(st.st_mode):
        raise Unsafe(f"{path} is not a plain folder")
    if not _mine(st):
        raise Unsafe(f"{path} belongs to another user")
    if not WINDOWS and stat.S_IMODE(st.st_mode) & 0o077:
        os.chmod(path, 0o700)


def folder(*parts: str, make: bool = False) -> Path | None:
    """`<family>/link/<parts>`, every step a plain private folder of this user. None when it is not there and make is off."""
    here = family()
    if make:
        os.makedirs(here, mode=0o700, exist_ok=True)
    try:
        st = os.stat(here)
    except FileNotFoundError:
        return None
    if not WINDOWS and st.st_mode & stat.S_IWOTH and not st.st_mode & stat.S_ISVTX:
        raise Unsafe(f"every user of this computer can write to {here}")
    for part in ("link", *parts):
        here = here / part
        try:
            _check(here)
        except FileNotFoundError:
            if not make:
                return None
            try:
                os.mkdir(here, 0o700)
            except FileExistsError:
                pass
            _check(here)
    return here


def open_plain(path: Path) -> int:
    """A file descriptor of a plain file of this user, never through a link."""
    try:
        if WINDOWS and is_link(os.lstat(path)):
            raise Unsafe(f"{path.name} is a link")
        fd = os.open(path, _READ)
    except OSError as err:
        if err.errno in (errno.ELOOP, errno.EMLINK, errno.ENXIO):
            raise Unsafe(f"{path.name} is a link or not a plain file") from None
        raise
    st = os.fstat(fd)
    if not stat.S_ISREG(st.st_mode) or not _mine(st) or (not WINDOWS and st.st_mode & 0o022):
        os.close(fd)
        raise Unsafe(f"{path.name} is not a private plain file")
    return fd


def read_json(path: Path, limit: int) -> object:
    with os.fdopen(open_plain(path), "rb") as handle:
        data = handle.read(limit + 1)
    if len(data) > limit:
        raise Refused(f"{path.name} is too large")
    try:
        return json.loads(data.decode("utf-8"))
    except (ValueError, RecursionError):
        raise Refused(f"{path.name} is not JSON") from None


def create(path: Path) -> int:
    fd = os.open(path, _MAKE, 0o600)
    if not WINDOWS:
        os.fchmod(fd, 0o600)
    return fd


def write_new(path: Path, data: bytes) -> None:
    with os.fdopen(create(path), "wb") as handle:
        handle.write(data)
        handle.flush()
        os.fsync(handle.fileno())


def encode(record: dict) -> bytes:
    return (json.dumps(record, ensure_ascii=False, indent=2) + "\n").encode("utf-8")


def _patient(act, *args) -> None:
    """Windows refuses a rename for a moment while a virus scanner or a reader has the file open."""
    for wait in (0.02, 0.05, 0.1, 0.2, 0.4, None):
        try:
            act(*args)
            return
        except PermissionError:
            if not WINDOWS or wait is None:
                raise
            time.sleep(wait)


def write_whole(path: Path, record: dict) -> None:
    temp = path.with_name(f".{path.name}.{os.getpid()}.{secrets.token_hex(6)}.tmp")
    try:
        write_new(temp, encode(record))
        _patient(os.replace, temp, path)
    except BaseException:
        temp.unlink(missing_ok=True)
        raise


def move(source: Path, target: Path) -> bool:
    """Renames a folder in one step. False when another process was first."""
    try:
        _patient(os.rename, source, target)
        return True
    except FileNotFoundError:
        return False


def erase(path: Path) -> None:
    shutil.rmtree(path, ignore_errors=True)


def alive(pid: int) -> bool:
    if WINDOWS:
        return _alive_windows(pid)
    try:
        os.kill(pid, 0)
    except PermissionError:
        return True
    except (ProcessLookupError, OverflowError):
        return False
    return True


def _alive_windows(pid: int) -> bool:
    import ctypes
    from ctypes import wintypes

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.OpenProcess.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
    kernel.GetExitCodeProcess.argtypes = (wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD))
    kernel.CloseHandle.argtypes = (wintypes.HANDLE,)
    handle = kernel.OpenProcess(0x1000, False, pid)
    if not handle:
        return ctypes.get_last_error() == 5
    try:
        code = wintypes.DWORD()
        return bool(kernel.GetExitCodeProcess(handle, ctypes.byref(code))) and code.value == 259
    finally:
        kernel.CloseHandle(handle)


def answers(url: str, timeout: float = 0.3) -> bool:
    parts = urlsplit(url)
    try:
        with socket.create_connection((parts.hostname, parts.port), timeout=timeout):
            return True
    except OSError:
        return False
