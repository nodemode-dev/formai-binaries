formtranslate's worker {release}: the program that translates on the person's own computer, for the Form apps that are not written in Python.

An app downloads the archive for its computer when a person asks for machine translation, and checks every file against the record it ships. Nothing here is meant to be installed by hand.

- One archive per computer: {platforms}.
- Built with PyInstaller from formtranslate {release}, CTranslate2 4.9.2 and SentencePiece. No translation model is inside.
- Apache-2.0. The parts it carries keep their own licences, named in `THIRD-PARTY-NOTICES.txt` inside each archive.
- `formtranslate-worker-licence.json` is the record of every file and its SHA-256, `formtranslate-worker.json` the short one an app ships. `SHA256SUMS` covers every asset.
