import importlib.util
import os
import threading
from collections import OrderedDict

from . import store
from .catalog import Model
from .errors import NoModel, NoRuntime

KEEP = 2
MODULES = ("ctranslate2", "sentencepiece")
_lock = threading.Lock()
_loaded: "OrderedDict[str, Runner]" = OrderedDict()


def missing() -> list[str]:
    return [m for m in MODULES if importlib.util.find_spec(m) is None]


def versions() -> dict[str, str]:
    import ctranslate2
    import sentencepiece

    return {"ctranslate2": ctranslate2.__version__, "sentencepiece": sentencepiece.__version__}


def _threads() -> int:
    return max(1, min(8, (os.cpu_count() or 2) - 1))


class Runner:
    def __init__(self, model: Model, data_dir) -> None:
        import ctranslate2
        import sentencepiece

        self.model = model
        folder = str(store.model_dir(model, data_dir))
        self.translator = ctranslate2.Translator(folder, device="cpu", compute_type="int8", inter_threads=1, intra_threads=_threads())
        self.lock = threading.Lock()

        def pieces(name: str):
            return sentencepiece.SentencePieceProcessor(model_file=str(store.file_path(model, name, data_dir)))

        if model.id.startswith("m2m100"):
            self.family = "m2m100"
            self.source_sp = self.target_sp = pieces("sentencepiece.bpe.model")
        else:
            self.family = "marian"
            self.source_sp = pieces("source.spm")
            self.target_sp = pieces("target.spm")

    def run(self, sentences: list[str], src: str, tgt: str, wordings: int = 1, forbid: list[str] | None = None) -> list[list[str]]:
        if not sentences:
            return []
        tokens = [self.source_sp.encode(s, out_type=str) + ["</s>"] for s in sentences]
        prefix = None
        if self.family == "m2m100":
            tokens = [[f"__{src}__"] + t for t in tokens]
            prefix = [[f"__{tgt}__"]] * len(tokens)
        wordings = max(1, wordings)
        more = {}
        if forbid:
            more["suppress_sequences"] = [self.target_sp.encode(word, out_type=str) for word in forbid]
        with self.lock:
            results = self.translator.translate_batch(
                tokens, target_prefix=prefix, beam_size=max(4, wordings), num_hypotheses=wordings,
                max_decoding_length=512, repetition_penalty=1.1, **more,
            )
        out: list[list[str]] = []
        for r in results:
            texts: list[str] = []
            for h in r.hypotheses:
                if self.family == "m2m100" and h and h[0].startswith("__") and h[0].endswith("__"):
                    h = h[1:]
                text = self.target_sp.decode(h).strip()
                if text and text not in texts:
                    texts.append(text)
            out.append(texts or [""])
        return out


def runner(model: Model, data_dir) -> Runner:
    if not store.installed(model, data_dir):
        raise NoModel(f"{model.title} is not installed.", models=[model.id])
    gone = missing()
    if gone:
        raise NoRuntime(f"The translation runtime is not installed ({', '.join(gone)}).", missing=gone)
    key = str(store.model_dir(model, data_dir))
    with _lock:
        found = _loaded.get(key)
        if found is not None:
            _loaded.move_to_end(key)
            return found
    made = Runner(model, data_dir)
    with _lock:
        _loaded[key] = made
        while len(_loaded) > KEEP:
            _loaded.popitem(last=False)
    return made


def unload(model: Model, data_dir) -> None:
    with _lock:
        _loaded.pop(str(store.model_dir(model, data_dir)), None)


def loaded() -> list[str]:
    with _lock:
        return [r.model.id for r in _loaded.values()]
