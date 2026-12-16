#!/usr/bin/env bash
set -euo pipefail

usage() {
  echo "usage: formmark/build/ttfautohint.sh <triple>" >&2
  echo "  triples: aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-linux-android" >&2
  echo "  aarch64-linux-android needs NDK 28.2.13676358 in ANDROID_NDK_HOME or NDK_HOME" >&2
  exit 2
}

[ $# -eq 1 ] || usage
TRIPLE=$1
case "$TRIPLE" in
  aarch64-apple-darwin|x86_64-apple-darwin|x86_64-unknown-linux-gnu) CROSS="" ;;
  x86_64-pc-windows-msvc) CROSS=x86_64-w64-mingw32 ;;
  aarch64-linux-android) CROSS=aarch64-linux-android ;;
  *) usage ;;
esac

HERE=$(cd "$(dirname "$0")/.." && pwd)
WORK=${WORK:-/tmp/ttfautohint-build}/$TRIPLE
PREFIX=$WORK/prefix
SRC=$WORK/src
JOBS=$( (nproc || sysctl -n hw.ncpu) 2>/dev/null || echo 2)
rm -rf "$WORK"
mkdir -p "$PREFIX" "$SRC"

echo "== reading the pins from formmark/records/ttfautohint-licence.json"
eval "$(python3 - "$HERE/records/ttfautohint-licence.json" <<'PY'
import json, shlex, sys
record = json.load(open(sys.argv[1], encoding="utf-8"))
for part in record["source"]["upstream"]:
    key = part["key"].upper()
    print(f"{key}_VERSION={shlex.quote(part['version'])}")
    print(f"{key}_URL={shlex.quote(part['url'])}")
    print(f"{key}_PIN={shlex.quote(part.get('sha256') or part.get('commit') or '')}")
PY
)"

fetch() {
  local url=$1 pin=$2 file
  file=$SRC/$(basename "$url")
  [ -n "$pin" ] || { echo "no pin for $url in the record; nothing is built from an unpinned source" >&2; exit 1; }
  curl -fsSL --retry 3 -o "$file" "$url"
  echo "$pin  $file" | (sha256sum -c - 2>/dev/null || shasum -a 256 -c -) >/dev/null || { echo "$file does not match its pinned sha256" >&2; exit 1; }
  echo "$file"
}

echo "== fetching and verifying the pinned sources"
FT_TAR=$(fetch "$FREETYPE_URL" "$FREETYPE_PIN")
TA_TAR=$(fetch "$TTFAUTOHINT_URL" "$TTFAUTOHINT_PIN")
git -c advice.detachedHead=false clone -q --depth 1 --branch "$HARFBUZZ_VERSION" "$HARFBUZZ_URL" "$SRC/harfbuzz"
[ "$(git -C "$SRC/harfbuzz" rev-parse HEAD)" = "$HARFBUZZ_PIN" ] || { echo "harfbuzz $HARFBUZZ_VERSION is not at the pinned commit $HARFBUZZ_PIN" >&2; exit 1; }
tar -xf "$FT_TAR" -C "$SRC"
tar -xf "$TA_TAR" -C "$SRC"

HOST_ARGS=()
MESON_CROSS=()
EXE=""
STRIP_TOOL=${CROSS:+$CROSS-}strip
OBJDUMP_TOOL=${CROSS:+$CROSS-}objdump
COMPILER="${CROSS:+$CROSS-}${CXX:-g++}"
if [ "$TRIPLE" = aarch64-linux-android ]; then
  NDK=${ANDROID_NDK_HOME:-${NDK_HOME:-}}
  [ -n "$NDK" ] && grep -q "^Pkg.Revision = 28.2.13676358\$" "$NDK/source.properties" 2>/dev/null || { echo "set ANDROID_NDK_HOME to NDK 28.2.13676358" >&2; exit 1; }
  TC=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin
  export CC=$TC/aarch64-linux-android34-clang CXX=$TC/aarch64-linux-android34-clang++ AR=$TC/llvm-ar RANLIB=$TC/llvm-ranlib
  STRIP_TOOL=$TC/llvm-strip
  OBJDUMP_TOOL=$TC/llvm-objdump
  COMPILER=$CXX
  HOST_ARGS=(--host="$CROSS")
  cat > "$WORK/android.ini" <<EOF
[binaries]
c = '$CC'
cpp = '$CXX'
ar = '$AR'
strip = '$STRIP_TOOL'
pkg-config = 'pkg-config'

[host_machine]
system = 'android'
cpu_family = 'aarch64'
cpu = 'aarch64'
endian = 'little'
EOF
  MESON_CROSS=(--cross-file "$WORK/android.ini")
elif [ -n "$CROSS" ]; then
  HOST_ARGS=(--host="$CROSS")
  EXE=.exe
  cat > "$WORK/mingw.ini" <<EOF
[binaries]
c = '$CROSS-gcc'
cpp = '$CROSS-g++'
ar = '$CROSS-ar'
strip = '$CROSS-strip'
windres = '$CROSS-windres'
pkg-config = 'pkg-config'

[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
EOF
  MESON_CROSS=(--cross-file "$WORK/mingw.ini")
fi

case "$TRIPLE" in
  aarch64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=11.0; ARCHFLAGS="-arch arm64" ;;
  x86_64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=10.15; ARCHFLAGS="-arch x86_64" ;;
  *) ARCHFLAGS="" ;;
esac
export CFLAGS="-O2 $ARCHFLAGS"
export CXXFLAGS="-O2 $ARCHFLAGS"
export LDFLAGS="$ARCHFLAGS"
export PKG_CONFIG_PATH=$PREFIX/lib/pkgconfig
export PKG_CONFIG_LIBDIR=$PREFIX/lib/pkgconfig

echo "== FreeType $FREETYPE_VERSION, static, with no optional libraries"
(
  cd "$SRC/freetype-$FREETYPE_VERSION"
  ./configure --prefix="$PREFIX" ${HOST_ARGS[@]+"${HOST_ARGS[@]}"} --enable-static --disable-shared \
    --with-zlib=no --with-bzip2=no --with-png=no --with-harfbuzz=no --with-brotli=no >"$WORK/freetype-configure.out"
  make -j"$JOBS" >/dev/null
  make install >/dev/null
)

echo "== HarfBuzz $HARFBUZZ_VERSION, static, with FreeType and nothing else"
(
  cd "$SRC/harfbuzz"
  meson setup build ${MESON_CROSS[@]+"${MESON_CROSS[@]}"} --prefix="$PREFIX" --libdir=lib --buildtype=release \
    -Ddefault_library=static -Dfreetype=enabled -Dglib=disabled -Dgobject=disabled -Dcairo=disabled \
    -Dicu=disabled -Dgraphite2=disabled -Dchafa=disabled -Dtests=disabled -Ddocs=disabled \
    -Dutilities=disabled -Dintrospection=disabled -Dbenchmark=disabled >"$WORK/harfbuzz-setup.out"
  meson install -C build >/dev/null
)

echo "== ttfautohint $TTFAUTOHINT_VERSION, the command line program only"
STATIC_LINK=""
TA_CACHE=()
TA_MAKE=()
case "$TRIPLE" in
  x86_64-unknown-linux-gnu) STATIC_LINK="-static-libstdc++ -static-libgcc" ;;
  x86_64-pc-windows-msvc) STATIC_LINK="-static"; TA_MAKE=(LDFLAGS="-all-static") ;;
  aarch64-linux-android) STATIC_LINK="-static-libstdc++ -Wl,-z,max-page-size=16384"; TA_CACHE=(ac_cv_have_decl_strerror_r=no) ;;
esac
(
  cd "$SRC/ttfautohint-$TTFAUTOHINT_VERSION"
  LDFLAGS="$LDFLAGS $STATIC_LINK" ./configure --prefix="$PREFIX" ${HOST_ARGS[@]+"${HOST_ARGS[@]}"} ${TA_CACHE[@]+"${TA_CACHE[@]}"} \
    --enable-static --disable-shared --without-qt --without-doc >"$WORK/ttfautohint-configure.out"
  make -j"$JOBS" ${TA_MAKE[@]+"${TA_MAKE[@]}"} >/dev/null
  make install ${TA_MAKE[@]+"${TA_MAKE[@]}"} >/dev/null
)

PROGRAM=$PREFIX/bin/ttfautohint$EXE
[ -f "$PROGRAM" ] || { echo "the build made no $PROGRAM" >&2; exit 1; }

echo "== staging"
STAGE=$WORK/stage
mkdir -p "$STAGE"
cp "$PROGRAM" "$STAGE/ttfautohint$EXE"
if [ -z "$CROSS" ]; then
  strip "$STAGE/ttfautohint$EXE" 2>/dev/null || strip -x "$STAGE/ttfautohint$EXE"
  "$STAGE/ttfautohint$EXE" --version | head -1
else
  "$STRIP_TOOL" "$STAGE/ttfautohint$EXE"
fi

case "$TRIPLE" in
  x86_64-unknown-linux-gnu)
    NEEDED=$(objdump -p "$STAGE/ttfautohint" | awk '/NEEDED/ {print $2}' | sort | tr '\n' ' ')
    for lib in $NEEDED; do
      case "$lib" in libc.so.*|libm.so.*|ld-linux*) ;; *) echo "ttfautohint needs $lib, which is not part of glibc" >&2; exit 1 ;; esac
    done ;;
  *-apple-darwin)
    otool -L "$STAGE/ttfautohint" | tail -n +2 | awk '{print $1}' | while read -r lib; do
      case "$lib" in /usr/lib/libSystem.B.dylib|/usr/lib/libc++.1.dylib) ;; *) echo "ttfautohint needs $lib, which macOS does not have" >&2; exit 1 ;; esac
    done ;;
  aarch64-linux-android)
    "$TC/llvm-readelf" -h "$STAGE/ttfautohint" | grep "Type:.*DYN" >/dev/null || { echo "ttfautohint is not a position-independent executable" >&2; exit 1; }
    NEEDED=$("$OBJDUMP_TOOL" -p "$STAGE/ttfautohint" | awk '/NEEDED/ {print $2}' | sort | tr '\n' ' ')
    for lib in $NEEDED; do
      case "$lib" in libc.so|libm.so|libdl.so) ;; *) echo "ttfautohint needs $lib, which is not part of Android's C library" >&2; exit 1 ;; esac
    done ;;
  x86_64-pc-windows-msvc)
    NEEDED=$("$OBJDUMP_TOOL" -p "$STAGE/ttfautohint.exe" | awk '/DLL Name/ {print tolower($3)}' | sort | tr '\n' ' ')
    for lib in $NEEDED; do
      case "$lib" in kernel32.dll|msvcrt.dll|user32.dll|advapi32.dll|api-ms-win-*) ;; *) echo "ttfautohint.exe needs $lib, which Windows does not have" >&2; exit 1 ;; esac
    done ;;
esac

{
  echo "triple $TRIPLE"
  echo "ttfautohint $TTFAUTOHINT_VERSION $TTFAUTOHINT_PIN"
  echo "freetype $FREETYPE_VERSION $FREETYPE_PIN"
  echo "harfbuzz $HARFBUZZ_VERSION $HARFBUZZ_PIN"
  echo "compiler $($COMPILER --version 2>/dev/null | head -1 || c++ --version | head -1)"
} > "$WORK/build.out"
echo "== done: $STAGE/ttfautohint$EXE"
