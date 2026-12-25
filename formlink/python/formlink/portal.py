"""FormPortal's own records: where the person's Form apps are installed. Read, never written."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

CHANNELS = ("stable", "beta", "nightly")
MAX_STATE = 16 * 1024 * 1024


def _home() -> Path:
    return Path(os.environ.get("HOME") or os.environ.get("USERPROFILE") or os.path.expanduser("~"))


def root() -> Path:
    own = os.environ.get("FORMPORTAL_ROOT", "").strip()
    if own:
        return Path(own)
    if sys.platform == "darwin":
        support = _home() / "Library" / "Application Support"
        now, old = support / "studio.formai.portal", support / "dev.formai.portal"
        return old if old.is_dir() and not now.exists() else now
    if sys.platform == "win32":
        return Path(os.environ.get("LOCALAPPDATA") or _home() / "AppData" / "Local") / "FormPortal"
    return Path(os.environ.get("XDG_DATA_HOME") or _home() / ".local" / "share") / "formportal"


def _record(path: Path) -> dict:
    try:
        if path.stat().st_size > MAX_STATE:
            return {}
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError, RecursionError):
        return {}
    return data if isinstance(data, dict) else {}


def _chosen(value: object) -> Path | None:
    return Path(value) if isinstance(value, str) and value.strip() else None


def _inside(folder: Path, path: Path) -> bool:
    try:
        return os.path.commonpath([os.path.realpath(folder), os.path.realpath(path)]) == os.path.realpath(folder)
    except (ValueError, OSError):
        return False


def installs() -> dict[str, dict]:
    """Per product, the first channel's install that exists and sits in FormPortal's folder for it: path, version, channel."""
    base = root()
    rows = _record(base / "installed.json").get("installs")
    if not isinstance(rows, list):
        return {}
    prefs = _record(base / "preferences.json")
    folders = prefs.get("app_folders")
    shared = _chosen(prefs.get("apps_folder")) or base / "apps"
    found: dict[str, dict] = {}
    for channel in CHANNELS:
        for row in rows:
            if not isinstance(row, dict) or row.get("channel") != channel or not isinstance(row.get("product"), str):
                continue
            product, current = row["product"], row.get("current")
            path = _chosen(current.get("path")) if isinstance(current, dict) else None
            if product in found or path is None:
                continue
            own = _chosen(folders.get(product)) if isinstance(folders, dict) else None
            try:
                if not path.exists() or not _inside((own or shared) / product, path):
                    continue
            except (OSError, ValueError):
                continue
            version = current.get("version")
            found[product] = {"path": path, "version": version if isinstance(version, str) else "", "channel": channel}
    return found
