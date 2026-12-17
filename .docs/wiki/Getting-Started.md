# Getting Started

There is nothing to install or run as an app here. What you can run locally are the release tools, the tests, and the build scripts for one target. The tools use the Python standard library only.

## The tests

```sh
pip install -r tests/requirements.txt
python3 -m pytest
```

One file: `python3 -m pytest tests/formcad/test_fcbin.py`. The tests build nothing and download nothing; `tests/README.md` says what each file covers. This is the same line the `tests` workflow runs.

## Checking a download

```sh
sha256sum -c SHA256SUMS              # Linux
shasum -a 256 -c SHA256SUMS          # macOS
```

## The release tools

| Command | What it does |
| --- | --- |
| `python update_record.py --binaries STAGED --triple TRIPLE --release 7.1.5-2 --toolchain "..." --check "..."` | Records one staged FFmpeg build in `ffmpeg-licence.json`: every file's size and SHA-256, the configure line, the system libraries imported, the licence documents |
| `python pack_release.py --binaries path/to/binaries [--out dist] [--sources]` | Packs the FFmpeg archives, checked against the record; `--sources` downloads and checks the source tarballs. Output goes to the dist folder, which git ignores |
| `python3 formcad/tools/preflight.py --records formcad/records` | Checks FormCAD's records; add `--app-data path/to/formCAD/backend/app/data` to compare with the copies inside the app |
| `python3 formmark/tools/fmbin.py check` | Checks FormMark's ttfautohint record; `stage`, `record`, `pack` and `app-record` are its other commands |

## Building one target

| Target | Command | Needs |
| --- | --- | --- |
| FFmpeg, Linux x86_64 | `build/linux.sh` | Ubuntu 22.04 or another glibc 2.35 system, gcc, make, nasm, pkg-config, patchelf, git, python3, meson, ninja |
| FFmpeg, Windows x86_64 | `build/windows-cross.sh` | mingw-w64, make, pkg-config, git, python3 and network access, on Linux |
| FFmpeg, Android arm64 | `build/android.sh` | NDK 28.2.13676358 (`ANDROID_NDK_HOME` or `NDK_HOME`), make, pkg-config, python3 and curl, on Linux x86_64 |
| ttfautohint, any triple | `formmark/build/ttfautohint.sh x86_64-unknown-linux-gnu` | A C and C++ compiler, make, pkg-config, git, curl, Python 3 with meson and ninja; mingw-w64 for Windows; NDK 28.2.13676358 named by `ANDROID_NDK_HOME` for Android |

The scripts download the pinned source archives into the dist folder once and refuse any archive whose SHA-256 is not the pinned one. The macOS FFmpeg builds come from the build Mac, and FormCAD's workers are built in formcompiler, not here. Heavy builds are best left to the workflows ([[Releasing]]).

## Related

[[Architecture]] · [[Development-Workflow]]
