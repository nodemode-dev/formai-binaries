# ctranslate2 wheels

CTranslate2 is the engine behind translation and speech recognition on the person's own computer in FormLingo, FormPDF and FormAT. The project's own wheels for 64-bit Intel and AMD computers hold Intel's Math Kernel Library, and on Windows and Intel Macs Intel's OpenMP library. The wheels published here are the same version without either, so an app can carry the engine in its installer. `ctranslate2-wheels/README.md` is the full reference.

## Layout

| Path | What lives there |
| --- | --- |
| `formtranslate/build/engine.sh` | Builds CTranslate2 and oneDNN from their pinned sources; shared with formtranslate's worker |
| `ctranslate2-wheels/build/wheel.sh` | Makes the wheel for the system it runs on and tries it |
| `ctranslate2-wheels/pack.py` | Names the wheel, looks inside it, packs the release, checks the pins |
| `ctranslate2-wheels/records/ctranslate2-licence.json` | The release name, the pins, and what no wheel may hold |
| `.github/workflows/ctranslate2-wheels.yml` | Builds all three on pull requests; publishes on the tag |

## A release

The tag is `ctranslate2-<version>-<number>`, for example `ctranslate2-4.9.2-1`. It carries a wheel each for Linux, Windows and Intel Macs (Python 3.12), `requirements-ctranslate2.txt` with the line an app needs for each, the record `ctranslate2-licence.json`, and `SHA256SUMS`. A published tag is never replaced; a rebuild gets the next number.

## What an app does

1. Its release build installs the lines of `requirements-ctranslate2.txt`. pip checks each wheel's SHA-256.
2. After freezing, it refuses a program that holds Intel's libraries.
3. Its notices name CTranslate2, oneDNN and the OpenMP library of each system. The texts are in the wheel, in `.dist-info/licenses/`.

## Problems

| What you see | Why |
| --- | --- |
| `is not fit to publish` | The wheel holds a library or a word it may not, or lacks one it needs. The lines below it name each |
| `pip kept ctranslate2 4.9.2` | The wheel has no `+formai` label, so pip saw nothing to do |
| `is not a supported wheel on this platform` | The wheel is for Python 3.12, and on Linux for glibc 2.35 or later |

## Related

[[FormTranslate]] · [[Records-and-Archives]] · [[Releasing]]
