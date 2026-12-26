class TranslateError(RuntimeError):
    code = "failed"

    def __init__(self, message: str, **more) -> None:
        super().__init__(message)
        self.more = more


class BadRequest(TranslateError):
    code = "bad-request"


class NoModel(TranslateError):
    code = "no-model"


class NoRuntime(TranslateError):
    code = "no-runtime"


class Cancelled(TranslateError):
    code = "cancelled"

    def __init__(self, message: str = "Stopped.", **more) -> None:
        super().__init__(message, **more)
