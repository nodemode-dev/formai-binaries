# How the Apps Use the Binaries

How a Form app finds, downloads, checks and installs a release from here, on the desktop and in an Android APK.

## On the desktop

1. The app ships the set's record (for FFmpeg, a copy of `ffmpeg-licence.json`).
2. On first need, when the program is not already installed (and, for FFmpeg, no FFmpeg is found on the computer), it builds the download address from the record's release and its own platform triple, for FFmpeg `https://github.com/nodemode-dev/formai-binaries/releases/download/ffmpeg-<release>/ffmpeg-lgpl-<release>-<triple>.tar.gz`.
3. If that fails it tries the same path under nodemode-dev/formcut-binaries, the repository's old name. `FORMCUT_FFMPEG_RELEASE` points it at a mirror instead, which is then the only source.
4. It checks every file in the archive against the SHA-256 in its record. If one file differs, nothing is installed.
5. It installs into its data folder (for FFmpeg, the folder `formcut-binaries/ffmpeg-<release>`, kept under the old name so installed builds are still found) and runs the program as a separate process.

Apps that use these builds: FormAvatar, FormCraft, FormCut, FormDAM, FormEncoder, FormLit, FormMorpheus, FormPromo, FormShot, FormTools, FormVFX, FormVis and FormWav (FFmpeg); FormCAD (its workers and EnergyPlus); FormMark (ttfautohint).

## In an Android APK

Android does not let an app run a program from its writable storage, so nothing is downloaded at run time on Android.

1. The app's own Android build script (setup/build_android in the app's repository) downloads the `aarch64-linux-android` archive when the APK is built, from the same address, and checks every file against the same record.
2. It places the files flat in the APK's jniLibs/arm64-v8a folder: FFmpeg's `ffmpeg-aarch64-linux-android` as `libffmpeg.so`, `ffprobe-aarch64-linux-android` as `libffprobe.so`, and the seven libraries under their own names; ttfautohint as `libttfautohint.so`.
3. With `android:extractNativeLibs="true"` and `packaging.jniLibs.useLegacyPackaging = true`, Android installs them as executable files in the app's `nativeLibraryDir`, and the app starts them from there as separate processes.
4. An app's Android build stops while no release carries the Android archive, unless the app's build allows a build without it (FormVis: `FORMAI_ANDROID_ALLOW_MISSING_BINARIES=1`).

An app that ships these files puts the written offer of source and the licence texts in its notices.

## Changing which release an app uses

A new release does nothing on its own. The app takes it when its copy of the record is replaced through a pull request in the app's repository. A desktop app that takes a new FFmpeg record downloads the same desktop files again under the new tag, once.

## Related

[[FFmpeg-Builds]] · [[FormMark-ttfautohint]] · [[Records-and-Archives]]
