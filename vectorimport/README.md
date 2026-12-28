# vectorimport

A small program that reads `.cdr` and `.cmx` drawings and writes one SVG per page, for the Form apps that draw. An app does not carry it: the first time a person opens such a file the app offers to install it, downloads the archive for its computer from a release here, checks every file against the SHA-256 in the record it ships, and runs the program as a separate process. If one file differs, nothing is installed.

It is a thin layer over [libcdr](https://dev-www.libreoffice.org/src/libcdr/) 0.1.11 and librevenge 0.0.7, both under the Mozilla Public License 2.0 and unmodified. It reads only; there is no saving to these formats.

Git holds text only. Every binary lives on a release of this repository, never in the git history.

| Program | Contains | Tag | Asset per platform |
| --- | --- | --- | --- |
| `vectorimport` | libcdr 0.1.11, librevenge 0.0.7, Little CMS 2.20, zlib 1.4 | `vectorimport-<release>` | `vectorimport-<release>-<triple>.tar.gz` |

Triples: `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`. There is no Android build. A published tag is never replaced; a rebuild gets a new number such as `0.1.0-2`.

## The program

```
vectorimport [limits] IN OUTDIR
```

It writes `page-1.svg`, `page-2.svg` and so on and `pages.json` into `OUTDIR`, makes that folder when it is missing, and replaces nothing that is there. It prints one line of JSON, the same as `pages.json`:

```
{"pages":[{"file":"page-1.svg","width":8.267717,"height":11.692913,"unit":"in"}],"warnings":[],"fonts":["Arial"],"format":"cdr","version":13}
```

The SVG's own coordinates are points (its `viewBox` is the page size times 72). On any other exit the line has no pages and an `error` in plain words, and no page is left behind.

| Exit | Meaning |
| --- | --- |
| 0 | done |
| 2 | not a `.cdr` or `.cmx` drawing |
| 3 | such a drawing, but its version is not supported or the file is too damaged |
| 4 | over a limit |
| 5 | a file could not be read or written |
| 64 | wrong use |

| Limit | Default | What happens |
| --- | --- | --- |
| `--max-pages` | 200 | the pages up to there are written, with a warning |
| `--max-seconds` | 60 | exit 4 |
| `--max-memory` (MB) | 1024 | exit 4 |
| `--max-input` (MB) | 256 | exit 4 |
| `--max-output` (MB) | 256 | exit 4 |

## Which files it reads

libcdr accepts any version letter in the file's header, so the honest answer is what was opened. libcdr's own fuzzing seed files, fetched for a test and never kept here, open in versions 1, 2, 3, 5, 7, 8, 9, 11, 12, 13, 14 and 15, and one `.cmx`. Later versions use the same outer shape as 14 and 15 but none was opened. A page where nothing was found comes with a warning, and so does a file that was read only in part.

What is lost or changed: PostScript fills, lenses and effects that libcdr does not draw. Text stays text and needs its fonts. The lines of a text frame are broken by estimated letter widths and may end in other places; the page then has a warning. No sample with a text frame was at hand.

`src/text.cpp` writes the text itself, and `src/painter.cpp` puts it, and the clip of a cropped picture, into the pages of librevenge's SVG generator: that generator joins the lines of a text into one, and drops alignment, letter outlines, spacing, moved letters and picture clips.

## Safety

The files come from strangers and the libraries parse binary data in C++, so the program expects to be attacked. libcdr's news lists memory safety and fuzzing fixes in 0.1.2, 0.1.4, 0.1.5, 0.1.9 and 0.1.10, and librevenge's in 0.0.5 to 0.0.7; on 25 December 2026 neither had an entry in the NVD, and Debian's tracker listed none for libcdr. Move the pins when a new release comes out.

- The input is read into memory first. After that, on Linux, the program can open nothing but new files inside `OUTDIR` (Landlock, where the kernel has it), and a system call list refuses the network and new processes (seccomp). macOS gets its no-network sandbox profile, Windows a job object with one process. On those two nothing stops the libraries from opening a file, though they contain no code that would.
- Time and memory limits are the program's own and hold when nobody watches it. An app adds its own time limit; the client does.
- The pages are written only after the whole file was read.
- The SVG has no link to anything outside itself. The client cleans it again and an app must use the client's text, not the files.
- The build refuses a source that does not match its pin, and on Linux a program that names a network or process function.

ICU is left out through libcdr's own option: it would add some 30 MB of data, and the system converts these code pages already. The converters are opened before the files are closed off, because glibc loads them from disk.

## The client

`client/vectorimport.py` is one file, standard library only, Python 3.10 or later. An app copies it unchanged.

```python
import vectorimport

vectorimport.find(data_dir)                         # VECTORIMPORT_BIN, else data_dir/vectorimport; None when it is not installed
vectorimport.install(record, data_dir, progress=f)  # record: the release's vectorimport.json; archive= names a local file instead
drawing = vectorimport.read_drawing(path, data_dir, cancelled=g)
drawing.pages[0].svg, .width, .height, .unit        # clean SVG text, inches
drawing.warnings, drawing.fonts, drawing.format, drawing.version
```

Every failure is a `VectorImportError` with a sentence to show and a `kind` to translate by: `missing`, `not_a_drawing`, `unsupported`, `limit`, `file`, `crash`, `answer`, `cancelled`, `install`. The SVG keeps drawing elements only: no script, no style sheet, no event attribute, and no reference but to the page itself or to an embedded picture. Pictures come out as PNG, since libcdr's bitmaps carry their transparency in a way most readers ignore.

`VECTORIMPORT_BIN` names the program or the folder that holds it.

## Layout

| Path | What it is |
| --- | --- |
| `src/`, `CMakeLists.txt` | the program, and the build of the libraries from their own unmodified files |
| `build/vectorimport.sh` | builds one triple from the pinned sources |
| `tools/vibin.py` | `stage`, `record`, `pack`, `app-record` and `check`, standard library only, Python 3.12 |
| `tools/try_samples.py` | reads libcdr's seed files with a built program; it fetches them and keeps none |
| `records/vectorimport-licence.json` | the pins of every source, and one `targets` entry per triple once built |
| `licences/`, `templates/`, `SOURCE-OFFER.txt`, `SOURCES.md` | the licence texts, unedited, the texts of an archive, and where the source is |
| `../.github/workflows/vectorimport.yml` | builds, tries, records, packs and publishes |

On Linux and macOS libcdr and librevenge are shared libraries in the archive's `lib` folder, so a person can replace them. The Windows build is cross-compiled with mingw-w64 and has them inside the program: libcdr and the program throw no exception across a DLL that way.

## Publishing a release

1. The `vectorimport` workflow runs by itself when it or the program changes on `main`, or from Actions. It publishes `vectorimport-<release>`, the release the record names, unless that tag exists.
2. Put the filled record into `vectorimport/records/` through a pull request.
3. Copy the release's `vectorimport.json` into each app that uses the program.

## Local check

```
python3 vectorimport/tools/vibin.py check
vectorimport/build/vectorimport.sh x86_64-unknown-linux-gnu
python3 vectorimport/tools/try_samples.py /tmp/vectorimport-build/x86_64-unknown-linux-gnu/stage/vectorimport
```

The build needs a C and C++ compiler, CMake 3.20, curl and Python 3; for Windows the mingw-w64 cross compiler. `SOURCES` names a folder that already holds the pinned archives.

## Licence

The files of this folder are Apache-2.0 (`LICENSE` in this folder). The releases carry the licences of their parts, listed in `THIRD-PARTY-NOTICES.txt` inside each archive.
