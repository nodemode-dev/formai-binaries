# FFmpeg Builds

The LGPL FFmpeg that the media apps (FormCut, FormDAM, FormEncoder, FormLit, FormTools, FormVFX, FormVis, FormWav) download on first use, one archive per platform. FFmpeg 7.1.5 is built with `--disable-gpl --disable-nonfree --disable-version3` as shared libraries found through a relative path, with libopus 1.6.1 and libvpx 1.17.0 (BSD-3-Clause) built into libavcodec. The README is the full reference.

## Layout

| Path | What lives there |
| --- | --- |
| `build/linux.sh` | Linux x86_64 on glibc 2.35, with NVIDIA NVENC (header-only, driver loaded at run time) and VA-API (libva and libdrm bundled beside FFmpeg's libraries) |
| `build/windows-cross.sh` | Windows x86_64 cross-built with mingw-w64, with Media Foundation, NVENC and AMD AMF encoders, all loaded at run time |
| `build/android.sh` | Android arm64 (API level 34) with NDK 28.2.13676358, the same configure as Linux, with MediaCodec through the system's `libmediandk` in place of NVENC and VA-API |
| `update_record.py` | Writes one target into `ffmpeg-licence.json` from the staged files |
| `pack_release.py` | Packs and checks the archives, the source asset and `SHA256SUMS` |
| `ffmpeg-licence.json` | The record the apps ship |
| `.github/workflows/build.yml` | Builds Linux and Windows, by hand |
| `.github/workflows/build-android.yml` | Builds Android and publishes a release with all five targets |

## Targets

| Triple | Platform | Built by |
| --- | --- | --- |
| `aarch64-apple-darwin` | macOS 11 and later, Apple silicon | The build Mac |
| `x86_64-apple-darwin` | macOS 11 and later, Intel | The build Mac |
| `x86_64-unknown-linux-gnu` | Linux x86_64, glibc 2.35 and later | `build/linux.sh` in the `build` workflow |
| `x86_64-pc-windows-msvc` | Windows x86_64 | `build/windows-cross.sh` in the `build` workflow |
| `aarch64-linux-android` | Android 14 (API level 34) and later, arm64-v8a | `build/android.sh` in the `build-android` workflow |

## How it works

Each script downloads the pinned FFmpeg, libopus and libvpx archives (and, for Linux, libva and libdrm) into the dist folder, refuses any that does not match its SHA-256, and builds. The Linux and Android scripts stage `ffmpeg-<triple>`, `ffprobe-<triple>` and `lib-<triple>/`, one file per library; the Windows script leaves its build in `install-win`. None of them copies the licence documents. `update_record.py` reads the staged files (with objdump; for Windows `x86_64-w64-mingw32-objdump`; for Android the NDK's `llvm-objdump`) and records the configure line FFmpeg compiled into libavutil, every file's size and SHA-256, and the system libraries imported. `pack_release.py` checks every file against the record and writes reproducible archives, so packing the same files again gives the same hashes.

The apps choose an encoder by test-encoding each candidate, so an encoder whose hardware or driver is missing is skipped rather than chosen.

## The Android build

`build/android.sh` refuses a build in which a program is not a position-independent executable, a RUNPATH differs from `$ORIGIN/lib-aarch64-linux-android:$ORIGIN`, a file is not an AArch64 ELF aligned for 16 KB pages, or a file needs anything beyond the bundled libraries and public Android system libraries. How an app packs it into an APK is on [[Using-the-Binaries]].

Because every app reads one `release` from the record, the Android archive goes out in a new release that carries all five targets: `build-android` takes the four desktop archives of the release the record names, checks them against its `SHA256SUMS` and the record, and repacks them unchanged beside the Android one ([[Releasing]]).

## The contract

1. `--disable-gpl --disable-nonfree` stays in every configure; the record's `licence_gates` and the tests hold it.
2. Libraries stay shared and replaceable, found through a relative path, as the LGPL asks.
3. A changed build is a new release name; the archive names and layout of a published release never change.
4. The exact source of every target is attached to its release, with the configure line in the record.

## Gotchas

- The apps build the download address from the tag and file names, and fall back to the old formcut-binaries address, so renaming anything breaks every installed app.
- `FORMCUT_FFMPEG_RELEASE` points an app at a mirror, which is then its only source.
- The apps keep the install folder name `formcut-binaries/ffmpeg-<release>` on disk, so builds already installed are still found.

## Related

[[Records-and-Archives]] · [[Using-the-Binaries]] · [[Releasing]]
