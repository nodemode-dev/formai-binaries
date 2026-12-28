#!/usr/bin/env bash
# Freezes the formtranslate worker for the computer this runs on, with PyInstaller.
#   formtranslate/build/worker.sh <triple>
# PYTHON names a Python 3.12 (python3 by default); WORK is the build folder.
# The result is $WORK/<triple>/stage/formtranslate-worker, which ftworker.py stages.
set -euo pipefail

usage() {
  echo "usage: formtranslate/build/worker.sh <triple>" >&2
  echo "  triples: aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-gnu x86_64-pc-windows-msvc" >&2
  exit 2
}

[ $# -eq 1 ] || usage
TRIPLE=$1
case "$TRIPLE" in
  aarch64-apple-darwin) WANT="Darwin arm64" ;;
  x86_64-apple-darwin) WANT="Darwin x86_64" ;;
  x86_64-unknown-linux-gnu) WANT="Linux x86_64" ;;
  x86_64-pc-windows-msvc) WANT="Windows AMD64" ;;
  *) usage ;;
esac

HERE=$(cd "$(dirname "$0")/.." && { pwd -W 2>/dev/null || pwd; })
WORK=${WORK:-/tmp/formtranslate-worker}/$TRIPLE
PYTHON=${PYTHON:-python3}
HAVE=$("$PYTHON" -c 'import platform; print(platform.system(), platform.machine())')
[ "$HAVE" = "$WANT" ] || { echo "PyInstaller freezes only for the system it runs on: this is $HAVE, $TRIPLE needs $WANT" >&2; exit 1; }
"$PYTHON" -c 'import sys; sys.exit(sys.version_info[:2] != (3, 12))' || { echo "Python 3.12 is needed; set PYTHON" >&2; exit 1; }

rm -rf "$WORK"
mkdir -p "$WORK/stage"
echo "== installing the pinned packages"
"$PYTHON" -m venv "$WORK/venv"
VPY=$WORK/venv/bin/python
[ -x "$VPY" ] || VPY=$WORK/venv/Scripts/python.exe
"$VPY" -m pip install --quiet --disable-pip-version-check --only-binary :all: -r "$HERE/requirements-build.txt"

echo "== freezing"
SEP=$("$VPY" -c 'import os; print(os.pathsep)')
"$VPY" -m PyInstaller --noconfirm --clean --log-level WARN --onedir --console --noupx \
  --name formtranslate-worker --distpath "$WORK/stage" --workpath "$WORK/work" --specpath "$WORK" \
  --paths "$HERE" --add-data "$HERE/formtranslate/pins.json${SEP}formtranslate" \
  --collect-binaries ctranslate2 --collect-binaries sentencepiece \
  --hidden-import ctranslate2 --hidden-import sentencepiece \
  --exclude-module tkinter --exclude-module readline --exclude-module curses --exclude-module sqlite3 \
  --exclude-module setuptools --exclude-module pip --exclude-module torch --exclude-module transformers \
  "$HERE/build/worker_main.py"

BUILT=$WORK/stage/formtranslate-worker
find "$BUILT" \( -iname '*cudnn*' -o -iname '*cublas*' \) -type f -print -delete
if find "$BUILT" \( -iname '*readline*' -o -iname '*cudnn*' \) | grep -q .; then
  echo "the worker holds a library it may not carry" >&2
  exit 1
fi

echo "== asking it what it is"
BIN=$BUILT/formtranslate-worker
[ -f "$BIN" ] || BIN=$BIN.exe
VERSION=$("$VPY" -c 'import re, sys; print(re.search(r"\"(.+)\"", open(sys.argv[1]).read())[1])' "$HERE/formtranslate/version.py")
[ "$("$BIN" --version | tr -d '\r')" = "$VERSION" ] || { echo "the worker does not say $VERSION" >&2; exit 1; }
env -u PYTHONPATH "$BIN" --check
ANSWER=$(printf '{"id":1,"method":"status"}\n' | env -u PYTHONPATH "$BIN" --data "$WORK/data" | tr -d '\r')
echo "$ANSWER" | "$VPY" -c '
import json, sys
lines = [json.loads(line) for line in sys.stdin]
result = lines[0]["result"]
assert len(lines) == 1 and result["missing"] == [], lines
print("the runtime is inside:", result["message"])'

"$VPY" -c '
import platform, sys
from importlib.metadata import version
names = ("pyinstaller", "ctranslate2", "sentencepiece", "numpy", "PyYAML")
print("compiler Python " + platform.python_version() + ", " + ", ".join(f"{n} {version(n)}" for n in names))' > "$WORK/build.out"
"$VPY" - "$WORK/licences" <<'PY'
import shutil, sys, sysconfig
from importlib.metadata import distribution
from pathlib import Path

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)

def texts(name):
    found = [f for f in distribution(name).files or [] if "licenses" in f.parts]
    return "\n\n".join(f"== {f}\n\n{Path(f.locate()).read_text(encoding='utf-8')}" for f in sorted(found, key=str))

for name in ("numpy", "PyYAML"):
    text = texts(name)
    if not text:
        sys.exit(f"{name} carries no licence text")
    (out / f"{name.upper()}-LICENSE.txt").write_text(text, encoding="utf-8")
places = [Path(sysconfig.get_path("stdlib")) / "LICENSE.txt", Path(sys.base_prefix) / "LICENSE.txt", Path("/usr/share/doc/python3.12/copyright")]
found = next((p for p in places if p.is_file()), None)
if not found:
    sys.exit("Python carries no licence text")
shutil.copyfile(found, out / "PYTHON-LICENSE.txt")
PY
cat "$WORK/build.out"
echo "== done: $BUILT"
