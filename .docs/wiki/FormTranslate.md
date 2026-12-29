# formtranslate

Translation on the person's own computer, for the Form apps: FormLingo's engine and models as a Python package under Apache-2.0, a worker program for apps in other languages, and the translation memory, terms, exchange files and checks. FormPDF imports it, form.md runs the worker. `formtranslate/README.md` is the guide for an app and `formtranslate/SPEC.md` the shared rules of the memory, terms, files and checks.

## Layout

| Path | What lives there |
| --- | --- |
| `formtranslate/formtranslate/` | The package an app imports; `engine.py` has the calls, `worker.py` the program |
| `formtranslate/formtranslate/pins.json` | Every model file with its repository, revision, size and SHA-256 |
| `formtranslate/SPEC.md`, `formtranslate/vectors/` | The rules the Python and Go sides both follow, and their cases as data |
| `formtranslate/install/formtranslate.py` | The setup script an app copies |
| `formtranslate/pack.py`, `formtranslate/records/` | The source archive and the records |
| `formtranslate/build/engine.sh` | Builds CTranslate2 from its pinned source for x86_64, without Intel's libraries |
| `formtranslate/build/worker.sh`, `formtranslate/tools/ftworker.py` | Freeze the worker, and stage, record and pack it |
| `.github/workflows/formtranslate.yml` | Checks on pull requests; publishes the source on the tag |
| `.github/workflows/formtranslate-worker.yml` | Builds the worker for four platforms on pull requests and by hand; publishes on the tag |

## How a translation goes

1. A segment is cut into sentences. White space and line breaks are kept, and text without letters is left alone.
2. The model is an installed OPUS-MT one for the exact direction, then M2M100, then two steps through English.
3. `{1}` placeholders go through the model as they are. A wording that lost one is thrown away, and another way of writing them is tried. If every way fails, the text between them is translated piece by piece and the answer says `apart`.
4. Where a term is in the sentence, the wording that has it wins. If none has, the engine asks again with the term in the sentence. The answer lists each term with `kept`.
5. Stop is looked at before every batch.

## The two releases

| Tag | What it carries | Made by |
| --- | --- | --- |
| `formtranslate-<version>` | The source, uncompressed and reproducible | The `formtranslate` workflow, on the tag |
| `formtranslate-worker-<version>` | One archive a platform, the record of every file, and the short record an app ships | The `formtranslate-worker` workflow, on the tag |

No release carries a model. The app downloads one when a person asks, and shows its licence first.

## Why the engine is built here

CTranslate2's own x86_64 wheels hold Intel's Math Kernel Library, and on Windows and Intel Macs Intel's OpenMP library, both under licences of Intel's own. The worker carries neither. `build/engine.sh` builds CTranslate2 with oneDNN (Apache-2.0), the part those wheels use on AMD processors, and the build stops when a file with one of Intel's two libraries is in the result. On Apple silicon the project's own wheel holds neither and is used as it is.

## Problems

| What you see | Why |
| --- | --- |
| "The translation runtime is not installed" | ctranslate2 or sentencepiece is missing. Install `requirements.txt` |
| "No installed model translates ..." | The message names the models that would do |
| "does not match its pinned SHA-256" | The file changed on the way or at its source. It was deleted. Install again |
| "is being installed already" | One install of a model at a time |
| `placeholders` is `apart` | The model would not keep the placeholders in that sentence. Read it before use |
| A term has `kept: false` | The model did not use it, or used another form of the word |

## Related

[[FormVector]] · [[Records-and-Archives]] · [[Using-the-Binaries]] · [[Releasing]]
