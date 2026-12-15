#!/usr/bin/env bash
# Builds the Form apps' LGPL ffmpeg for Android on arm64 (aarch64-linux-android,
# API level 34) with the Android NDK, from the same pinned sources and with the
# same configure as build/linux.sh, cross-compiled.
#
# NVENC and VA-API do not exist on Android. MediaCodec takes their place for
# H.264 and HEVC: FFmpeg reaches it through the NDK's libmediandk, which every
# Android device carries, so a program started without a Java VM still encodes
# on the device's own hardware, and nothing is bundled beside FFmpeg's libraries.
#
# The archive has the layout of every other target. Android does not let an app
# run a program from its writable storage, so an app takes this archive at build
# time and ships the files in its APK's jniLibs, flat: ffmpeg-<triple> as
# libffmpeg.so, ffprobe-<triple> as libffprobe.so, each library under its own
# name. The programs are position-independent executables whose RUNPATH is
# $ORIGIN/lib-<triple>:$ORIGIN, so they find the libraries in both layouts; the
# libraries carry $ORIGIN. The paths go to the linker in response files, which
# keeps $ORIGIN away from make and the shell.
#
# Needs NDK 28.2.13676358 (ANDROID_NDK_HOME or NDK_HOME), make, pkg-config,
# python3 and curl, on Linux x86_64.
set -euo pipefail

HERE=$(cd "$(dirname "$0")/.." && pwd)
WORK=${WORK:-/tmp/abuild}
DEPS=$WORK/deps-android
OUT=$WORK/install-android
STAGE=$WORK/stage
TRIPLE=aarch64-linux-android
API=34
NDK_VERSION=28.2.13676358
NDK=${ANDROID_NDK_HOME:-${NDK_HOME:-}}
JOBS=$(nproc)

[ -n "$NDK" ] && [ -f "$NDK/source.properties" ] || { echo "set ANDROID_NDK_HOME to the folder of NDK $NDK_VERSION"; exit 1; }
grep -q "^Pkg.Revision = $NDK_VERSION\$" "$NDK/source.properties" || { echo "$NDK is not NDK $NDK_VERSION"; exit 1; }
TC=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin
SYSTEM_LIBS=$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib/$TRIPLE/$API
export CC=$TC/$TRIPLE$API-clang CXX=$TC/$TRIPLE$API-clang++ AR=$TC/llvm-ar NM=$TC/llvm-nm RANLIB=$TC/llvm-ranlib STRIP=$TC/llvm-strip
READELF=$TC/llvm-readelf
mkdir -p "$WORK" "$DEPS"
cd "$WORK"

echo "== fetching and verifying the pinned sources"
python3 - "$HERE" <<'PY'
import hashlib, json, pathlib, sys, urllib.request
here = pathlib.Path(sys.argv[1])
record = json.loads((here / "ffmpeg-licence.json").read_text())["source"]
archives = {"ffmpeg": "ffmpeg-7.1.5.tar.xz", "libopus": "libopus-1.6.1.tar.gz", "libvpx": "libvpx-1.17.0.tar.gz"}
for name, file in archives.items():
    archive = here / "dist" / file
    if not archive.exists():
        archive.parent.mkdir(exist_ok=True)
        print(f"   {file}: fetching {record[name]['url']}")
        urllib.request.urlretrieve(record[name]["url"], archive)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    if digest != record[name]["sha256"]:
        sys.exit(f"{archive.name}: sha256 {digest} is not the recorded {record[name]['sha256']}")
    print(f"   {archive.name}: matches the record")
PY

echo "== libopus"
rm -rf opus-1.6.1 && tar xf "$HERE/dist/libopus-1.6.1.tar.gz"
(cd opus-1.6.1 && CFLAGS="-O2 -fPIC" ./configure --host=$TRIPLE --prefix="$DEPS" --enable-static --disable-shared --disable-doc --disable-extra-programs >/dev/null && make -j"$JOBS" >/dev/null && make install >/dev/null)

echo "== libvpx"
rm -rf libvpx-1.17.0 && tar xf "$HERE/dist/libvpx-1.17.0.tar.gz"
(cd libvpx-1.17.0 && AS=$CC LD=$CC ./configure --target=arm64-android-gcc --prefix="$DEPS" --enable-static --disable-shared --disable-examples --disable-tools --disable-docs --disable-unit-tests --enable-pic >/dev/null && make -j"$JOBS" >/dev/null && make install >/dev/null)

echo "== ffmpeg"
printf -- '-rpath=$ORIGIN/lib-%s:$ORIGIN\n' "$TRIPLE" > "$WORK/rpath-programs.rsp"
printf -- '-rpath=$ORIGIN\n' > "$WORK/rpath-libraries.rsp"
rm -rf ffmpeg-7.1.5 "$OUT" && tar xf "$HERE/dist/ffmpeg-7.1.5.tar.xz"
cd ffmpeg-7.1.5
PKG_CONFIG_PATH="$DEPS/lib/pkgconfig" PKG_CONFIG_LIBDIR="$DEPS/lib/pkgconfig" ./configure \
  --prefix="$OUT" --enable-shared --disable-static --disable-gpl --disable-nonfree --disable-version3 \
  --enable-pic --disable-debug --disable-doc --disable-ffplay --disable-sdl2 --disable-xlib --disable-libxcb \
  --disable-libxcb-shm --disable-libxcb-xfixes --disable-libxcb-shape --disable-alsa --disable-sndio \
  --pkg-config-flags=--static --enable-libvpx --enable-libopus --enable-jni --enable-mediacodec \
  --enable-cross-compile --target-os=android --arch=aarch64 --cpu=armv8-a \
  --cc="$CC" --cxx="$CXX" --ar="$AR" --nm="$NM" --ranlib="$RANLIB" --strip="$STRIP" --pkg-config=pkg-config \
  --extra-cflags="-I$DEPS/include" --extra-ldflags="-L$DEPS/lib -Wl,-z,max-page-size=16384" \
  --extra-ldexeflags="-Wl,@$WORK/rpath-programs.rsp" --extra-ldsoflags="-Wl,@$WORK/rpath-libraries.rsp" > "$WORK/configure.out" 2>&1 \
  || { echo "ffmpeg's configure failed:"; tail -n 25 "$WORK/configure.out"; echo "--- end of ffbuild/config.log:"; tail -n 40 ffbuild/config.log; exit 1; }
grep -q "License: LGPL version 2.1 or later" "$WORK/configure.out" || { echo "configure did not report LGPL 2.1 or later"; exit 1; }
grep -qE "^#define CONFIG_(GPL|NONFREE) 1" config.h && { echo "config.h enables GPL or nonfree code"; exit 1; }
for encoder in H264_MEDIACODEC HEVC_MEDIACODEC LIBVPX_VP9 LIBOPUS; do
  grep -q "^#define CONFIG_${encoder}_ENCODER 1" config_components.h && echo "   ${encoder,,} encoder: enabled" || { echo "   ${encoder,,} encoder: missing"; exit 1; }
done
if [ "${CONFIGURE_ONLY:-}" = 1 ]; then echo "== configure checked, CONFIGURE_ONLY=1 stops here"; exit 0; fi
make -j"$JOBS" >/dev/null
make install >/dev/null

echo "== the shipped layout: programs beside lib-$TRIPLE/, found through RUNPATH"
rm -rf "$STAGE" && mkdir -p "$STAGE/lib-$TRIPLE"
cp "$OUT/bin/ffmpeg" "$STAGE/ffmpeg-$TRIPLE" && cp "$OUT/bin/ffprobe" "$STAGE/ffprobe-$TRIPLE"
cp "$OUT"/lib/lib*.so "$STAGE/lib-$TRIPLE/"

echo "== checks"
for file in "$STAGE/ffmpeg-$TRIPLE" "$STAGE/ffprobe-$TRIPLE" "$STAGE/lib-$TRIPLE"/*.so; do
  "$READELF" -h "$file" | grep "Machine:.*AArch64" >/dev/null || { echo "$(basename "$file") is not an AArch64 ELF"; exit 1; }
  "$READELF" -lW "$file" | awk '$1 == "LOAD" && $NF != "0x4000" {bad=1} END {exit bad}' || { echo "$(basename "$file") is not aligned for 16 KB pages"; exit 1; }
done
for program in "$STAGE/ffmpeg-$TRIPLE" "$STAGE/ffprobe-$TRIPLE"; do
  "$READELF" -h "$program" | grep "Type:.*DYN" >/dev/null || { echo "$(basename "$program") is not a position-independent executable"; exit 1; }
  "$READELF" -d "$program" | grep "(RUNPATH).*\[\$ORIGIN/lib-$TRIPLE:\$ORIGIN\]" >/dev/null || { echo "$(basename "$program") does not look in lib-$TRIPLE and beside itself"; exit 1; }
done
for library in "$STAGE/lib-$TRIPLE"/*.so; do
  "$READELF" -d "$library" | grep "(RUNPATH).*\[\$ORIGIN\]" >/dev/null || { echo "$(basename "$library") does not look beside itself"; exit 1; }
done
echo "   position-independent programs; RUNPATH \$ORIGIN/lib-$TRIPLE:\$ORIGIN on them, \$ORIGIN on the libraries"
for file in "$STAGE/ffmpeg-$TRIPLE" "$STAGE/ffprobe-$TRIPLE" "$STAGE/lib-$TRIPLE"/*.so; do
  for needed in $("$READELF" -d "$file" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'); do
    [ -f "$STAGE/lib-$TRIPLE/$needed" ] && continue
    [ "$needed" != libc++.so ] && [ -f "$SYSTEM_LIBS/$needed" ] || { echo "$(basename "$file") needs $needed, which is neither bundled nor an Android $API system library"; exit 1; }
  done
done
echo "   every library needed is bundled or a public Android $API system library"
echo "== done: $STAGE"
