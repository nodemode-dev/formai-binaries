"""The checks, in the order they run. Each answers a state (pass, fail, unknown, skip) and one plain sentence.

fail is a fault in the app that was seen. unknown means the check could not reach an answer, and never counts as a pass.
"""

from __future__ import annotations

import base64
import json
import re
import shlex
import tempfile
import time
from pathlib import Path

from .apk import read
from .device import Device
from .page import Page, PageGone

CHECKS: list[tuple[str, str, object]] = []
PLAY_TARGET = 36
SMALLEST = 34
FINGER = 36


def check(name: str, title: str):
    def keep(run):
        CHECKS.append((name, title, run))
        return run
    return keep


class Run:
    def __init__(self, device: Device, profile: dict, apk: Path, out: Path, form: str):
        self.device, self.profile, self.apk, self.out, self.form = device, profile, apk, out, form
        self.page = Page(device, profile["package"])
        self.started = False

    def launch(self) -> None:
        self.device.shell(f"am start -n {self.profile['package']}/{self.profile['activity']}")

    def kill(self) -> None:
        self.page.close()
        self.device.shell(f"am force-stop {self.profile['package']}")

    def ready(self, limit: float = 180) -> bool:
        if not self.page.attach(limit) or not self.page.until(self.profile["ready"], 60):
            return False
        if "enter" in self.profile:
            self.page.run(self.profile["enter"]["run"])
            return bool(self.page.until(self.profile["enter"]["done"], 20))
        return True

    def crash(self) -> str:
        package, writers = self.profile["package"], {}
        for line in self.device.shell("logcat -d -b crash -v threadtime").splitlines():
            row = re.match(r"\S+ \S+\s+(\d+)\s+\d+ \w (.*?)\s*: (.*)", line)
            if row:
                writers.setdefault(row.group(1), []).append(row.group(3).strip())
        ours = [said for said in writers.values() if any(re.search(rf"{re.escape(package)}(?![\w.])|\({re.escape(package[-15:])}\)", text) for text in said)]
        return " / ".join(text for said in ours for text in said if text)[:400]

    def notice(self) -> str:
        return str(self.page.run(self.profile["notice"]) or "").strip()

    def claims(self, text: str) -> bool:
        return bool(re.search(self.profile["claims"], text, re.I))

    def home_screen(self) -> None:
        self.device.shell("input keyevent 3")


@check("package", "The APK itself")
def package(run: Run):
    facts = read(run.apk)
    faults, notes = [], []
    if facts["package"] != run.profile["package"]:
        faults.append(f"its package is {facts['package']}, not {run.profile['package']}")
    if facts["abis"] != ["arm64-v8a"]:
        faults.append("it holds native code for " + (", ".join(facts["abis"]) or "nothing"))
    if facts["native_faults"]:
        name, why = next(iter(facts["native_faults"].items()))
        faults.append(f"{len(facts['native_faults'])} of {facts['natives']} native files are not fit for 16 KB pages or arm64, the first {name}: {why[0]}")
    if not facts["zip_aligned_16k"]:
        faults.append("zipalign -P 16 refuses it")
    if facts["debuggable"]:
        faults.append("it is debuggable")
    if facts["min_sdk"] != SMALLEST:
        faults.append(f"minSdk is {facts['min_sdk']}, not {SMALLEST}")
    if "file" in facts["schemes"]:
        faults.append("it accepts file: addresses")
    if facts["target_sdk"] < PLAY_TARGET:
        notes.append(f"targetSdk {facts['target_sdk']}: fine for a sideloaded APK, Google Play asks {PLAY_TARGET}")
    if "android.permission.MANAGE_EXTERNAL_STORAGE" in facts["permissions"]:
        notes.append("declares All files access, which Google Play restricts")
    said = "; ".join(faults) if faults else f"{facts['natives']} native files, all arm64 and fit for 16 KB pages; minSdk {facts['min_sdk']}"
    return ("fail" if faults else "pass"), said + ("" if not notes else ". Note: " + "; ".join(notes)), facts


def webview_broken(run: Run) -> bool:
    """After the app's page process ended: does Android's own HTML Viewer lose its page process too, on a page of one word?"""
    device, page = run.device, "/sdcard/Download/aee-page.html"

    def ended() -> bool:
        return "Renderer process" in device.shell("logcat -d -s chromium:E")

    if not ended():
        return False
    run.kill()
    device.shell(f"logcat -c; echo page > {page}")
    device.shell(f"am start -n com.android.htmlviewer/.HTMLViewerActivity -a android.intent.action.VIEW -d file://{page} -t text/html")
    broken = bool(device.wait(ended, 30))
    device.shell(f"am force-stop com.android.htmlviewer; rm -f {page}")
    return broken


@check("start", "Installs and starts")
def start(run: Run):
    taken, said = run.device.install(run.apk)
    if not taken:
        if "INSTALL_" in said:
            return "fail", f"Android refused the APK: {said[-300:]}", {}
        return "unknown", f"the APK could not be put on the device: {said[-300:]}", {}
    run.device.shell(f"pm clear {run.profile['package']}")
    run.device.shell("logcat -c; logcat -b crash -c")
    began = time.monotonic()
    run.launch()
    up = run.ready(300)
    seconds = round(time.monotonic() - began, 1)
    crash = run.crash()
    run.device.picture(run.out / "start.png")
    if up:
        run.started = True
        return "pass", f"the window was ready {seconds} s after the first launch", {"seconds": seconds, "address": run.page.address}
    alive = run.page.pid()
    if webview_broken(run):
        return "unknown", "this device's WebView shows no page in any app: Android's own HTML Viewer fails the same way, so the window cannot be checked here", {}
    if crash:
        return "fail", f"it stopped: {crash}", {}
    if not alive:
        return "fail", "its process ended without a crash report", {}
    return "unknown", f"the window was not ready after {seconds} s and nothing crashed; start.png shows what was on the screen", {}


@check("window", "The window is drawn and has the right layout")
def window(run: Run):
    seen = run.page.run("""(() => { const c = document.createElement('canvas').getContext('webgl2'); const p = window.__FORM_PLATFORM__ || {};
      const out = {form: p.form, os: p.os, webgl2: !!c, wide: innerWidth, high: innerHeight, ratio: devicePixelRatio, agent: navigator.userAgent, text: document.body.innerText.length,
        over: document.documentElement.scrollWidth - innerWidth}; if (c) c.getExtension('WEBGL_lose_context')?.loseContext(); return out; })()""")
    seen["errors"] = run.page.errors[:10]
    run.device.picture(run.out / "window.png")
    faults = []
    if seen["os"] != "android" or seen["form"] != run.form:
        faults.append(f"the page was told {seen['os']}/{seen['form']}, not android/{run.form}")
    if not seen["webgl2"]:
        faults.append("the page gets no WebGL2")
    if seen["over"] > 1:
        faults.append(f"the page is {seen['over']} px wider than the screen")
    if seen["errors"]:
        faults.append(f"{len(seen['errors'])} script errors, the first: {seen['errors'][0][:160]}")
    webview = re.search(r"Chrome/([\d.]+)", seen["agent"])
    base = f"{seen['wide']} by {seen['high']}, {seen['form']} layout, WebView {webview.group(1) if webview else 'unknown'}"
    return ("fail" if faults else "pass"), "; ".join(faults) or base, seen


@check("open", "Opens a file handed over by another app")
def open_file(run: Run):
    sample = run.profile.get("open")
    if not sample:
        return "skip", "the app's profile names no sample file", {}
    device = run.device
    target = f"/storage/emulated/0/Download/{sample['name']}"
    with tempfile.TemporaryDirectory() as folder:
        local = Path(folder) / sample["name"]
        local.write_bytes(base64.b64decode(sample["base64"]) if "base64" in sample else sample["text"].encode())
        device.adb("push", str(local), target)
    device.shell(f"content call --uri content://media --method scan_file --arg {shlex.quote(target)}")

    def found():
        row = device.shell(f"content query --uri content://media/external/file --projection _id --where \"_display_name='{sample['name']}'\"")
        hit = re.search(r"_id=(\d+)", row)
        return hit.group(1) if hit else None

    number = device.wait(found, 10)
    if not number:
        return "unknown", "Android's media index did not list the sample file", {}
    # Android lets the shell user pass on the right to read a file, never root
    device.shell(("su shell " if device.rooted else "") + f"am start -a android.intent.action.VIEW -d content://media/external/file/{number} -t {sample['mime']} --grant-read-uri-permission -n {run.profile['package']}/{run.profile['activity']}")
    shown = run.page.until(sample["opened"], 30)
    device.picture(run.out / "open.png")
    if shown:
        return "pass", f"{sample['name']}, handed over with View, opened in the window", {}
    return "fail", f"{sample['name']} was handed over with View and did not show in the window within {round(30 * device.pace)} s", {}


def ask_export(run: Run, export: dict) -> str:
    """Drives one export up to the point where the system's sheet should open. Answers the notice that stood before."""
    for key in run.profile.get("dismiss", []):
        run.page.key(key)
    before = run.notice()
    if "before" not in export or run.page.run(export["before"]):
        for key in export.get("keys", []):
            run.page.key(key)
        if "run" in export:
            run.page.run(export["run"])
    if "wait" in export:
        run.page.until(export["wait"], 15)
    if "click" in export:
        run.page.run(f"({export['click']}).click()")
    return before


def one_export(run: Run, export: dict) -> tuple[str, str]:
    device, name = run.device, export["name"]
    had = device.shared(export["file"])
    before = ask_export(run, export)
    claim: list[str] = []

    def settled():
        if "documentsui" in device.focus():
            return "sheet"
        said = run.notice()
        if said and said != before:
            claim.append(said)
            return "notice"
        return ""

    first = device.wait(settled, export.get("seconds", 30))
    if first != "sheet":
        time.sleep(2)
        if device.sheet(3):
            first = "sheet"
    if first != "sheet":
        device.picture(run.out / f"export-{slug(name)}.png")
        if claim and run.claims(claim[-1]) and device.shared(export["file"]).keys() <= had.keys():
            return "fail", f"{name}: the window says \"{claim[-1]}\", no save sheet opened and no new {export['file']} is on the device"
        return "unknown", f"{name}: no save sheet opened" + (f"; the window says \"{claim[-1]}\"" if claim else " and the window says nothing")
    device.picture(run.out / f"export-{slug(name)}-sheet.png")
    device.back()
    device.wait(lambda: "documentsui" not in device.focus(), 10)
    time.sleep(1)
    after = run.notice()
    if after != before and run.claims(after):
        return "fail", f"{name}: the sheet was cancelled and the window says \"{after}\""
    ask_export(run, export)
    if not device.sheet(export.get("seconds", 30)):
        return "unknown", f"{name}: the sheet opened once and not a second time"
    chosen = device.sheet_save()
    if not chosen:
        device.picture(run.out / f"export-{slug(name)}-unpressed.png")
        device.back()
        return "unknown", f"{name}: the sheet's Save button could not be pressed"
    device.wait(lambda: "documentsui" not in device.focus(), 10)

    def arrived():
        new = {p: s for p, s in device.shared(export["file"]).items() if s > 0 and p not in had}
        return new or None

    new = device.wait(arrived, export.get("seconds", 30))
    said = run.notice()
    device.picture(run.out / f"export-{slug(name)}.png")
    if new:
        path, size = next(iter(new.items()))
        return "pass", f"{name}: {path} arrived with {size} bytes"
    if run.claims(said) and said != before:
        return "fail", f"{name}: the window says \"{said}\" and no file with bytes in it reached the device"
    if said and said != before:
        return "unknown", f"{name}: the sheet took a place and the app then declined, saying \"{said}\""
    return "fail", f"{name}: a place was chosen, no file arrived and the window says nothing"


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


@check("exports", "Exports reach the person's own storage")
def exports(run: Run):
    if not run.profile.get("exports"):
        return "skip", "the app's profile lists no export", {}
    rows = []
    for export in run.profile["exports"]:
        try:
            rows.append(one_export(run, export))
        except PageGone as problem:
            rows.append(("unknown", f"{export['name']}: {problem}"))
            if not run.page.attach(60):
                break
    return worst([s for s, _ in rows]), "; ".join(t for _, t in rows), {"exports": [{"state": s, "said": t} for s, t in rows]}


def worst(states: list[str]) -> str:
    return next((s for s in ("fail", "unknown", "pass") if s in states), "skip")


@check("settings", "Settings survive a restart")
def settings(run: Run):
    mark = f"kept-{int(time.time())}"
    before = run.page.run("({origin: location.origin, keys: Object.keys(localStorage)})")
    run.page.run(f"localStorage.setItem('formai.emulation', {json.dumps(mark)})")
    time.sleep(8)
    run.kill()
    time.sleep(2)
    run.launch()
    if not run.ready():
        return "unknown", "the window did not come back after the app was stopped", {}
    after = run.page.run("({origin: location.origin, mark: localStorage.getItem('formai.emulation'), keys: Object.keys(localStorage)})")
    facts = {"before": before, "after": after}
    moved = f"the window's address went from {before['origin']} to {after['origin']}"
    if after["mark"] == mark:
        return "pass", "a value the window kept was still there after a restart" + ("" if before["origin"] == after["origin"] else f", though {moved}"), facts
    return "fail", f"a value the window kept was gone after a restart: {moved}", facts


def seen_after(run: Run, limit: float) -> float | None:
    count = run.profile["change"]["count"]
    had = run.page.run(count)
    began = time.monotonic()
    run.page.run(f"({run.profile['change']['click']}).click()")
    return round(time.monotonic() - began, 1) if run.page.until(f"({count}) > {had}", limit, 0.2) else None


@check("background", "The window is live after a freeze in the background")
def background(run: Run):
    if "change" not in run.profile:
        return "skip", "the app's profile names no change to make", {}
    device, name, what = run.device, run.profile["package"], run.profile["change"]["name"]
    first = seen_after(run, 15)
    if first is None:
        return "fail", f"{what} did not show in the window even before the app was in the background", {}
    asleep = 90
    run.page.close()
    run.home_screen()
    time.sleep(3)
    renderer = (device.shell("ps -A -o NAME | grep webview | grep sandboxed").split() or [""])[0]
    frozen = [device.shell(f"am freeze --sticky {shlex.quote(n)} 2>&1").strip() for n in (name, renderer) if n]
    state = device.shell(f"dumpsys activity processes | grep -A 60 '{name}/' | grep -m1 -i frozen").strip()
    time.sleep(asleep)
    for n in (name, renderer):
        if n:
            device.shell(f"am unfreeze --sticky {shlex.quote(n)}")
    run.launch()
    if not run.page.attach(60):
        return "fail", f"the window did not answer after {asleep} s frozen in the background", {}
    facts = {"before_seconds": first, "freeze": frozen, "state": state, "frozen_seconds": asleep}
    again = seen_after(run, 15)
    device.picture(run.out / "background.png")
    facts["after_seconds"] = again
    if again is None:
        return "fail", f"after {asleep} s frozen, {what} did not show within {round(15 * device.pace)} s (before: {first} s)", facts
    return "pass", f"after {asleep} s frozen, {what} showed after {again} s (before: {first} s)", facts


@check("keyboard", "The keyboard stays open")
def keyboard(run: Run):
    device = run.device
    fields = ("[...document.querySelectorAll('input:not([type]), input[type=text], input[type=search], input[type=number], textarea')]"
              ".filter((e) => { const r = e.getBoundingClientRect(); const x = r.left + r.width / 2, y = r.top + r.height / 2; const at = document.elementFromPoint(x, y);"
              " return r.width > 8 && r.height > 8 && !e.disabled && !e.closest('[inert]') && at && (at === e || e.contains(at)); })")
    count = run.page.run(f"{fields}.length") or 0
    if not count:
        return "unknown", "no text field was on the screen", {}
    rows = []
    for index in range(min(count, 4)):
        run.page.run(f"window.__aeeField = {fields}[{index}]")
        about = run.page.run("window.__aeeField ? (window.__aeeField.getAttribute('aria-label') || window.__aeeField.placeholder || window.__aeeField.className) : ''")
        place = run.page.on_screen("window.__aeeField")
        if not place:
            continue
        device.tap(*place)
        up = device.wait(lambda: "mInputShown=true" in device.shell("dumpsys input_method | grep mInputShown"), 10)
        time.sleep(2 * min(device.pace, 4))
        still = "mInputShown=true" in device.shell("dumpsys input_method | grep mInputShown")
        kept = run.page.run("document.activeElement === window.__aeeField")
        inside = run.page.run("(() => { const r = window.__aeeField.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; })()")
        device.picture(run.out / f"keyboard-{index + 1}.png")
        rows.append({"field": about, "opened": bool(up), "stayed": still, "focus": kept, "visible": inside})
        if still:
            device.back()
            device.wait(lambda: "mInputShown=true" not in device.shell("dumpsys input_method | grep mInputShown"), 10)
        run.page.run("document.activeElement && document.activeElement.blur()")
    if not rows:
        return "unknown", "no text field could be tapped", {}
    lost = [r for r in rows if r["opened"] and not (r["stayed"] and r["focus"] and r["visible"])]
    if lost:
        return "fail", "; ".join(f"{r['field']}: the keyboard opened and " + ("closed" if not r["stayed"] else "the field lost the cursor" if not r["focus"] else "covers the field") for r in lost), {"fields": rows}
    shut = [r for r in rows if not r["opened"]]
    if shut:
        return "unknown", f"the keyboard did not open for {len(shut)} of {len(rows)} fields", {"fields": rows}
    return "pass", f"the keyboard opened and stayed for {len(rows)} fields, each still visible with its cursor", {"fields": rows}


@check("touch", "Controls fit a finger and do not overlap")
def touch(run: Run):
    code = """(() => { const list = [...document.querySelectorAll(%s)].filter((e) => { const r = e.getBoundingClientRect(); if (r.width < 4 || r.height < 4 || e.closest('[inert]')) return false;
      return [[.5, .5], [.2, .5], [.8, .5], [.5, .2], [.5, .8]].some(([h, v]) => { const x = r.left + r.width * h, y = r.top + r.height * v; if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) return false;
        const at = document.elementFromPoint(x, y); return !!at && (at === e || e.contains(at)); }); });
      const name = (e) => e.getAttribute('aria-label') || e.title || e.textContent.trim().slice(0, 30) || e.className; const box = list.map((e) => [e, e.getBoundingClientRect()]);
      const small = box.filter(([, r]) => Math.min(r.width, r.height) < %d).map(([e, r]) => `${name(e)} (${Math.round(r.width)} by ${Math.round(r.height)})`); const over = [];
      for (let i = 0; i < box.length; i++) for (let j = i + 1; j < box.length; j++) { const [a, p] = box[i], [b, q] = box[j]; if (a.contains(b) || b.contains(a)) continue;
        const w = Math.min(p.right, q.right) - Math.max(p.left, q.left), h = Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top); if (w > 4 && h > 4) over.push(`${name(a)} and ${name(b)}`); }
      return {controls: list.length, small, over}; })()""" % (json.dumps(run.profile["buttons"]), FINGER)
    seen = run.page.run(code)
    text = f"{seen['controls']} controls"
    small = f"{len(seen['small'])} are under {FINGER} px" + (f", such as {', '.join(seen['small'][:3])}" if seen["small"] else "")
    if seen["over"]:
        return "fail", f"{text}; {len(seen['over'])} pairs overlap, such as {seen['over'][0]}; {small}", seen
    if seen["small"]:
        return "fail", f"{text}; none overlap; {small}", seen
    return "pass", f"{text}, none under {FINGER} px and none overlapping", seen
