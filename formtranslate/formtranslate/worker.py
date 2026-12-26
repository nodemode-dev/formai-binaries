import argparse
import json
import os
import queue
import sys
import threading

MAX_LINE = 64 * 1024 * 1024


def _own_pipes():
    sys.stdout.flush()
    incoming, outgoing = os.dup(0), os.dup(1)
    if os.name == "nt":
        import msvcrt
        msvcrt.setmode(incoming, os.O_BINARY)
        msvcrt.setmode(outgoing, os.O_BINARY)
    empty = os.open(os.devnull, os.O_RDONLY)
    os.dup2(empty, 0)
    os.close(empty)
    os.dup2(2, 1)
    sys.stdout = sys.stderr
    return os.fdopen(incoming, "rb"), os.fdopen(outgoing, "wb", buffering=0)


class Worker:
    QUEUES = {"translate": "translate", "install": "models", "remove": "models"}
    METHODS = ("status", "languages", "models", "install", "remove", "split", "detect", "translate", "cancel")

    def __init__(self, incoming, outgoing, data_dir: str) -> None:
        self.incoming = incoming
        self.outgoing = outgoing
        self.data_dir = data_dir
        self.write_lock = threading.Lock()
        self.jobs: dict[str, threading.Event] = {}
        self.jobs_lock = threading.Lock()
        self.queues = {name: queue.Queue() for name in set(self.QUEUES.values())}

    def say(self, message: dict) -> None:
        data = (json.dumps(message, ensure_ascii=True, separators=(",", ":")) + "\n").encode("ascii")
        with self.write_lock:
            try:
                view = memoryview(data)
                while view:
                    view = view[self.outgoing.write(view):]
            except (OSError, ValueError):
                os._exit(0)

    def fail(self, rid, err: Exception) -> None:
        from .errors import TranslateError

        if isinstance(err, TranslateError):
            error = {"message": str(err), "code": err.code, **err.more}
        else:
            print(f"formtranslate worker: {type(err).__name__}: {err}", file=sys.stderr, flush=True)
            error = {"message": f"The translator failed: {err or type(err).__name__}.", "code": "failed"}
        self.say({"id": rid, "error": error})

    def lines(self):
        while True:
            line = self.incoming.readline(MAX_LINE + 1)
            if not line:
                return
            if len(line) > MAX_LINE and not line.endswith(b"\n"):
                while line and not line.endswith(b"\n"):
                    line = self.incoming.readline(MAX_LINE)
                yield None
                continue
            if line.strip():
                yield line

    def parse(self, line: bytes | None) -> tuple[object, str, dict]:
        from .errors import BadRequest

        if line is None:
            raise BadRequest("That line is longer than 64 MB, so it was skipped.")
        try:
            message = json.loads(line)
        except (ValueError, RecursionError):
            raise BadRequest("That line is not JSON, so it was skipped.") from None
        if not isinstance(message, dict):
            raise BadRequest("A request is one JSON object per line.")
        rid = message.get("id")
        if isinstance(rid, bool) or not isinstance(rid, (int, str)):
            raise BadRequest("A request needs an id, a number or a text.")
        method, params = message.get("method"), message.get("params")
        if params is None:
            params = {}
        if method not in self.METHODS:
            raise BadRequest(f"There is no method {method!r}; the methods are {', '.join(self.METHODS)}.", request=rid)
        if not isinstance(params, dict):
            raise BadRequest("params must be a JSON object.", request=rid)
        return rid, method, params

    @staticmethod
    def key(rid) -> str:
        return json.dumps(rid)

    def call(self, rid, method: str, params: dict, cancelled=None):
        from . import engine
        from .errors import BadRequest

        def text(name: str) -> str:
            value = params.get(name)
            if not isinstance(value, str) or not value:
                raise BadRequest(f"{method} needs {name}, a text.")
            return value

        def progress(done: int, total: int) -> None:
            self.say({"event": "progress", "id": rid, "method": method, "done": done, "total": total})

        if method == "status":
            return engine.status(self.data_dir)
        if method == "languages":
            return engine.languages()
        if method == "models":
            return engine.models(self.data_dir)
        if method == "split":
            return engine.split(params["text"] if isinstance(params.get("text"), str) else text("text"))
        if method == "detect":
            return engine.detect(text("text"))
        if method == "install":
            return engine.install(text("model"), self.data_dir, progress, cancelled=cancelled)
        if method == "remove":
            return engine.remove(text("model"), self.data_dir)
        return engine.translate(
            params.get("segments"), text("source"), text("target"), self.data_dir, alternatives=params.get("alternatives", 1),
            terms=params.get("terms"), progress=progress, cancelled=cancelled,
        )

    def cancel(self, params: dict) -> dict:
        with self.jobs_lock:
            event = self.jobs.get(self.key(params.get("id")))
        if event:
            event.set()
        return {"cancelled": event is not None}

    def serve(self, jobs: queue.Queue) -> None:
        from .errors import Cancelled

        while True:
            job = jobs.get()
            if job is None:
                return
            rid, method, params, event = job
            answer = err = None
            try:
                if event.is_set():
                    raise Cancelled()
                answer = self.call(rid, method, params, event.is_set)
            except Exception as caught:
                err = caught
            with self.jobs_lock:
                self.jobs.pop(self.key(rid), None)
            if err is None:
                self.say({"id": rid, "result": answer})
            else:
                self.fail(rid, err)

    def take(self, line: bytes | None) -> None:
        from .errors import BadRequest

        rid = None
        try:
            try:
                rid, method, params = self.parse(line)
            except BadRequest as err:
                rid = err.more.pop("request", None)
                raise
            if method == "cancel":
                self.say({"id": rid, "result": self.cancel(params)})
            elif method in self.QUEUES:
                event = threading.Event()
                with self.jobs_lock:
                    if self.key(rid) in self.jobs:
                        raise BadRequest(f"Request {rid} is still running; give each request its own id.")
                    self.jobs[self.key(rid)] = event
                self.queues[self.QUEUES[method]].put((rid, method, params, event))
            else:
                self.say({"id": rid, "result": self.call(rid, method, params)})
        except Exception as err:
            self.fail(rid, err)

    def run(self) -> int:
        threads = [threading.Thread(target=self.serve, args=(jobs,), name=name, daemon=True) for name, jobs in self.queues.items()]
        for thread in threads:
            thread.start()
        for line in self.lines():
            self.take(line)
        with self.jobs_lock:
            for event in self.jobs.values():
                event.set()
        for jobs in self.queues.values():
            jobs.put(None)
        for thread in threads:
            thread.join(timeout=5)
        return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="formtranslate-worker", description="Translate for a Form app: one JSON object per line on stdin and stdout. It opens no port.")
    parser.add_argument("--data", metavar="DIR", help="the folder that holds the models")
    parser.add_argument("--check", action="store_true", help="load the translation runtime, say its versions and end")
    parser.add_argument("--version", action="version", version=_version())
    args = parser.parse_args(argv)
    if args.check:
        from . import ct2

        print(", ".join(f"{name} {found}" for name, found in ct2.versions().items()))
        return 0
    if not args.data:
        parser.error("--data DIR is needed")
    incoming, outgoing = _own_pipes()
    code = Worker(incoming, outgoing, args.data).run()
    sys.stderr.flush()
    os._exit(code)


def _version() -> str:
    from .version import VERSION

    return VERSION


if __name__ == "__main__":
    main()
