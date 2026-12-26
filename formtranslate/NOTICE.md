# Notices

formtranslate
Copyright 2026 NodeAgentc, Inc.
https://github.com/nodemode-dev/formai-binaries

Licensed under the Apache License 2.0 (`LICENSE`).

## Where it comes from

| Work | Licence | Where |
| --- | --- | --- |
| FormLingo 0.16.1 (nodemode-dev/formlingo, f81d4b2): `backend/app/translate/` and `backend/app/models/`, without its courses, voices, tutor and app | Apache-2.0, Copyright 2026 NodeAgentc, Inc., the same owner | `detect.py`, `segment.py`, `route.py`, `ct2.py`, `engine.py`, `catalog.py`, `languages.py`, `store.py`, `download.py`, `pins.json`; `HASHOUT_LOG.md` in the repository says what changed |

The archive holds no third-party code.

## What the app installs beside it

Listed in `requirements.txt`. Only machine translation needs them.

| Work | Licence |
| --- | --- |
| ctranslate2 4.9.2, OpenNMT | MIT; its Linux wheel carries libgomp (GPL-3.0 with the GCC Runtime Library Exception) as a separate file |
| sentencepiece 0.2.3 (0.2.2 on Intel Macs), Google | Apache-2.0; its Linux wheel carries libgomp as above |
| numpy 2.5.5 | BSD-3-Clause; its wheels carry OpenBLAS (BSD-3-Clause) and parts under 0BSD, MIT, Zlib and CC0-1.0 |
| PyYAML 6.0.3 | MIT |

A worker archive holds these with Python itself (PSF-2.0). Its own `THIRD-PARTY-NOTICES.txt` names every part and carries the licence texts. PyInstaller builds it (GPL-2.0-or-later with the bootloader exception, which covers the starter program inside).

## Models

No model is inside any archive. A model is downloaded when a person asks for it, from the repository named here at a pinned revision, and every file is checked against the SHA-256 in `pins.json`. The app shows the licence before it installs one.

| Model | Licence | Source |
| --- | --- | --- |
| M2M100 418M, CTranslate2 int8 conversion | MIT (Meta) | facebook/m2m100_418M, as converted in michaelfeil/ct2fast-m2m100_418M |
| OPUS-MT es-en, fr-en, de-en, en-de, it-en, ja-en, CTranslate2 conversions | Apache-2.0 (Helsinki-NLP, University of Helsinki) | gaudi/opus-mt-*-ctranslate2 |

NLLB-200 is not used: its licence, CC-BY-NC-4.0, does not allow commercial use.
