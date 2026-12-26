# formtranslate

Translation on the person's own computer, for the Form apps. It is a Python package under Apache-2.0: the engine and models FormLingo uses, a worker program for apps that are not Python, and the translation memory, terms, exchange files and checks (`SPEC.md`). No text leaves the computer. The only thing it fetches is a model, when a person asks for one.

FormPDF imports it. form.md runs the worker.

| Tag | Assets |
| --- | --- |
| `formtranslate-<version>` | `formtranslate-<version>.tar` (source), its record and `SHA256SUMS` |
| `formtranslate-worker-<version>` | `formtranslate-worker-<version>-<triple>.tar.gz` for each platform, `formtranslate-worker-licence.json` (the record), `formtranslate-worker.json` (the record an app ships) and `SHA256SUMS` |

A published tag is never replaced. A change goes out as a new version.

## Layout

| Path | What it is |
| --- | --- |
| `formtranslate/engine.py` | the calls an app makes |
| `formtranslate/worker.py` | the same calls over stdin and stdout |
| `formtranslate/ct2.py`, `route.py`, `segment.py`, `detect.py` | running a model, choosing one, cutting text into sentences, guessing a language |
| `formtranslate/marks.py`, `wanted.py` | placeholders and terms during machine translation |
| `formtranslate/catalog.py`, `pins.json`, `download.py`, `store.py` | the models, their pinned files, the download, the folder on disk |
| `formtranslate/memory.py`, `terms.py`, `exchange.py`, `checks.py` | translation memory, term base, exchange files, checks; see `SPEC.md` |
| `install/formtranslate.py` | the setup script an app copies |
| `pack.py`, `records/` | the source archive and its record |
| `build/worker.sh`, `tools/ftworker.py`, `templates/`, `licences/` | the worker programs: build, stage, record, pack |

## Use it from Python

1. Copy `install/formtranslate.py` to the app's `setup/`, and the record `records/formtranslate-<version>.json` to `backend/formtranslate.json`.
2. Run `python3 setup/formtranslate.py` in the app's install step. It checks the archive's SHA-256 and unpacks the package to `backend/vendor/formtranslate/`, which git ignores. `FORMTRANSLATE_ARCHIVE=/path/to/formtranslate-<version>.tar` uses a local archive.
3. Put `backend/vendor` on the path and install `requirements.txt` for machine translation. Everything else works without it.

```python
from formtranslate import engine

engine.install("opus-es-en", data_dir, progress=lambda done, total: ...)
engine.translate(["Haga clic en {1}Guardar{2}."], "es", "en", data_dir)
# [{"target": "Click {1}Save{2}.", "alternatives": [], "model": "opus-es-en", "from": "es", "placeholders": "kept"}]
```

| Call | Answer |
| --- | --- |
| `languages()` | `[{"code", "name", "native"}]`, 41 languages |
| `models(data_dir)` | one entry a model: `id`, `title`, `summary`, `licence`, `licenceUrl`, `size`, `source`, `pairs`, `languages`, `recommended`, `installed`, `onDisk` |
| `install(model_id, data_dir, progress=None, cancelled=None)` | downloads, checks and installs. A stopped download goes on where it was. Show the licence first: the call records that it was accepted |
| `remove(model_id, data_dir)` | `{"id", "installed": False, "freed"}` |
| `translate(segments, source, target, data_dir, alternatives=1, terms=None, progress=None, cancelled=None, prefer="")` | one answer a segment, in order |
| `split(text)` | `[{"kind", "text", "after"}]`. `kind` is `sentence`, or `space` for white space the text starts with. Every `text` and `after` in a row give the text back exactly |
| `detect(text)` | `{"language", "confidence", "candidates"}`, a guess |
| `status(data_dir)` | `ready`, and `message` says what is missing when it is not |

`source` may be `auto`. `cancelled` is a function that says True when the person stopped the work; it is asked before every batch, and the call then raises `Cancelled`. `progress` gets the segments that are done and all of them. Every error is a `TranslateError` whose text can be shown to a person, with a `code`: `bad-request`, `no-model` (with `models`, the ones that would do), `no-runtime`, `cancelled` or `failed`.

### An answer

| Key | Meaning |
| --- | --- |
| `target` | the translation. White space, line breaks, and text without letters stay as they were |
| `alternatives` | other wordings. `alternatives=3` asks for three wordings, the best one counted, so at most two are here. The most is 5 |
| `model` | the model, two with `+` when it went through English, empty when nothing had to be translated |
| `from` | the source language |
| `placeholders` | only when the segment has some; see below |
| `terms` | only when a term is in the segment; see below |

### Placeholders

`{1}`, `{2}` and so on are never lost, changed or doubled. `placeholders` is `kept` when the whole sentence was translated with them in it. It is `apart` when no model wording kept them: the text between them was then translated piece by piece, so the words are right and the sentence may not be. Show that one to a person.

### Terms

`terms` is a term base (`formtranslate.terms.Terms`) or a list of `{"source", "target", "status"}`, `status` being `preferred`, `allowed` or `forbidden`. The models have no switch that forces a word, so the engine picks the wording that has the term, asks again with the term put into the sentence, and tells the model not to write a forbidden word. Then it looks: every term found in a segment is in `terms` with `kept`, and `kept` is false when the model still did not do as asked.

### The models folder

Models are in `<data_dir>/models/<id>/`. `FORMTRANSLATE_MODELS_DIR` names another folder, so several apps can share one; it has the layout FormLingo uses. `FORMTRANSLATE_MODEL_HOST` names a mirror of the model site. The pinned hashes hold there too.

| Model | Size | Good for |
| --- | --- | --- |
| `m2m100-418m` | 973 MB | any of the 41 languages to any other |
| `opus-es-en`, `opus-fr-en`, `opus-de-en`, `opus-it-en`, `opus-ja-en`, `opus-en-de` | about 155 MB each | one direction, about five times faster and usually more natural |

An installed OPUS-MT model for the exact direction is used first, then M2M100, then two steps through English.

## Use it from any program

Run `python -m formtranslate.worker --data DIR`, or the program from a worker archive, `formtranslate-worker --data DIR`. It reads one JSON object a line and answers with one a line. It opens no port and starts no other process.

```
> {"id":1,"method":"translate","params":{"segments":["Buenos días."],"source":"es","target":"en"}}
< {"event":"progress","id":1,"method":"translate","done":1,"total":1}
< {"id":1,"result":[{"target":"Good morning.","alternatives":[],"model":"opus-es-en","from":"es"}]}
```

`--check` loads the runtime, prints its versions and ends.

| Method | `params` | `result` |
| --- | --- | --- |
| `status`, `languages`, `models` | none | as above |
| `install`, `remove` | `model` | as above; the progress of `install` is in bytes |
| `split`, `detect` | `text` | as above |
| `translate` | `segments`, `source`, `target`, `alternatives`, `terms` | as above |
| `cancel` | `id`, the request to stop | `{"cancelled": true}`; the stopped request answers with the error `cancelled` |

- An error is `{"id", "error": {"message", "code"}}`. A line that is not a request is answered with `"id": null` where it has no id, and the worker goes on.
- `translate` and `install` each run one at a time, beside each other. Everything else answers at once, also while they run.
- Only answers are on stdout. What the libraries print goes to stderr.
- When stdin closes, the worker stops what it is doing and ends. A download it had begun goes on at the next `install`.

## Build a worker

```
formtranslate/build/worker.sh x86_64-unknown-linux-gnu
python3 formtranslate/tools/ftworker.py stage --triple x86_64-unknown-linux-gnu --built DIR --out STAGE
python3 formtranslate/tools/ftworker.py record --triple x86_64-unknown-linux-gnu --stage STAGE/<folder>
python3 formtranslate/tools/ftworker.py pack --stage-root STAGE --out OUT
```

PyInstaller freezes for the system it runs on, so each platform is built on its own runner by the `formtranslate-worker` workflow: Linux x86_64, macOS on Apple silicon and Intel, Windows x86_64. There is no Android build: ctranslate2 has no wheel for it.

## Cutting a new version

1. Change the source. Set `VERSION` in `formtranslate/version.py`. Log the reason in `HASHOUT_LOG.md`.
2. Commit, run `python3 formtranslate/pack.py`, and commit the record last as `chore(release): formtranslate <version>`.
3. After the merge, push the tag `formtranslate-<version>`. The workflow checks the record against a fresh pack, refuses a release that exists, and publishes.
4. For the worker programs, run the `formtranslate-worker` workflow by hand on main. It publishes `formtranslate-worker-<version>`.
5. Put the records into the apps through pull requests.
