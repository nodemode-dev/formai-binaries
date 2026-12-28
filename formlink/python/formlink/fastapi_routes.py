"""The routes an app's own window uses. The app mounts them behind its own guard:

    from formlink.fastapi_routes import router
    app.include_router(router("formpath", guard=window_only))

`guard` is a FastAPI dependency that raises when the caller is not this app's window. It runs before a body is read."""

from __future__ import annotations

import ipaddress
import json
import logging
from collections.abc import Callable
from functools import wraps
from typing import Any

from fastapi import APIRouter, Depends, HTTPException, Request
from fastapi.concurrency import run_in_threadpool
from fastapi.responses import FileResponse, JSONResponse
from starlette.datastructures import UploadFile
from starlette.exceptions import HTTPException as StarletteHTTPException

from . import core, rules
from .rules import LinkError, Parcel, Refused

BODY_ROOM = 1024 * 1024
FIELD_MAX = 256 * 1024
PRIVATE = {"Cache-Control": "no-store", "X-Content-Type-Options": "nosniff"}


class Problem(JSONResponse):
    def __init__(self, status: int, code: str, detail: str) -> None:
        super().__init__({"detail": detail, "code": code}, status_code=status, headers=PRIVATE)


def _local(request: Request) -> None:
    host = request.client.host if request.client else ""
    try:
        address = ipaddress.ip_address(host.split("%", 1)[0])
    except ValueError:
        return
    if not (getattr(address, "ipv4_mapped", None) or address).is_loopback:
        raise HTTPException(403, "This answers this computer only")


def _said(work: Callable[[], Any]) -> Any:
    try:
        return JSONResponse(work(), headers=PRIVATE)
    except LinkError as err:
        return Problem(err.status, err.code, str(err))
    except OSError as err:
        logging.getLogger("formlink").warning("%s", err)
        return Problem(500, "disk", f"The shared folder could not be used: {err.strerror or 'an input or output error'}")


def _answers(work: Callable) -> Callable:
    @wraps(work)
    def run(*args, **kwargs):
        return _said(lambda: work(*args, **kwargs))
    return run


def seen(parcel: Parcel) -> dict:
    """A parcel as the window gets it: parcel.json's fields, each file's size, and whether it is an answer."""
    data = parcel.as_dict()
    del data["schema"]
    data["files"] = [{**f.as_dict(), "size": f.size} for f in parcel.files]
    data["returned"] = parcel.returned
    return data


async def _form(request: Request) -> tuple[dict, list[UploadFile]]:
    length = request.headers.get("content-length", "")
    if not (length.isascii() and length.isdigit()):
        raise HTTPException(411, "Say how large the parcel is")
    if len(length) > 12 or int(length) > rules.MAX_BYTES + BODY_ROOM:
        raise rules.TooLarge("a parcel holds at most 2 GB")
    if not request.headers.get("content-type", "").lower().startswith("multipart/form-data"):
        raise HTTPException(415, "Send multipart/form-data with the fields parcel and files")
    form = await request.form(max_files=rules.MAX_FILES, max_fields=1, max_part_size=FIELD_MAX)
    uploads = [f for f in form.getlist("files") if isinstance(f, UploadFile)]
    try:
        text = form.get("parcel")
        described = json.loads(text) if isinstance(text, str) else None
    except (ValueError, RecursionError):
        described = None
    if not isinstance(described, dict):
        raise Refused("the field parcel is not a JSON object")
    named = described.get("files")
    if not isinstance(named, list) or len(named) != len(uploads) or not all(isinstance(n, dict) for n in named):
        raise Refused("the field parcel does not name every file")
    return described, uploads


def router(app: str, guard: Callable, *, prefix: str = "/api/link") -> APIRouter:
    """The routes for the app with this id. `guard` is required; there is no open form of these routes."""
    rules.app_id(app)
    if not callable(guard):
        raise TypeError("formlink's routes need the app's own guard")
    routes = APIRouter(prefix=prefix, dependencies=[Depends(_local), Depends(guard)], tags=["link"])

    async def dispatch(request: Request, answer: bool):
        try:
            described, uploads = await _form(request)
            back = rules.back_of(described.get("back"))
            if answer and (back is None or back.app == app):
                raise Refused("an answer needs back, the other app's object")
            if not answer and back is not None and back.app != app:
                raise Refused("back names another app; an answer goes to /back")
            to = back.app if answer else described.get("to")
            files = [{"name": n.get("name"), "format": n.get("format"), "data": u.file} for n, u in zip(described["files"], uploads)]
        except LinkError as err:
            return Problem(err.status, err.code, str(err))
        except StarletteHTTPException as err:
            return Problem(err.status_code, "request", str(err.detail))
        return await run_in_threadpool(_said, lambda: {"id": core.send(to, described.get("kind"), files, described.get("title") or "", back, sender=app), "to": to})

    @routes.get("/apps")
    @_answers
    def list_apps(kind: str | None = None, format: str | None = None):
        return {"apps": [a.as_dict() for a in core.apps(kind, format) if a.app != app]}

    @routes.post("/send")
    async def send(request: Request):
        return await dispatch(request, answer=False)

    @routes.post("/back")
    async def send_back(request: Request):
        return await dispatch(request, answer=True)

    @routes.get("/inbox")
    @_answers
    def list_inbox():
        return {"parcels": [seen(p) for p in core.inbox(app)]}

    @routes.post("/inbox/{id}/take")
    @_answers
    def take(id: str):
        return seen(core.take(app, id))

    @routes.get("/inbox/{id}/files/{index}")
    def file(id: str, index: int):
        try:
            taken = core.held(app, id)
            if not 0 <= index < len(taken.files):
                raise rules.Gone("no such file in the parcel")
        except LinkError as err:
            return Problem(err.status, err.code, str(err))
        return FileResponse(taken.path(index), media_type="application/octet-stream", filename=taken.files[index].name, headers=PRIVATE)

    @routes.post("/inbox/{id}/release")
    @_answers
    def release(id: str):
        return {"released": core.release(app, id)}

    @routes.delete("/inbox/{id}")
    @_answers
    def remove(id: str):
        return {"removed": core.drop(app, id)}

    return routes
