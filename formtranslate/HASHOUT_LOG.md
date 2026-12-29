# HASHOUT_LOG · formtranslate

Living context log for `formtranslate/`. In-code comments stay near zero; the reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Read this before editing. Newest entry first within each file.

## Org-navi-map

```text
formtranslate/
├── formtranslate/        the package an app imports
│   ├── engine.py         the calls: languages, models, install, remove, translate, split, detect, status
│   ├── worker.py         the same over stdin and stdout
│   ├── ct2.py            one loaded model; the only file that imports ctranslate2 and sentencepiece
│   ├── route.py          which model, or which two
│   ├── segment.py        sentences, and putting them back
│   ├── marks.py          {1} placeholders through a model
│   ├── wanted.py         terms during machine translation
│   ├── catalog.py, pins.json, download.py, store.py   the models
│   └── languages.py, detect.py, errors.py, version.py
├── install/              the setup script an app copies
├── build/, tools/, templates/, licences/   the worker programs
├── pack.py, records/     the source archive and the records
└── README.md, NOTICE.md, LICENSE, requirements.txt, requirements-build.txt
```

`memory.py`, `terms.py`, `exchange.py`, `checks.py`, `SPEC.md` and `vectors/` are the other half of the set.

## the set as a whole

### formtranslate · where it comes from, and what was left behind
- refers-to: formtranslate/**
- kind: rationale
- logged: v0.1.0 · 2026-12-25

FormLingo 0.16.1 at f81d4b2, `backend/app/translate/` and `backend/app/models/`, the same owner. The owner's decision is that translation work lives in FormPDF and form.md, so the code was copied, not called, and FormLingo keeps its own. `detect.py` is unchanged. `pins.json` keeps the seven translation models of thirteen, byte for byte in its values. Left behind: the speech, voice, meaning and tutor models, the event bus, `config`, the Android branches and `documents.py`, because each app reads its own documents.

What differs from FormLingo, and why:
- Every call takes `data_dir`. A library has no app folder of its own.
- `install` blocks and takes `progress` and `cancelled`. The app has its own jobs; FormLingo's thread and job table would have been a second set.
- A model file already in place is hashed again on `install`, so installing twice repairs a damaged model. `installed` still looks at sizes only, because it is asked often.
- The error texts name no app and no menu.
- NLLB-200 stays out: its licence is non-commercial.

### requirements.txt · sentencepiece is 0.2.2 on Intel Macs
- refers-to: requirements.txt
- kind: rationale
- logged: v0.1.0 · 2026-12-25

0.2.3 has no macOS x86_64 wheel for Python 3.12 on PyPI, 0.2.2 is the last that has one. ctranslate2 imports numpy and PyYAML at its start through its converters, so both are pinned although nothing here uses them.

## formtranslate/engine.py

### engine.py · how one batch is solved
- refers-to: formtranslate/engine.py :: _Run.solve, meet, terms, piecewise, _chunks
- kind: rationale
- logged: v0.1.0 · 2026-12-25

Sentences, not segments, go to the model, each different one once: documents repeat themselves. A batch is 16 sentences or 800 characters, whichever comes first, because Stop can only be looked at between batches: `translate_batch` calls back per token only with a beam of one. Sentences with a placeholder or a term ask for four wordings, so a wording that kept them can be picked without a second run; the others ask for as many as the app wants. A text without a letter is not sent: a model turns `12,50` into anything.

### engine.py · `alternatives` counts the best one
- refers-to: formtranslate/engine.py :: translate
- kind: rationale
- logged: v0.1.0 · 2026-12-25

As in FormLingo. With the contract's default of 1 the list is empty. A segment of several sentences gives its second wording from the second wording of each.

## formtranslate/marks.py

### marks.py · placeholders go through the model as they are
- refers-to: formtranslate/marks.py :: FORMS, peel, settle, show
- kind: rationale
- logged: v0.1.0 · 2026-12-25

The models copy `{1}` by themselves. Measured on 26 December 2026 with twelve English sentences into German through OPUS-MT, best of four wordings: `{1}` kept in 11 of 12, `[1]` in 12, `(1)` in 12, `X1` in 11, `<1>` in 10, `[[1]]` and `@1` in 9. M2M100 kept `{1}` in all nine sentences tried, into Spanish, Japanese and German. So `{1}` goes first and the others only when it fails.


- A wording counts only when it has each placeholder exactly as often as the source. Their order may change, as word order does; the same order is preferred.
- `peel` takes placeholders off when they only wrap the sentence (`{1}Title{2}`), where nothing can go wrong.
- `settle` puts back the spacing of the source around each one, because the tokenizers add and drop spaces. Where a placeholder that stood before a full stop now stands before a word, it gets a blank (`am {3} veröffentlicht`).
- A form is skipped when the text already has something that looks like it (`<2>` in the source).
- The last way translates the text between the placeholders piece by piece. The words come out right and the sentence often does not, so the answer says `apart` and never hides it.

## formtranslate/wanted.py

### wanted.py · the engine cannot be made to use a term
- refers-to: formtranslate/wanted.py; formtranslate/engine.py :: _Run.terms; formtranslate/ct2.py :: Runner.run
- kind: rationale
- logged: v0.1.0 · 2026-12-25

CTranslate2 can forbid token sequences (`suppress_sequences`) and has no way to demand one. So a wanted term is looked for in the wordings, then the sentence is asked again with the target term written in place of the source term, which these models mostly copy. An answer replaces the first one only when it is better, and what is still missing is reported with `kept: false`. A term counts only as whole words, in the base form or in the forms the term base lists: guessing an inflection would report a term that is not there. A forbidden word inside a wanted longer term is not a fault. `terms` may be the term base itself (anything with `find`) or a plain list, which is what fits on a worker's line.

## formtranslate/segment.py

### segment.py · the text comes back exactly
- refers-to: formtranslate/segment.py :: split, join, ENDS
- kind: rationale
- logged: v0.1.0 · 2026-12-25

FormLingo's units dropped white space at the end of a line and joined with one blank. Here `text` and `after` in a row give the source back, checked over 30,000 random texts. `join` keeps the gap between sentences, adds a blank where a Chinese or Japanese source had none and the target needs one, and drops it for Chinese, Japanese and Thai. A closing bracket after `。` stays with its sentence. `No. 5`, `fig. 3` and initials no longer end one.

## formtranslate/worker.py

### worker.py · its pipes are its own
- refers-to: formtranslate/worker.py :: _own_pipes, Worker.run, Worker.say
- kind: rationale
- logged: v0.1.0 · 2026-12-25

The protocol moves to copies of descriptors 0 and 1, and descriptor 1 is pointed at stderr, so a library that prints from C cannot break a line. Replacing `sys.stdout` alone would not stop that. Answers are ASCII JSON, so a lone surrogate or a line separator in a text cannot break a reader.

- One thread translates, one installs and removes. The reader answers the rest, so `cancel` and `status` work while a model runs.
- When stdin closes, running work is told to stop and gets five seconds. The parent is gone, and a download of a gigabyte should not outlive it. So a request must be answered before its sender closes the pipe.
- The process ends with `os._exit`, so that a model still running in a thread cannot hold the exit; nothing is left to save. When stdout breaks it ends at once.
- `placeholders`, `terms`, `from` and the error's `code` go beyond the contract. A reader that does not know them can ignore them.

## formtranslate/download.py

### download.py · certificates in a frozen worker
- refers-to: formtranslate/download.py :: _context
- kind: rationale
- logged: v0.1.0 · 2026-12-25

A frozen Python looks for certificates where the computer that built it had them. When that place is empty the system's own bundle is used (Debian, Fedora, SUSE and macOS keep one at the four paths named). Verification is never turned off. A certificate package was not added: it would go stale inside a frozen program.

## build/worker.sh, tools/ftworker.py

### the worker's archive · folder, not one file
- refers-to: build/worker.sh; tools/ftworker.py; .github/workflows/formtranslate-worker.yml
- kind: rationale
- logged: v0.1.0 · 2026-12-25

PyInstaller's one-file mode unpacks 200 MB to a temporary folder at every start, and an app could not check what it unpacks. As a folder, every file is in the record. The archives hold plain files, no links, so any unpacker will do. PyInstaller links each library of a `.libs` folder a second time beside it on Linux; those links are left out, because copies would add 107 MB, and the program finds the first ones through their own paths.

`--check` loads the runtime and says its versions. `status` only looks whether the packages are there, which a frozen program with a missing library would pass.

A Linux worker built on 26 December 2026 with Ubuntu 24.04's Python answered over its pipes, kept placeholders, stopped in 0.03 s, installed a model over HTTPS, held no socket, and ended 0.3 s after stdin closed, 0.2 s to start. The macOS and Windows ones have not been built yet.

- `readline` is excluded (GPL), as in FormCAD's workers. cuDNN comes in ctranslate2's Windows wheel under NVIDIA's own terms and only a graphics card needs it, so the build deletes it.
- The tags are `formtranslate-worker-<version>`, so the library's workflow listens to `formtranslate-[0-9]*`.
- 2026-12-28 · The workflow looks for `formtranslate-worker` and `formtranslate-worker.exe` with one `ls`, which fails when either is missing, and one always is. GitHub runs `shell: bash` with `pipefail`, so the check stopped there on a worker that was in order. The `ls` may fail now; when neither file is there, the next line stops.

## build/engine.sh

### the worker's engine · built here for x86_64, without Intel's libraries
- refers-to: build/engine.sh; build/worker.sh; tools/ftworker.py :: FROM_SOURCE, check; records/formtranslate-worker-licence.json; .github/workflows/formtranslate-worker.yml
- kind: decision
- logged: v0.1.0 · 2026-12-29

ctranslate2's x86_64 wheels hold Intel's Math Kernel Library (Linux, Windows and Intel Macs; the record had left Intel Macs out), and on Windows and Intel Macs Intel's OpenMP library too. The first is under the Intel Simplified Software License, not the Developer Tools agreement the record named; the second is under that agreement, which asks for a ban on reverse engineering and for cover of Intel's costs. The owner chose a build without either.

- oneDNN 3.1.1 (Apache-2.0) does the arithmetic. It is the version those wheels hold, and what they use on AMD processors. OpenBLAS is not needed: it has no 8-bit path in ctranslate2, and oneDNN has both.
- Measured on 29 December 2026 on two Xeon cores, `int8`, eight sentences, tokens a second, one thread: es-en 263 with Intel's library, 274 with this build, 82 with ruy; en-de 312, 249 and 82. Two threads: es-en 285, 251 and 119; en-de 267, 235 and 112. Thirteen of the sixteen translations were the same as with Intel's library, the other three worded differently.
- OpenMP is GCC's on Linux, Microsoft's `vcomp140.dll` on Windows, and on Intel Macs LLVM's 19.1.7, built here and linked in. Homebrew's is made for the macOS it is installed on.
- Sources are pinned by commit, LLVM's two archives by SHA-256. `ftworker.py check` compares the pins with the record.
- The build stops when a file name has `iomp5` or `mkl` in it or a file holds the words "Math Kernel Library", which each of the three wheels with Intel's library does.
- Apple silicon keeps the project's own wheel: Accelerate and ruy, nothing of Intel's.
- The worker now translates two sentences before it is staged. `split` and `--check` pass with an engine that calculates wrongly. A pull request builds all four systems, because each compiles its own engine.
- It publishes on the tag, with `--verify-tag`, as the other sets do. `vectorimport` made its tag with `gh release create --target`, and that step failed on 28 December.
- The Linux worker was built and tried here. Intel Mac and Windows first run on GitHub; the Mac's settings were only configured with clang on Linux.

## formtranslate/memory.py, terms.py

### tmx_number · a placeholder used twice

- 2026-12-26 · Numbers were kept only when each occurred once in a text, so `{1}Save{2} and {1}close{2}`, written here, came back as `{3}close{4}` and no longer matched itself. Numbers written by the family are kept as they are; only codes with no number of their own are counted anew. form.md's Go reader does the same.

### Terms.add · nothing stored for half a pair

- 2026-12-26 · A CSV row with an empty target is skipped and the import goes on inside one transaction, so the source term written before the target was checked stayed behind alone. Both terms are checked before the first write.
