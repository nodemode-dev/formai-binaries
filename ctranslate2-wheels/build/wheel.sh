#!/usr/bin/env bash
# Makes ctranslate2's wheel for the x86_64 computer this runs on: nothing of Intel's inside, and every library it loads inside.
#   ctranslate2-wheels/build/wheel.sh <triple>
# PYTHON names a Python 3.12 (python3 by default); WORK is the build folder.
# The wheel is in $WORK/<triple>/wheel, the line on the tools that made it in $WORK/<triple>/build.out.
set -euo pipefail

usage() {
  echo "usage: ctranslate2-wheels/build/wheel.sh <triple>" >&2
  echo "  triples: x86_64-apple-darwin x86_64-unknown-linux-gnu x86_64-pc-windows-msvc" >&2
  exit 2
}

[ $# -eq 1 ] || usage
TRIPLE=$1
case "$TRIPLE" in
  x86_64-apple-darwin) WANT="Darwin x86_64" ;;
  x86_64-unknown-linux-gnu) WANT="Linux x86_64" ;;
  x86_64-pc-windows-msvc) WANT="Windows AMD64" ;;
  *) usage ;;
esac

HERE=$(cd "$(dirname "$0")/.." && { pwd -W 2>/dev/null || pwd; })
SHARED=$(dirname "$HERE")/formtranslate
PYTHON=${PYTHON:-python3}
HAVE=$("$PYTHON" -c 'import platform; print(platform.system(), platform.machine())')
[ "$HAVE" = "$WANT" ] || { echo "a wheel is built on the system it is for: this is $HAVE, $TRIPLE needs $WANT" >&2; exit 1; }
"$PYTHON" -c 'import sys; sys.exit(sys.version_info[:2] != (3, 12))' || { echo "Python 3.12 is needed; set PYTHON" >&2; exit 1; }

mkdir -p "${WORK:-/tmp/ctranslate2-wheels}"
WORK=$(cd "${WORK:-/tmp/ctranslate2-wheels}" && { pwd -W 2>/dev/null || pwd; })/$TRIPLE
rm -rf "$WORK"
mkdir -p "$WORK/built" "$WORK/wheel"

python_of() { if [ -x "$1/bin/python" ]; then echo "$1/bin/python"; else echo "$1/Scripts/python.exe"; fi; }

"$PYTHON" -m venv "$WORK/venv"
VPY=$(python_of "$WORK/venv")
"$VPY" -m pip install --quiet --disable-pip-version-check --only-binary :all: -r "$HERE/requirements-build.txt"

if [ "$TRIPLE" = x86_64-apple-darwin ]; then
  export MACOSX_DEPLOYMENT_TARGET=11.0 ARCHFLAGS="-arch x86_64" _PYTHON_HOST_PLATFORM=macosx-11.0-x86_64
fi
"$SHARED/build/engine.sh" "$TRIPLE" "$VPY" "$WORK/engine"

echo "== naming the wheel, and putting in the licences"
PACKAGE=$WORK/engine/ctranslate2/python
"$VPY" "$HERE/pack.py" prepare --package "$PACKAGE" --triple "$TRIPLE"
if [ "$TRIPLE" = x86_64-pc-windows-msvc ]; then
  cp "$(cygpath -u "${SYSTEMROOT:-C:/Windows}")/System32/vcomp140.dll" "$PACKAGE/ctranslate2/"
fi
CTRANSLATE2_ROOT=$WORK/engine/engine "$VPY" -m pip wheel --quiet --disable-pip-version-check --no-deps --wheel-dir "$WORK/built" "$PACKAGE"

echo "== putting in the libraries it loads"
case "$TRIPLE" in
  x86_64-unknown-linux-gnu) PATH=$WORK/venv/bin:$PATH "$VPY" -m auditwheel repair --plat auto --wheel-dir "$WORK/wheel" "$WORK"/built/*.whl ;;
  x86_64-apple-darwin) "$WORK/venv/bin/delocate-wheel" --require-archs x86_64 --wheel-dir "$WORK/wheel" "$WORK"/built/*.whl ;;
  x86_64-pc-windows-msvc) cp "$WORK"/built/*.whl "$WORK/wheel/" ;;
esac
mv "$WORK/engine/engine" "$WORK/engine/engine-not-in-reach"
"$VPY" "$HERE/pack.py" look "$WORK"/wheel/*.whl

echo "== trying it where the project's own wheel was installed before"
"$PYTHON" -m venv "$WORK/try"
TPY=$(python_of "$WORK/try")
"$TPY" -m pip install --quiet --disable-pip-version-check --only-binary :all: -r "$HERE/requirements-try.txt"
"$TPY" -m pip install --quiet --disable-pip-version-check --no-deps "$WORK"/wheel/*.whl
PYTHONPATH=$SHARED "$TPY" - "$("$VPY" "$HERE/pack.py" version | tr -d '\r')" "$WORK/data" <<'PY'
import hashlib, sys, time, urllib.request
from importlib.metadata import version
from pathlib import Path

from faster_whisper import WhisperModel
from formtranslate import engine

wanted, data = sys.argv[1], Path(sys.argv[2])
if version("ctranslate2") != wanted:
    sys.exit(f"pip kept ctranslate2 {version('ctranslate2')} and did not put in {wanted}")


def patiently(what, get):
    for attempt in range(1, 6):
        try:
            return get()
        except Exception as error:
            print(f"{what} did not arrive:", error)
            time.sleep(30 if attempt < 5 else 0)
    sys.exit(f"{what} could not be fetched, so the wheel was not tried")


def pinned(url, sha256):
    content = urllib.request.urlopen(url, timeout=120).read()
    if hashlib.sha256(content).hexdigest() != sha256:
        raise ValueError("it is not the pinned one")
    (data / "speech" / url.rsplit("/", 1)[1]).write_bytes(content)


SPEECH = "https://huggingface.co/Systran/faster-whisper-tiny/resolve/d90ca5fe260221311c53c58e660288d3deb8d356/"
FILES = {
    SPEECH + "config.json": "a73a28cdfe1c43ccc7202fa333d1f89c202477271407ae9a7f19afa52039cac8",
    SPEECH + "model.bin": "dcb76c6586fc06cbdac6dd21f14cfd129cc4cdd9dce19bf4ffa62e59cbe6e6d1",
    SPEECH + "tokenizer.json": "fb7b63191e9bb045082c79fd742a3106a12c99513ab30df4a0d47fa6cb6fd0ab",
    SPEECH + "vocabulary.txt": "34ce3fe1c5041027b3f8d42912270993f986dbc4bb34cf27f951e34a1e453913",
    "https://raw.githubusercontent.com/openai/whisper/86098128c0b4f24f0e2aa2994de830614b474227/tests/jfk.flac":
        "63a4b1e4c1dc655ac70961ffbf518acd249df237e5a0152faae9a4a836949715",
}
(data / "speech").mkdir(parents=True)
patiently("the translation model", lambda: engine.install("opus-es-en", data))
texts = ["La reunión se ha aplazado hasta el próximo martes por la mañana.", "Guarda el archivo antes de cerrar la ventana, o perderás los cambios."]
engine.translate(texts, "es", "en", data)
start = time.time()
said = " ".join(part["target"] for part in engine.translate(texts, "es", "en", data))
print(f"translated in {time.time() - start:.2f} s:", said)
if any(word not in said.lower() for word in ("meeting", "tuesday", "file", "window", "changes")):
    sys.exit("that is not a translation of the two sentences")

for url, sha256 in FILES.items():
    patiently(url.rsplit("/", 1)[1], lambda: pinned(url, sha256))
model = WhisperModel(str(data / "speech"), device="cpu", compute_type="int8")
start = time.time()
heard = " ".join(part.text.strip() for part in model.transcribe(str(data / "speech" / "jfk.flac"), language="en", word_timestamps=True)[0])
print(f"heard in {time.time() - start:.2f} s:", heard)
if "ask not what your country can do for you" not in heard.lower():
    sys.exit("that is not what the recording says")
PY

"$VPY" -c '
import platform
from importlib.metadata import distributions
have = {d.name: d.version for d in distributions()}
print(", ".join(["Python " + platform.python_version()] + [f"{n} {have[n]}" for n in ("auditwheel", "patchelf", "delocate") if n in have]))' > "$WORK/build.out"
cat "$WORK/build.out"
echo "== done: $(ls "$WORK"/wheel/*.whl)"
