#!/usr/bin/env bash
set -euo pipefail

usage() {
  echo "usage: vectorimport/build/vectorimport.sh <triple>" >&2
  echo "  triples: aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-gnu x86_64-pc-windows-msvc" >&2
  echo "  SOURCES names a folder that already holds the pinned archives; WORK names the build folder" >&2
  exit 2
}

[ $# -eq 1 ] || usage
TRIPLE=$1
EXE=""
CONFIGURE=()
case "$TRIPLE" in
  x86_64-unknown-linux-gnu) ;;
  aarch64-apple-darwin) CONFIGURE=(-DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0) ;;
  x86_64-apple-darwin) CONFIGURE=(-DCMAKE_OSX_ARCHITECTURES=x86_64 -DCMAKE_OSX_DEPLOYMENT_TARGET=10.15) ;;
  x86_64-pc-windows-msvc)
    EXE=.exe
    CROSS=x86_64-w64-mingw32
    CONFIGURE=(-DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 -DCMAKE_C_COMPILER="$CROSS-gcc" -DCMAKE_CXX_COMPILER="$CROSS-g++" -DCMAKE_RC_COMPILER="$CROSS-windres") ;;
  *) usage ;;
esac

HERE=$(cd "$(dirname "$0")/.." && pwd)
WORK=${WORK:-/tmp/vectorimport-build}/$TRIPLE
SRC=$WORK/src
JOBS=${JOBS:-$( (nproc || sysctl -n hw.ncpu) 2>/dev/null || echo 2)}
rm -rf "$WORK"
mkdir -p "$SRC"

echo "== fetching and verifying the pinned sources"
PARTS=()
while IFS=$'\t' read -r key version url pin; do
  file=$SRC/$(basename "$url")
  [ -n "$pin" ] || { echo "no pin for $url in the record; nothing is built from an unpinned source" >&2; exit 1; }
  if [ -n "${SOURCES:-}" ] && [ -f "$SOURCES/$(basename "$url")" ]; then
    cp "$SOURCES/$(basename "$url")" "$file"
  else
    curl -fsSL --retry 3 -o "$file" "$url"
  fi
  echo "$pin  $file" | (sha256sum -c - 2>/dev/null || shasum -a 256 -c -) >/dev/null || { echo "$file does not match its pinned sha256" >&2; exit 1; }
  if [ "$key" = boost ]; then
    folder=boost_$(echo "$version" | tr . _)
    tar -xf "$file" -C "$SRC" "$folder/boost" "$folder/LICENSE_1_0.txt"
  else
    folder=$key-$version
    tar -xf "$file" -C "$SRC"
  fi
  [ -d "$SRC/$folder" ] || { echo "$file has no folder $folder" >&2; exit 1; }
  name=$(echo "$key" | tr '[:lower:]' '[:upper:]')
  CONFIGURE+=("-D${name}_SOURCE=$SRC/$folder" "-D${name}_VERSION=$version")
  PARTS+=("$key $version $pin")
done < <(python3 -c '
import json, sys
record = json.load(open(sys.argv[1], encoding="utf-8"))
for part in record["source"]["upstream"]:
    sys.stdout.write("\t".join((part["key"], part["version"], part["url"], part.get("sha256", ""))) + "\n")
' "$HERE/records/vectorimport-licence.json")
RELEASE=$(python3 -c 'import json, sys; sys.stdout.write(json.load(open(sys.argv[1], encoding="utf-8"))["release"])' "$HERE/records/vectorimport-licence.json")

echo "== building"
cmake -S "$HERE" -B "$WORK/build" -DCMAKE_BUILD_TYPE=Release "-DVECTORIMPORT_VERSION=$RELEASE" "${CONFIGURE[@]}" >"$WORK/configure.out"
cmake --build "$WORK/build" --parallel "$JOBS" >"$WORK/compile.out" || { tail -40 "$WORK/compile.out" >&2; exit 1; }

echo "== staging"
STAGE=$WORK/stage
mkdir -p "$STAGE"
cp "$WORK/build/vectorimport$EXE" "$STAGE/"
case "$TRIPLE" in
  x86_64-unknown-linux-gnu)
    mkdir "$STAGE/lib"
    for name in librevenge-0.0.so.0 librevenge-stream-0.0.so.0 libcdr-0.1.so.1; do cp -L "$WORK/build/$name" "$STAGE/lib/$name"; done
    strip "$STAGE/vectorimport"
    strip --strip-unneeded "$STAGE"/lib/* ;;
  *-apple-darwin)
    mkdir "$STAGE/lib"
    for name in librevenge-0.0.0.dylib librevenge-stream-0.0.0.dylib libcdr-0.1.1.dylib; do cp -L "$WORK/build/$name" "$STAGE/lib/$name"; done
    strip "$STAGE/vectorimport"
    strip -x "$STAGE"/lib/*
    codesign --force --sign - "$STAGE"/lib/* "$STAGE/vectorimport" ;;
  x86_64-pc-windows-msvc) "$CROSS-strip" "$STAGE/vectorimport.exe" ;;
esac

echo "== checking what it needs from the system"
case "$TRIPLE" in
  x86_64-unknown-linux-gnu)
    for file in "$STAGE/vectorimport" "$STAGE"/lib/*; do
      for lib in $(objdump -p "$file" | awk '/NEEDED/ {print $2}'); do
        case "$lib" in
          libc.so.*|libm.so.*|ld-linux*|libstdc++.so.6|libgcc_s.so.1) ;;
          *) [ -f "$STAGE/lib/$lib" ] || { echo "$(basename "$file") needs $lib, which is neither in the archive nor part of the system" >&2; exit 1; } ;;
        esac
      done
      if objdump -p "$file" | grep -E 'R(UN)?PATH' | grep -v '\$ORIGIN' >&2; then echo "$(basename "$file") looks for libraries outside its own folder" >&2; exit 1; fi
    done
    if objdump -T "$STAGE/vectorimport" "$STAGE"/lib/* | grep -E ' (socket|connect|getaddrinfo|execve|execvp|posix_spawn|system|popen|fork)$' >&2; then echo "the program can reach the network or start a program" >&2; exit 1; fi ;;
  *-apple-darwin)
    for file in "$STAGE/vectorimport" "$STAGE"/lib/*; do
      for lib in $(otool -L "$file" | tail -n +2 | awk '{print $1}'); do
        case "$lib" in
          /usr/lib/libSystem.B.dylib|/usr/lib/libc++.1.dylib|/usr/lib/libiconv.2.dylib) ;;
          @rpath/*) [ -f "$STAGE/lib/${lib#@rpath/}" ] || { echo "$(basename "$file") needs $lib, which is not in the archive" >&2; exit 1; } ;;
          *) echo "$(basename "$file") needs $lib, which macOS does not have" >&2; exit 1 ;;
        esac
      done
    done ;;
  x86_64-pc-windows-msvc)
    for lib in $("$CROSS-objdump" -p "$STAGE/vectorimport.exe" | awk '/DLL Name/ {print tolower($3)}' | tr -d '\r'); do
      case "$lib" in kernel32.dll|msvcrt.dll|shell32.dll|user32.dll|advapi32.dll|api-ms-win-*) ;; *) echo "vectorimport.exe needs $lib, which Windows does not have" >&2; exit 1 ;; esac
    done ;;
esac

case "$TRIPLE" in
  x86_64-pc-windows-msvc) ;;
  *)
    if [ "$(uname -m)" = "${TRIPLE%%-*}" ] || { [ "$(uname -m)" = arm64 ] && [ "${TRIPLE%%-*}" = aarch64 ]; }; then
      "$STAGE/vectorimport" --version
      printf 'not a drawing at all' > "$WORK/other.txt"
      code=0
      "$STAGE/vectorimport" "$WORK/other.txt" "$WORK/other" || code=$?
      [ "$code" = 2 ] || { echo "the program answered $code to a file that is no drawing" >&2; exit 1; }
    fi ;;
esac

COMPILER=$("$(sed -n 's/^CMAKE_CXX_COMPILER:[A-Z]*=//p' "$WORK/build/CMakeCache.txt" | head -1)" --version | sed -n 1p)
{
  echo "triple $TRIPLE"
  printf '%s\n' "${PARTS[@]}"
  echo "compiler $COMPILER"
} > "$WORK/build.out"
echo "== done: $STAGE"
