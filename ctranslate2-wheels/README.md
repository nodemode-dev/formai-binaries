# ctranslate2 wheels

[CTranslate2](https://github.com/OpenNMT/CTranslate2) is the engine behind translation and speech recognition on the person's own computer in FormLingo, FormPDF and FormAT. Its own wheels for 64-bit Intel and AMD computers hold Intel's Math Kernel Library, and on Windows and Intel Macs Intel's OpenMP library too, both under licences of Intel's own. An app that carries the engine in its installer would carry those as well. The wheels made here come from the same unchanged source and hold neither: oneDNN (Apache-2.0) does the arithmetic.

| Triple | Wheel | OpenMP |
| --- | --- | --- |
| `x86_64-apple-darwin` | `ctranslate2-4.9.2+formai.1-cp312-cp312-macosx_11_0_x86_64.whl` | LLVM's 19.1.7, inside the library |
| `x86_64-unknown-linux-gnu` | `ctranslate2-4.9.2+formai.1-cp312-cp312-manylinux_2_35_x86_64.whl` | GCC's `libgomp`, beside it |
| `x86_64-pc-windows-msvc` | `ctranslate2-4.9.2+formai.1-cp312-cp312-win_amd64.whl` | Microsoft's `vcomp140.dll`, beside it |

They are for Python 3.12, which the Form apps are built with. Macs with Apple silicon use the project's own wheel, which has nothing of Intel's.

## Layout

The paths below are relative to `ctranslate2-wheels/`.

| Path | What it is |
| --- | --- |
| `build/wheel.sh` | builds the wheel for the system it runs on and tries it; the engine itself comes from [`../formtranslate/build/engine.sh`](../formtranslate/build/engine.sh), which formtranslate's worker uses too |
| `pack.py` | `version`, `prepare`, `look`, `pack` and `check`, standard library only |
| `records/ctranslate2-licence.json` | the release name, the pins, and the names and words no wheel may hold; the published copy lists every file |
| `licences/`, `templates/` | the licence texts and the notice each wheel carries, and the release notes |
| `requirements-build.txt`, `requirements-try.txt` | what builds the wheel, and what it is tried with |
| `../.github/workflows/ctranslate2-wheels.yml` | builds all three on pull requests, publishes on the tag |

## Using them in an app

The release carries `requirements-ctranslate2.txt`, one line for each system with the wheel's address, its SHA-256 and a marker. An app puts the lines into the requirements its release build installs. pip checks the hash and refuses any other file.

The version ends in `+formai.<number>`. `ctranslate2==4.9.2` accepts it, and pip puts it in place of an installed 4.9.2 from PyPI, which it would not do for the same version from another address.

An app's release build should still refuse a finished program that holds a file named `*iomp5*` or `*mkl*`, or the words "Math Kernel Library". That catches a build on a Python the markers leave out.

## Building one

```sh
PYTHON=python3.12 ctranslate2-wheels/build/wheel.sh x86_64-unknown-linux-gnu
```

It needs git, CMake, a C++ compiler and about 20 minutes on two cores. It fetches the pinned sources, builds the engine, puts the libraries into the wheel, looks inside it, and installs it in a fresh environment over the project's own wheel. There it must translate two sentences and recognise a recording, or the build fails.

## Publishing a release

1. For a rebuild of the same CTranslate2, raise the number after the dash in the record's `release` (`4.9.2-1` makes `4.9.2-2`). For a new CTranslate2, change the pins in `formtranslate/build/engine.sh` and both records.
2. Merge the pull request once all three systems have built.
3. Push the tag `ctranslate2-<release>`. The workflow builds again, packs and publishes. A published tag is never replaced.
4. Put the new lines into the apps through a pull request each.

## Licences

CTranslate2 is MIT. Every wheel names its parts in `NOTICE.txt` and carries their licence texts, in the wheel's `.dist-info/licenses/`. libgomp in the Linux wheel is GPL-3.0-or-later with the GCC Runtime Library Exception, a file of its own, with an offer of its source.
