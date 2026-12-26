import hashlib
import http.client
import os
import ssl
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path

from . import store
from .catalog import Model
from .errors import Cancelled, TranslateError
from .version import VERSION

CHUNK = 1 << 20
TIMEOUT = 60
TRIES = 4
PROGRESS_EVERY = 0.25
CA_FILES = (
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
    "/etc/ssl/cert.pem",
)
_busy: dict[str, threading.Lock] = {}
_guard = threading.Lock()


def _context() -> ssl.SSLContext:
    context = ssl.create_default_context()
    paths = ssl.get_default_verify_paths()
    if os.name != "nt" and not paths.cafile and not (paths.capath and any(Path(paths.capath).iterdir())):
        found = next((p for p in CA_FILES if os.path.isfile(p)), None)
        if found:
            context.load_verify_locations(found)
    return context


class _Install:
    def __init__(self, model: Model, data_dir, progress, cancelled) -> None:
        self.model = model
        self.data_dir = data_dir
        self.progress = progress
        self.cancelled = cancelled or (lambda: False)
        self.done = 0
        self.last = 0.0

    def tell(self, force: bool = False) -> None:
        now = time.monotonic()
        if self.progress and (force or now - self.last >= PROGRESS_EVERY):
            self.last = now
            self.progress(self.done, self.model.size)

    def stop_if_asked(self) -> None:
        if self.cancelled():
            raise Cancelled("Stopped. What arrived is kept, so the next install goes on from there.")

    def get(self, f: dict, part: Path) -> None:
        have = part.stat().st_size if part.is_file() else 0
        if have > f["size"]:
            part.unlink()
            have = 0
        digest = hashlib.sha256()
        if have:
            with part.open("rb") as handle:
                for chunk in iter(lambda: handle.read(CHUNK), b""):
                    self.stop_if_asked()
                    digest.update(chunk)
        base = self.done
        self.done = base + have
        if have < f["size"]:
            headers = {"User-Agent": f"formtranslate/{VERSION}"}
            if have:
                headers["Range"] = f"bytes={have}-"
            request = urllib.request.Request(self.model.file_url(f["path"]), headers=headers)
            try:
                with urllib.request.urlopen(request, timeout=TIMEOUT, context=_context()) as res:
                    if have and res.status != 206:
                        self.done = base
                        have = 0
                        digest = hashlib.sha256()
                    with part.open("ab" if have else "wb") as out:
                        while True:
                            self.stop_if_asked()
                            chunk = res.read(CHUNK)
                            if not chunk:
                                break
                            if have + len(chunk) > f["size"]:
                                raise TranslateError(f"{f['path']} is longer than its pin says, so it was not installed.")
                            out.write(chunk)
                            digest.update(chunk)
                            have += len(chunk)
                            self.done = base + have
                            self.tell()
            except BaseException:
                self.done = base
                raise
        if have != f["size"]:
            self.done = base
            raise http.client.IncompleteRead(b"", f["size"] - have)
        if digest.hexdigest() != f["sha256"]:
            self.done = base
            part.unlink()
            raise TranslateError(f"{f['path']} does not match its pinned SHA-256, so it was deleted and nothing was installed.")

    def fetch(self, f: dict) -> None:
        final = store.file_path(self.model, f["path"], self.data_dir)
        if final.is_file():
            if final.stat().st_size == f["size"] and store.sha256_of(final) == f["sha256"]:
                self.done += f["size"]
                return
            final.unlink()
        part = store.partial_path(self.model, f["path"], self.data_dir)
        part.parent.mkdir(parents=True, exist_ok=True)
        for attempt in range(TRIES):
            self.stop_if_asked()
            try:
                self.get(f, part)
                break
            except urllib.error.HTTPError as err:
                if err.code not in (408, 429, 500, 502, 503, 504) or attempt == TRIES - 1:
                    raise TranslateError(f"The model's site answered {err.code} for {f['path']}, so it was not installed.") from None
            except (OSError, http.client.HTTPException) as err:
                if attempt == TRIES - 1:
                    raise TranslateError(f"{f['path']} could not be downloaded: {getattr(err, 'reason', None) or err}. What arrived is kept.") from None
            for _ in range(10 * (attempt + 1)):
                self.stop_if_asked()
                time.sleep(0.1)
        os.replace(part, final)

    def run(self) -> None:
        self.tell(True)
        for f in self.model.pin["files"]:
            self.fetch(f)
            self.tell(True)


def install(model: Model, data_dir, progress=None, cancelled=None) -> None:
    with _guard:
        lock = _busy.setdefault(str(store.model_dir(model, data_dir)), threading.Lock())
    if not lock.acquire(blocking=False):
        raise TranslateError(f"{model.title} is being installed already.")
    try:
        need = model.size - store.on_disk(model, data_dir)
        if need > store.free_space(data_dir):
            raise TranslateError(f"{model.title} needs {need // 1_000_000} MB more than this disk has free.")
        store.accept(model, data_dir)
        _Install(model, data_dir, progress, cancelled).run()
    finally:
        lock.release()
