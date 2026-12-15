#!/usr/bin/env bash
# Builds GNU LibreDWG's dwg2dxf and dxf2dwg for Android on arm64
# (aarch64-linux-android, API level 34) with NDK 28.2.13676358, statically, as
# FormCAD's setup/build_dwg builds them for the desktop, and stages the archive
# folder dwg-gpl-<release>-aarch64-linux-android with the notices of
# tools/stage_notices.py. The programs are GPL-3.0-or-later and stay separate
# programs: FormCAD starts them and never links them.
#
#   formcad/build/dwg-android.sh 0.14
#
# Needs the NDK (ANDROID_NDK_HOME or NDK_HOME), make, curl and python3, on
# Linux x86_64. The archive folder is written under $WORK/stage.
set -euo pipefail

HERE=$(cd "$(dirname "$0")/.." && pwd)
RELEASE=${1:?usage: formcad/build/dwg-android.sh <release>, e.g. 0.14}
VERSION=0.14
SOURCE_SHA256=62ebb73b984f865960f20ed26619ea5f8789d5e3fd088fa40a2598384da81275
TARBALL=libredwg-$VERSION.tar.xz
TRIPLE=aarch64-linux-android
API=34
NDK_VERSION=28.2.13676358
NDK=${ANDROID_NDK_HOME:-${NDK_HOME:-}}
WORK=${WORK:-/tmp/dwg-android}
FOLDER=dwg-gpl-$RELEASE-$TRIPLE
OUT=$WORK/stage/$FOLDER
JOBS=$(nproc)

[ "${RELEASE%%-*}" = "$VERSION" ] || { echo "release $RELEASE is not of LibreDWG $VERSION"; exit 1; }
[ -n "$NDK" ] && [ -f "$NDK/source.properties" ] || { echo "set ANDROID_NDK_HOME to the folder of NDK $NDK_VERSION"; exit 1; }
grep -q "^Pkg.Revision = $NDK_VERSION\$" "$NDK/source.properties" || { echo "$NDK is not NDK $NDK_VERSION"; exit 1; }
TC=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin
SYSTEM_LIBS=$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib/$TRIPLE/$API
export CC=$TC/$TRIPLE$API-clang CXX=$TC/$TRIPLE$API-clang++ AR=$TC/llvm-ar RANLIB=$TC/llvm-ranlib STRIP=$TC/llvm-strip
READELF=$TC/llvm-readelf
mkdir -p "$WORK"
cd "$WORK"

echo "== $TARBALL, checked against its pinned SHA-256"
[ -f "$TARBALL" ] || curl -fsSL --retry 3 -o "$TARBALL" "https://ftp.gnu.org/gnu/libredwg/$TARBALL"
echo "$SOURCE_SHA256  $TARBALL" | sha256sum -c --quiet - || { echo "$TARBALL does not match the pinned SHA-256"; exit 1; }

echo "== LibreDWG $VERSION, static, the programs only"
rm -rf "libredwg-$VERSION" prefix
tar -xf "$TARBALL"
(
  cd "libredwg-$VERSION"
  LDFLAGS="-Wl,-z,max-page-size=16384" ./configure --host=$TRIPLE --prefix="$WORK/prefix" --disable-shared --enable-static \
    --disable-bindings --disable-python --disable-docs --disable-werror --disable-Werror --enable-release > "$WORK/configure.out" 2>&1 \
    || { echo "LibreDWG's configure failed:"; tail -n 30 "$WORK/configure.out"; exit 1; }
  make -j"$JOBS" >/dev/null
  make install >/dev/null
)

echo "== staging $FOLDER"
rm -rf "$OUT" && mkdir -p "$OUT"
for tool in dwg2dxf dxf2dwg; do
  cp "$WORK/prefix/bin/$tool" "$OUT/$tool"
  "$STRIP" "$OUT/$tool"
done

echo "== checks"
for tool in dwg2dxf dxf2dwg; do
  "$READELF" -h "$OUT/$tool" | grep "Machine:.*AArch64" >/dev/null || { echo "$tool is not an AArch64 ELF"; exit 1; }
  "$READELF" -h "$OUT/$tool" | grep "Type:.*DYN" >/dev/null || { echo "$tool is not a position-independent executable"; exit 1; }
  "$READELF" -lW "$OUT/$tool" | awk '$1 == "LOAD" && $NF != "0x4000" {bad=1} END {exit bad}' || { echo "$tool is not aligned for 16 KB pages"; exit 1; }
  for needed in $("$READELF" -d "$OUT/$tool" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'); do
    [ "$needed" != libc++.so ] && [ -f "$SYSTEM_LIBS/$needed" ] || { echo "$tool needs $needed, which is not an Android $API system library"; exit 1; }
  done
done
echo "   AArch64, position-independent, 16 KB pages, only Android $API system libraries needed"

python3 "$HERE/tools/stage_notices.py" --kind dwg --stage "$OUT" --release "$RELEASE" --triple "$TRIPLE"
echo "$("$CC" --version | head -1), NDK $NDK_VERSION" > "$WORK/toolchain.txt"
echo "== done: $OUT"
