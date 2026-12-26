"""formlink: the Form apps on one computer see each other and hand work over. Standard library only.

    presence = formlink.announce("formpath", "FormPath", VERSION, "http://127.0.0.1:8420", [("vector", ["svg", "fpth"])], ["trace"])
    formlink.apps("vector")
    formlink.send("formdesign", "vector", [("logo.svg", svg)], "Logo", back={"app": "formpath", "document": "d1", "object": "n7"})
    for parcel in formlink.inbox("formpath"): ...
    with formlink.take("formpath", parcel.id) as taken: open_svg(taken.read(0))
"""

from .core import App, Presence, Taken, announce, apps, drop, held, inbox, release, send, take, withdraw
from .rules import (KINDS, MAX_BYTES, Accept, Back, Damaged, FileEntry, Full, Gone, LinkError, NotAccepted, Parcel, Refused, TooLarge, UnknownApp, Unsafe,
                    safe_name)

__version__ = "0.1.0"

__all__ = [
    "KINDS", "MAX_BYTES", "Accept", "App", "Back", "Damaged", "FileEntry", "Full", "Gone", "LinkError", "NotAccepted", "Parcel", "Presence", "Refused",
    "Taken", "TooLarge", "UnknownApp", "Unsafe", "announce", "apps", "drop", "held", "inbox", "release", "safe_name", "send", "take", "withdraw",
]
