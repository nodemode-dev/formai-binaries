import hashlib
import json
import os
import shutil
import threading
from pathlib import Path

from .catalog import MODELS, Model

ACCEPT_FILE = "licences.json"
_lock = threading.Lock()


def models_dir(data_dir) -> Path:
    raw = os.environ.get("FORMTRANSLATE_MODELS_DIR")
    return Path(raw).expanduser() if raw else Path(data_dir).expanduser() / "models"


def model_dir(model: Model, data_dir) -> Path:
    return models_dir(data_dir) / model.id


def file_path(model: Model, rel: str, data_dir) -> Path:
    return model_dir(model, data_dir) / rel


def partial_path(model: Model, rel: str, data_dir) -> Path:
    return model_dir(model, data_dir) / (rel + ".part")


def installed(model: Model, data_dir) -> bool:
    for f in model.pin["files"]:
        p = file_path(model, f["path"], data_dir)
        if not p.is_file() or p.stat().st_size != f["size"]:
            return False
    return True


def installed_models(data_dir) -> list[Model]:
    return [m for m in MODELS if installed(m, data_dir)]


def on_disk(model: Model, data_dir) -> int:
    folder = model_dir(model, data_dir)
    if not folder.is_dir():
        return 0
    return sum(p.stat().st_size for p in folder.rglob("*") if p.is_file())


def sha256_of(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def remove(model: Model, data_dir) -> int:
    folder = model_dir(model, data_dir)
    size = on_disk(model, data_dir)
    if folder.is_dir():
        shutil.rmtree(folder)
    return size


def accepted(data_dir) -> dict:
    try:
        data = json.loads((models_dir(data_dir) / ACCEPT_FILE).read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else {}
    except (OSError, ValueError):
        return {}


def accept(model: Model, data_dir) -> None:
    with _lock:
        data = accepted(data_dir)
        data[model.id] = {"licence": model.licence, "revision": model.pin["revision"]}
        path = models_dir(data_dir) / ACCEPT_FILE
        path.parent.mkdir(parents=True, exist_ok=True)
        part = path.with_name(path.name + ".part")
        part.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        os.replace(part, path)


def free_space(data_dir) -> int:
    folder = models_dir(data_dir)
    folder.mkdir(parents=True, exist_ok=True)
    return shutil.disk_usage(folder).free
