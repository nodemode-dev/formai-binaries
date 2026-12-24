"""What a run found, as report.json for programs and report.md for people."""

from __future__ import annotations

import datetime
import json
from pathlib import Path
from zoneinfo import ZoneInfo

ORDER = ("fail", "unknown", "pass", "skip")
WORDS = {"fail": "FAULT", "unknown": "could not tell", "pass": "works", "skip": "skipped"}


def now() -> str:
    return datetime.datetime.now(ZoneInfo("America/New_York")).strftime("%B %d, %Y %I:%M %p %Z")


def cell(text: str) -> str:
    return " ".join(str(text).replace("|", "/").split())


def annotation(result: dict) -> str:
    """One result as a GitHub annotation, which anyone who can open the run can read without signing in."""
    title = result["title"].replace("%", "%25").replace(":", "%3A").replace(",", "%2C")
    text = f"{WORDS[result['state']]}. {result['said']}".replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    return f"::{'warning' if result['state'] == 'fail' else 'notice'} title={title}::{text}"


def write(folder: Path, facts: dict, results: list[dict]) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "report.json").write_text(json.dumps({**facts, "results": results}, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    counts = {state: sum(1 for r in results if r["state"] == state) for state in ORDER}
    lines = [f"# {facts['title']} {facts['version']} on Android", "",
             f"{facts['apk']} (SHA-256 `{facts['sha256']}`), on {facts['device']}. {facts['written']}. android-emulation-engine {facts['engine']}.", "",
             ", ".join(f"{counts[state]} {WORDS[state]}" for state in ORDER if counts[state]) + ".", "",
             "| Check | Result | What was seen | Time |", "| --- | --- | --- | --- |"]
    lines += [f"| {r['title']} | {WORDS[r['state']]} | {cell(r['said'])} | {r['seconds']} s |" for r in results]
    lines += ["", "What an emulated device does not show: a real phone's speed, its graphics driver, its maker's keyboard and file manager, and how touch feels.", ""]
    target = folder / "report.md"
    target.write_text("\n".join(lines), encoding="utf-8")
    return target
