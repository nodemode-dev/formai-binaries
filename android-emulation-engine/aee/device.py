"""One emulated (or attached) Android device: boot, adb, files, screenshots, the system's own save sheet."""

from __future__ import annotations

import os
import re
import shlex
import shutil
import signal
import subprocess
import time
import xml.etree.ElementTree as ET
from pathlib import Path

from .sdk import Stop, config, home, say, sdk_root, tool

SOFTWARE_PACE = 10.0
READY = "formai-ready"


def has_kvm() -> bool:
    return os.access("/dev/kvm", os.R_OK | os.W_OK)


class Device:
    def __init__(self, serial: str, pace: float = 1.0, process: subprocess.Popen | None = None):
        self.serial = serial
        self.pace = pace
        self.process = process
        self.rooted = False

    def adb(self, *args: str, limit: float = 60, check: bool = False) -> str:
        try:
            done = subprocess.run([str(tool("adb")), "-s", self.serial, *args], capture_output=True, text=True, errors="replace", timeout=limit * max(1.0, self.pace / 3))
        except subprocess.TimeoutExpired:
            if check:
                raise Stop(f"adb {' '.join(args[:3])} gave no answer in time")
            return ""
        if check and done.returncode:
            raise Stop(f"adb {' '.join(args[:3])} failed: {(done.stderr or done.stdout).strip()[-400:]}")
        return done.stdout.replace("\r\n", "\n")

    def install(self, apk: Path) -> tuple[bool, str]:
        """Whether Android took the APK, and adb's or Android's reason when it did not."""
        said = "adb gave no answer in time"
        for attempt in range(2):
            try:
                done = subprocess.run([str(tool("adb")), "-s", self.serial, "install", "-r", "-g", str(apk)], capture_output=True, text=True, errors="replace", timeout=300 * max(1.0, self.pace / 3))
            except subprocess.TimeoutExpired:
                continue
            said = " ".join(line.strip() for line in (done.stdout + "\n" + done.stderr).splitlines() if line.strip() and "Performing" not in line)
            if done.returncode == 0 and "Success" in said:
                return True, said
            if "INSTALL_" in said:
                return False, said
            time.sleep(10 * self.pace / 2)
        return False, said

    def shell(self, command: str, limit: float = 60) -> str:
        return self.adb("shell", command, limit=limit)

    def prop(self, name: str) -> str:
        return self.shell(f"getprop {name}", limit=20).strip()

    def wait(self, test, limit: float, every: float = 1.0):
        end = time.monotonic() + limit * self.pace
        while True:
            found = test()
            if found or time.monotonic() > end:
                return found
            time.sleep(every)

    def emulated(self) -> bool:
        return self.prop("ro.hardware") == "ranchu"

    def form(self) -> str:
        sizes = re.findall(r"(\d+)x(\d+)", self.shell("wm size"))
        densities = re.findall(r"density: (\d+)", self.shell("wm density"))
        if not sizes or not densities:
            raise Stop(f"{self.serial} does not say how large its screen is; add --device tablet or --device phone")
        return "tablet" if min(map(int, sizes[-1])) * 160 / int(densities[-1]) >= 600 else "phone"

    def root(self) -> bool:
        if self.prop("ro.debuggable") != "1":
            return False
        if self.shell("id -u").strip() != "0":
            self.adb("root")
            time.sleep(2)
            self.adb("wait-for-device")
        self.rooted = bool(self.wait(lambda: self.shell("id -u").strip() == "0", 15))
        return self.rooted

    def quiet(self) -> None:
        packages = " ".join(config()["quiet"])
        self.shell(f"for p in {packages}; do pm disable-user --user 0 $p; done", limit=240)
        self.shell("settings put global window_animation_scale 0; settings put global transition_animation_scale 0; "
                   "settings put global animator_duration_scale 0; settings put system screen_off_timeout 86400000; "
                   "settings put secure show_ime_with_hard_keyboard 1; settings put secure immersive_mode_confirmations confirmed; "
                   "settings put global hide_error_dialogs 1; svc power stayon true; input keyevent 82; wm dismiss-keyguard", limit=120)

    def picture(self, target: Path) -> Path | None:
        target.parent.mkdir(parents=True, exist_ok=True)
        try:
            done = subprocess.run([str(tool("adb")), "-s", self.serial, "exec-out", "screencap", "-p"], capture_output=True, timeout=60 * max(1.0, self.pace / 3))
        except subprocess.TimeoutExpired:
            return None
        if not done.stdout.startswith(b"\x89PNG"):
            return None
        target.write_bytes(done.stdout)
        return target

    def screen(self) -> list[dict]:
        self.shell("rm -f /data/local/tmp/aee-window.xml; uiautomator dump /data/local/tmp/aee-window.xml", limit=60)
        text = self.shell("cat /data/local/tmp/aee-window.xml")
        start = text.find("<?xml")
        if start < 0:
            return []
        try:
            tree = ET.fromstring(text[start:].strip())
        except ET.ParseError:
            return []
        rows = []
        for node in tree.iter("node"):
            box = re.fullmatch(r"\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]", node.get("bounds", ""))
            if box:
                left, top, right, bottom = map(int, box.groups())
                rows.append({"id": node.get("resource-id", ""), "text": node.get("text", ""), "package": node.get("package", ""), "class": node.get("class", ""),
                             "about": node.get("content-desc", ""), "enabled": node.get("enabled") == "true", "at": ((left + right) // 2, (top + bottom) // 2)})
        return rows

    def tap(self, x: float, y: float) -> None:
        self.shell(f"input tap {round(x)} {round(y)}")

    def focus(self) -> str:
        found = re.search(r"mCurrentFocus=Window\{\S+ \S+ ([^}\s]+)", self.shell("dumpsys window windows | grep mCurrentFocus; dumpsys window displays | grep mCurrentFocus"))
        return found.group(1) if found else ""

    def sheet(self, limit: float = 30) -> bool:
        return bool(self.wait(lambda: "documentsui" in self.focus(), limit))

    def sheet_save(self) -> str:
        rows: list[dict] = []

        def button():
            rows[:] = self.screen()
            return next((r for r in rows if r["id"] == "android:id/button1" and r["enabled"] and "documentsui" in r["package"]), None)

        found = self.wait(button, 30)
        if not found:
            return ""
        name = next((r["text"] for r in rows if r["id"] == "android:id/title" and r["class"].endswith("EditText")), "")
        self.tap(*found["at"])
        return name or "(name not read)"

    def back(self) -> None:
        self.shell("input keyevent 4")

    def shared(self, pattern: str) -> dict[str, int]:
        listing = self.shell(f"find /sdcard/Download /sdcard/Documents -type f -name {shlex.quote(pattern)} -exec stat -c '%s %n' {{}} + 2>/dev/null")
        found = {}
        for line in listing.splitlines():
            size, _, path = line.partition(" ")
            if size.isdigit():
                found[path] = int(size)
        return found

    def stop(self) -> None:
        if self.process is None:
            return
        self.adb("emu", "kill", limit=10)
        try:
            self.process.wait(30)
        except subprocess.TimeoutExpired:
            os.killpg(self.process.pid, signal.SIGKILL)


def write_avd(name: str, shape: dict, image: dict, cores: int, memory: int) -> Path:
    base = home() / "avd"
    folder = base / f"{name}.avd"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    (base / f"{name}.ini").write_text(f"avd.ini.encoding=UTF-8\npath={folder}\ntarget=android-{image['api']}\n", encoding="utf-8")
    wide = shape["width"] > shape["height"]
    lines = {
        "AvdId": name, "avd.ini.displayname": name, "avd.ini.encoding": "UTF-8", "PlayStore.enabled": "no", "abi.type": "x86_64",
        "image.sysdir.1": image["folder"].rstrip("/") + "/", "tag.id": image["tag"], "tag.display": image["tag"],
        "hw.cpu.arch": "x86_64", "hw.cpu.ncore": cores, "hw.ramSize": f"{memory}M", "vm.heapSize": "512M", "disk.dataPartition.size": "6G",
        "hw.lcd.width": shape["width"], "hw.lcd.height": shape["height"], "hw.lcd.density": shape["density"], "hw.initialOrientation": "landscape" if wide else "portrait",
        "hw.gpu.enabled": "yes", "hw.gpu.mode": "swiftshader_indirect", "hw.keyboard": "no", "hw.mainKeys": "no", "hw.camera.back": "none", "hw.camera.front": "none",
        "hw.audioInput": "no", "hw.audioOutput": "no", "hw.sdCard": "no", "showDeviceFrame": "no", "skin.name": f"{shape['width']}x{shape['height']}", "skin.path": f"{shape['width']}x{shape['height']}",
    }
    (folder / "config.ini").write_text("".join(f"{k}={v}\n" for k, v in lines.items()), encoding="utf-8")
    return base


def boot(shape_name: str, api: str, accel: str, logs: Path, port: int = 5580, fresh: bool = False) -> Device:
    settings = config()
    shape = settings["devices"].get(shape_name) or _missing("device", shape_name)
    image_name = f"image-{api}"
    image = settings["packages"].get(image_name) or _missing("system image", image_name)
    if accel == "auto":
        accel = "kvm" if has_kvm() else "software"
    if accel == "kvm" and not has_kvm():
        raise Stop("/dev/kvm cannot be opened here; use --accel software, which is about ten times slower")
    serial = f"emulator-{port}"
    if any(row.split()[:1] == [serial] for row in Device(serial).adb("devices").splitlines()):
        raise Stop(f"{serial} is already running. Check on it with --attach {serial}, or shut it down first with: adb -s {serial} emu kill")
    cores = max(2, min(4, os.cpu_count() or 2))
    memory = 4096 if accel == "kvm" else 2560
    name = f"formai-{shape_name}-{api}"
    base = home() / "avd"
    mark = base / f"{name}.avd" / READY
    kept = accel == "software" and not fresh and mark.is_file() and mark.read_text(encoding="utf-8").strip() == image["sha256"]
    if not kept:
        write_avd(name, shape, image, cores, memory)
    logs.mkdir(parents=True, exist_ok=True)
    env = {**os.environ, "ANDROID_SDK_ROOT": str(sdk_root()), "ANDROID_HOME": str(sdk_root()), "ANDROID_AVD_HOME": str(base)}
    line = [str(tool("emulator")), "-avd", name, "-port", str(port), "-no-window", "-no-audio", "-no-boot-anim", "-no-metrics", "-no-sim",
            "-no-snapshot", "-skip-adb-auth", "-gpu", "swiftshader_indirect", "-timezone", "America/New_York", "-cores", str(cores), "-memory", str(memory)]
    if accel == "software":
        env["ANDROID_I_WANT_MY_TCG"] = "yes"
        line += ["-accel", "off", "-qemu", "-tb-size", "768"]
    say(f"booting {'the kept ' if kept else ''}{shape_name} (API {api}, {accel})")
    with (logs / "emulator.log").open("wb") as out:
        process = subprocess.Popen(line, env=env, stdout=out, stderr=subprocess.STDOUT, start_new_session=True)
    device = Device(f"emulator-{port}", SOFTWARE_PACE if accel == "software" else 1.0, process)
    began = time.monotonic()
    limit = 1800 if accel == "software" else 300
    while device.prop("sys.boot_completed") != "1":
        if process.poll() is not None:
            tail = (logs / "emulator.log").read_text(errors="replace").strip().splitlines()[-4:]
            raise Stop("the emulator ended before Android was up: " + " / ".join(tail))
        if time.monotonic() - began > limit:
            device.stop()
            raise Stop(f"Android was not up after {limit // 60} minutes; {logs / 'emulator.log'} says how far it came")
        time.sleep(3)
    say(f"Android is up after {round(time.monotonic() - began)} s")
    if device.root() and not kept:
        device.quiet()
        mark.write_text(image["sha256"] + "\n", encoding="utf-8")
    device.shell("svc bluetooth disable")
    return device


def _missing(what: str, name: str):
    raise Stop(f"engine.json has no {what} {name}")
