# vectorimport {release} ({triple})

A small command line program that reads `.cdr` and `.cmx` drawings and writes one SVG per page and a `pages.json`. The Form apps download this archive when a person first opens such a file, check every file against the record they ship, and run the program as a separate process.

```
vectorimport drawing.cdr empty-folder
```

- It answers with one line of JSON: the pages with their size, the fonts named, and warnings. It exits 0 when done, 2 when the file is no such drawing, 3 when its version is not supported, 4 over a limit, 5 when a file could not be read or written.
- It works on this computer only. It has no network code.
- `lib` (Linux and macOS) holds libcdr and librevenge, unmodified. On Windows they are inside the program.
- `THIRD-PARTY-NOTICES.txt` names every part and its licence; `SOURCE-OFFER.txt` says where the source is.
- Check this archive with `SHA256SUMS` from the release page `vectorimport-{release}` of https://github.com/nodemode-dev/formai-binaries.
