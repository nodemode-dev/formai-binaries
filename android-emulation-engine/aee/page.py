"""The app's window, driven through the WebView's own DevTools socket over adb.

A userdebug Android image lets DevTools into every WebView, so the APK under test is the released one, unchanged.
Standard library only: a small WebSocket client and the few DevTools calls the checks need.
"""

from __future__ import annotations

import base64
import json
import os
import re
import socket
import struct
import time
import urllib.request

from .device import Device

KEYS = {"Enter": (13, "\r"), "Escape": (27, ""), "Tab": (9, ""), "Backspace": (8, "")}
MODS = {"alt": 1, "ctrl": 2, "shift": 8}


class PageGone(Exception):
    """The window did not answer: closed, crashed or frozen."""


class Socket:
    def __init__(self, port: int, path: str, limit: float):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=limit)
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall((f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                           f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n").encode())
        head = b""
        while b"\r\n\r\n" not in head:
            block = self.sock.recv(4096)
            if not block:
                raise PageGone("DevTools closed the connection")
            head += block
        if b" 101 " not in head.split(b"\r\n", 1)[0]:
            raise PageGone(f"DevTools refused the connection: {head[:120]!r}")
        self.rest = head.split(b"\r\n\r\n", 1)[1]

    def send(self, text: str) -> None:
        body = text.encode()
        mask = os.urandom(4)
        size = len(body)
        head = b"\x81" + (bytes([0x80 | size]) if size < 126 else b"\xfe" + struct.pack(">H", size) if size < 65536 else b"\xff" + struct.pack(">Q", size))
        self.sock.sendall(head + mask + bytes(b ^ mask[i & 3] for i, b in enumerate(body)))

    def take(self, count: int) -> bytes:
        while len(self.rest) < count:
            block = self.sock.recv(65536)
            if not block:
                raise PageGone("DevTools closed the connection")
            self.rest += block
        out, self.rest = self.rest[:count], self.rest[count:]
        return out

    def receive(self, limit: float) -> str:
        self.sock.settimeout(max(0.05, limit))
        whole = b""
        while True:
            first, second = self.take(2)
            size = second & 0x7F
            if size == 126:
                size = struct.unpack(">H", self.take(2))[0]
            elif size == 127:
                size = struct.unpack(">Q", self.take(8))[0]
            body = self.take(size)
            code = first & 0x0F
            if code == 8:
                raise PageGone("DevTools closed the connection")
            if code in (9, 10):
                continue
            whole += body
            if first & 0x80:
                return whole.decode("utf-8", "replace")

    def close(self) -> None:
        self.sock.close()


class Page:
    def __init__(self, device: Device, package: str):
        self.device = device
        self.package = package
        self.socket: Socket | None = None
        self.serial = 0
        self.port = 0
        self.errors: list[str] = []
        self.address = ""

    def pid(self) -> str:
        return (self.device.shell(f"pidof {self.package}", limit=20).split() or [""])[0]

    def attach(self, limit: float) -> bool:
        self.close()
        return bool(self.device.wait(self._try, limit, 2))

    def _try(self) -> bool:
        pid = self.pid()
        if not pid or f"webview_devtools_remote_{pid}" not in self.device.shell("cat /proc/net/unix", limit=20):
            return False
        self.port = int(self.device.adb("forward", "tcp:0", f"localabstract:webview_devtools_remote_{pid}", limit=20).strip() or 0)
        if not self.port:
            return False
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json", timeout=15 * self.device.pace) as answer:
                pages = json.load(answer)
            page = next(p for p in pages if p.get("type") == "page" and p.get("url", "").startswith("http://127.0.0.1:"))
            self.address = page["url"]
            path = re.sub(r"^ws://[^/]+", "", page["webSocketDebuggerUrl"])
            self.socket = Socket(self.port, path, 15 * self.device.pace)
            self.call("Runtime.enable")
            self.call("Page.enable")
            return True
        except (OSError, ValueError, KeyError, StopIteration, PageGone):
            self.close()
            return False

    def close(self) -> None:
        if self.socket:
            self.socket.close()
        self.socket = None
        if self.port:
            self.device.adb("forward", "--remove", f"tcp:{self.port}", limit=20)
        self.port = 0

    def call(self, method: str, params: dict | None = None, limit: float = 20) -> dict:
        if not self.socket:
            raise PageGone("no DevTools connection")
        self.serial += 1
        mine = self.serial
        end = time.monotonic() + limit * self.device.pace
        try:
            self.socket.send(json.dumps({"id": mine, "method": method, "params": params or {}}))
            while time.monotonic() < end:
                said = json.loads(self.socket.receive(end - time.monotonic()))
                if said.get("id") == mine:
                    if "error" in said:
                        raise PageGone(said["error"].get("message", "DevTools error"))
                    return said.get("result", {})
                self.note(said)
        except OSError as problem:
            raise PageGone(f"the window did not answer {method}: {problem}") from problem
        raise PageGone(f"the window did not answer {method}")

    def note(self, said: dict) -> None:
        params = said.get("params", {})
        if said.get("method") == "Runtime.exceptionThrown":
            detail = params.get("exceptionDetails", {})
            self.errors.append((detail.get("exception", {}).get("description") or detail.get("text", ""))[:400])
        elif said.get("method") == "Runtime.consoleAPICalled" and params.get("type") == "error":
            self.errors.append(" ".join(str(a.get("value", a.get("description", ""))) for a in params.get("args", []))[:400])

    def run(self, code: str, limit: float = 20):
        got = self.call("Runtime.evaluate", {"expression": code, "returnByValue": True, "awaitPromise": True, "userGesture": True}, limit)
        if "exceptionDetails" in got:
            detail = got["exceptionDetails"]
            raise PageGone("the page threw: " + (detail.get("exception", {}).get("description") or detail.get("text", ""))[:300])
        return got.get("result", {}).get("value")

    def until(self, code: str, limit: float, every: float = 0.5):
        def test():
            try:
                return self.run(code)
            except PageGone:
                return None
        return self.device.wait(test, limit, every)

    def key(self, combo: str) -> None:
        parts = combo.split("+")
        mods = sum(MODS[p.lower()] for p in parts[:-1])
        name = parts[-1]
        if name in KEYS:
            code, text = KEYS[name]
            event = {"key": name, "code": name, "windowsVirtualKeyCode": code, "modifiers": mods}
            if text and not mods:
                event["text"] = text
        else:
            shown = name.upper() if mods & 8 else name.lower()
            event = {"key": shown, "code": f"Key{name.upper()}", "windowsVirtualKeyCode": ord(name.upper()), "modifiers": mods}
        self.call("Input.dispatchKeyEvent", {"type": "keyDown" if "text" in event else "rawKeyDown", **event})
        self.call("Input.dispatchKeyEvent", {"type": "keyUp", **{k: v for k, v in event.items() if k != "text"}})

    def on_screen(self, code: str) -> tuple[float, float] | None:
        """The middle of the element code answers, in the screen's own pixels, or None when it has no box on the page."""
        box = self.run(f"(() => {{ const e = {code}; if (!e) return null; const r = e.getBoundingClientRect(); const x = r.left + r.width / 2, y = r.top + r.height / 2;"
                       " return r.width && r.height && x > 0 && y > 0 && x < innerWidth && y < innerHeight ? [x, y, devicePixelRatio] : null; })()")
        if not box:
            return None
        frame = re.search(r"mFrame=\[(\d+),(\d+)\]", self.device.shell(f"dumpsys window windows | grep -A 40 '{self.package}/' | grep -m1 -o 'mFrame=.*'"))
        left, top = (int(frame.group(1)), int(frame.group(2))) if frame else (0, 0)
        insets = self.device.shell("dumpsys window displays | grep -m1 -oE 'statusBars.*frame=\\[[0-9]+,[0-9]+\\]\\[[0-9]+,[0-9]+\\]'")
        bar = re.search(r"frame=\[\d+,\d+\]\[\d+,(\d+)\]", insets)
        top = max(top, int(bar.group(1)) if bar else 0)
        x, y, ratio = box
        return left + x * ratio, top + y * ratio
