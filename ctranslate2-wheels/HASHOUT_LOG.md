# HASHOUT_LOG · ctranslate2-wheels

Living context log for `ctranslate2-wheels/`. In-code comments stay near zero; the reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Read this before editing. Newest entry first within each file.

## the set as a whole

### ctranslate2-wheels · why it exists, and what it is not
- refers-to: ctranslate2-wheels/**; formtranslate/build/engine.sh
- kind: decision
- logged: 4.9.2-1 · 2026-12-29

FormLingo, FormPDF and FormAT carry CTranslate2 in their installers. Its own x86_64 wheels hold Intel's Math Kernel Library, and on Windows and Intel Macs Intel's OpenMP library, under licences of Intel's own. formtranslate's worker has been without them since 0.1.0; the owner's decision is that the three apps follow.

- The engine is built by formtranslate's `build/engine.sh`, unchanged, so the worker and the apps run the same one and its pins stand in one place. `pack.py check` compares the record with that script.
- The folder is not called `ctranslate2`. A folder of that name beside the scripts looks like an installed package to `importlib.util.find_spec`, which formtranslate asks.
- Python 3.12 only, because formcompiler builds the three apps with it. A person who runs an app from source on another Python gets the project's own wheel from PyPI themselves.
- Apple silicon is left out: the project's own wheel there holds nothing of Intel's.
- Measured on 29 December 2026 on two Xeon cores, `int8`, faster-whisper 1.2.1 on an 11 second recording: the tiny model 0.64 s against 0.51 s with Intel's library, the small one 3.41 s against 2.97 s. The words and their times were the same, the memory 311 MB against 442 MB and 822 MB against 1362 MB. The numbers for translation are in formtranslate's log.

## build/wheel.sh

### the wheel's version · 4.9.2+formai.1
- refers-to: pack.py :: version, prepare
- kind: decision
- logged: 4.9.2-1 · 2026-12-29

pip leaves an installed 4.9.2 alone when a requirement names the same version at another address, and an app's build may have PyPI's 4.9.2 from an earlier step. With a local label the versions differ, so pip puts ours in, and `ctranslate2==4.9.2` still accepts it. The trial at the end installs PyPI's wheel first and then ours, and stops when `importlib.metadata` still says the old version.

### the wheel is made twice
- kind: rationale
- logged: 4.9.2-1 · 2026-12-29

`engine.sh` makes a wheel for the worker, which finds the engine by the path it was built in. Here the version and the licences go into the package folder and the wheel is made again; setuptools reuses the compiled module. Then auditwheel and delocate put the libraries in. The engine's folder is moved away before the trial, so a wheel that still looks for it there fails.

### the libraries beside the engine
- refers-to: pack.py :: TARGETS, look
- kind: decision
- logged: 4.9.2-1 · 2026-12-29

- Linux: `libctranslate2` and Ubuntu 22.04's `libgomp`, both in `ctranslate2.libs`. Any other library stops the build, because each needs its own notice.
- Intel Macs: `libctranslate2` alone; LLVM's OpenMP is linked into it. setup-python's Python there is made for both processors, so `ARCHFLAGS` and `_PYTHON_HOST_PLATFORM` say x86_64, and the wheel gets a name pip takes only there.
- Windows: `vcomp140.dll` is copied from the runner's system folder, where Visual C++'s redistributable package put it. ctranslate2 loads every DLL of its folder by itself.
- The words "Math Kernel Library" and the names `iomp5` and `mkl` are looked for in every file but the wheel's own metadata, whose notice says they are missing.

### the trial
- kind: rationale
- logged: 4.9.2-1 · 2026-12-29

Translation uses matrix products and Whisper also uses convolutions, which oneDNN does with other code. So both are tried, with the models the apps offer. The recording is the 11 seconds of Kennedy's inaugural address that Whisper's own tests use, a work of the United States government, fetched by commit and checked by SHA-256.
