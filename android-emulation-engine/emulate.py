#!/usr/bin/env python3
"""android-emulation-engine: runs a Form app's released APK on an emulated Android device and says what works.

    python3 emulate.py setup                                      fetch the pinned emulator and Android image
    python3 emulate.py check APP --apk FILE --out DIR             boot, install, run every check, write the report
    python3 emulate.py check APP --release 0.29.1 --out DIR       the same with the APK of a published release
    python3 emulate.py boot [--device phone]                      boot a device and leave it running, for --attach
    python3 emulate.py list                                       the apps with a profile, and the checks

check takes --device tablet|phone, --accel auto|kvm|software, --only a,b, --keep, and --attach SERIAL for a device
that already runs, a real one included; without --device its screen decides phone or tablet. Exit code: 0 when no check found a fault, 1 when one did, 2 when the engine
itself could not run, which says nothing about the app. Python 3.11 or newer on x86_64 Linux, standard library only.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import traceback
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from aee import report
from aee.checks import CHECKS, Run
from aee.device import SOFTWARE_PACE, Device, boot
from aee.page import PageGone
from aee.sdk import HERE, Stop, config, download, home, say, setup, sha256

NEEDED = ["platform-tools", "build-tools"]


def profile(app: str) -> dict:
    path = HERE / "apps" / f"{app}.json"
    if not path.is_file():
        raise Stop(f"there is no profile apps/{app}.json; README.md says how to write one")
    return json.loads(path.read_text(encoding="utf-8"))


def find_apk(app: dict, args) -> Path:
    if args.apk:
        path = Path(args.apk).resolve()
        if not path.is_file():
            raise Stop(f"there is no file {path}")
        return path
    name = f"{app['app']}-{args.release}-android-arm64.apk"
    path = home() / "apks" / name
    base = f"https://github.com/{app['repository']}/releases/download/v{args.release}"
    if not path.is_file():
        say(f"downloading {name}")
        download(f"{base}/{name}", path)
    sums = home() / "apks" / f"{name}.sums"
    download(f"{base}/SHA256SUMS.txt", sums)
    wanted = next((line.split()[0] for line in sums.read_text(encoding="utf-8").splitlines() if line.split()[-1:] == [name]), "")
    if sha256(path) != wanted:
        path.unlink()
        raise Stop(f"{name} does not match the release's SHA256SUMS.txt")
    return path


def run_checks(run: Run, only: list[str]) -> list[dict]:
    results = []
    for name, title, test in CHECKS:
        if only and name not in only and name != "start":
            continue
        began = time.monotonic()
        if name not in ("package", "start") and not run.started:
            state, said, facts = "skip", "the app did not start", {}
        else:
            try:
                if name not in ("package", "start") and not run.page.socket and not run.ready(60):
                    raise PageGone("the window could not be reached")
                state, said, facts = test(run)
            except PageGone as problem:
                state, said, facts = "unknown", str(problem), {}
                run.page.close()
            except Stop:
                raise
            except Exception as problem:
                traceback.print_exc()
                state, said, facts = "broken", f"{type(problem).__name__}: {problem}. This is a fault of the check, not of the app", {}
                run.page.close()
        results.append({"check": name, "title": title, "state": state, "said": said, "seconds": round(time.monotonic() - began), "facts": facts})
        say(f"{title}: {report.WORDS[state]}. {said}")
    return results


def do_check(args) -> int:
    app = profile(args.app)
    only = [n.strip() for n in args.only.split(",") if n.strip()]
    names = [name for name, _, _ in CHECKS]
    unknown = [n for n in only if n not in names]
    if unknown:
        raise Stop(f"there is no check named {', '.join(unknown)}; the checks are {', '.join(names)}")
    out = Path(args.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    settings = config()
    setup(NEEDED if args.attach else [*NEEDED, "emulator", f"image-{args.api}"])
    apk = find_apk(app, args)
    if args.attach:
        device = Device(args.attach, SOFTWARE_PACE if args.accel == "software" else 1.0)
        if device.prop("sys.boot_completed") != "1":
            raise Stop(f"{args.attach} does not answer or has not finished booting")
        if not device.emulated() and not args.erase and app["package"] in device.shell(f"pm list packages {app['package']}").replace("package:", "").split():
            raise Stop(f"{app['title']} is already on {args.attach}, and the checks erase its data there. Add --erase if that is all right")
        shape = args.device or device.form()
        device.root()
    else:
        shape = args.device or "tablet"
        device = boot(shape, args.api, args.accel, out, fresh=args.fresh)
    try:
        run = Run(device, app, apk, out, settings["devices"][shape]["form"])
        results = run_checks(run, only)
        (out / "logcat.txt").write_text(device.adb("logcat", "-d", limit=60), encoding="utf-8")
        run.page.close()
        found = next((r["facts"] for r in results if r["check"] == "package"), {})
        what = f"{device.prop('ro.product.model')}, Android {device.prop('ro.build.version.release')} (API {device.prop('ro.build.version.sdk')}), {shape}"
        what += ", software emulation" if device.pace > 1 else ""
        facts = {"title": app["title"], "app": app["app"], "version": found.get("version", args.release or ""), "apk": apk.name, "sha256": sha256(apk), "device": what, "engine": settings["version"], "written": report.now()}
        say(f"report: {report.write(out, facts, results)}")
        if os.environ.get("GITHUB_ACTIONS") == "true":
            print("\n".join(report.annotation(r) for r in results), flush=True)
    finally:
        if not args.keep:
            device.stop()
    states = {r["state"] for r in results}
    return 2 if "broken" in states else 1 if "fail" in states else 0


def main() -> int:
    parser = argparse.ArgumentParser(prog="emulate.py", description="Runs a Form app's APK on an emulated Android device and says what works.")
    parts = parser.add_subparsers(dest="part", required=True)
    parts.add_parser("list")
    for name in ("setup", "boot", "check"):
        part = parts.add_parser(name)
        part.add_argument("--api", default="34")
        if name != "setup":
            part.add_argument("--device", choices=sorted(config()["devices"]))
            part.add_argument("--accel", default="auto", choices=["auto", "kvm", "software"])
            part.add_argument("--fresh", action="store_true")
        if name == "check":
            part.add_argument("--erase", action="store_true")
            part.add_argument("app")
            given = part.add_mutually_exclusive_group(required=True)
            given.add_argument("--apk")
            given.add_argument("--release")
            part.add_argument("--out", required=True)
            part.add_argument("--only", default="")
            part.add_argument("--attach", default="")
            part.add_argument("--keep", action="store_true")
    args = parser.parse_args()
    if args.part == "list":
        print("apps: " + ", ".join(sorted(p.stem for p in (HERE / "apps").glob("*.json"))))
        print("checks: " + ", ".join(name for name, _, _ in CHECKS))
        return 0
    if args.part == "check":
        return do_check(args)
    setup([*NEEDED, "emulator", f"image-{args.api}"])
    if args.part == "boot":
        print(boot(args.device or "tablet", args.api, args.accel, home() / "logs", fresh=args.fresh).serial)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Stop as problem:
        print(f"STOP: {problem}", file=sys.stderr)
        report.stopped(str(problem))
        sys.exit(2)
    except Exception as problem:
        traceback.print_exc()
        report.stopped(f"{type(problem).__name__}: {problem}")
        sys.exit(2)
