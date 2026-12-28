# formtranslate worker {release} ({triple})

The translation program the Form apps run beside them. It translates on this computer and opens no port. The app downloads this archive when a person asks for machine translation, checks every file against the record it ships, and runs `{program}` as a separate process.

- `{program} --data DIR` reads one JSON request a line and answers with one a line. The protocol is in formtranslate's README at https://github.com/nodemode-dev/formai-binaries.
- `_internal` holds Python and the libraries the program loads. It must stay beside the program.
- No translation model is inside. The app downloads one when a person asks, with its licence shown first.
- It is under the Apache License 2.0 (`LICENSE`). `THIRD-PARTY-NOTICES.txt` names every other part and its licence, with the texts in `licences`.
- Check this archive with `SHA256SUMS` from the release page `formtranslate-worker-{release}`.
