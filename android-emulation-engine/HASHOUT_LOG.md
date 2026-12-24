# HASHOUT_LOG · android-emulation-engine

Living context log for `android-emulation-engine/`. The reasons and the choices live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
android-emulation-engine/
├── emulate.py          the command line: setup, boot, check, list
├── engine.json         the version, the pinned Google packages, the devices, the background apps switched off
├── aee/sdk.py          fetches and checks the packages
├── aee/device.py       boots the device; adb, screenshots, the system's save sheet, shared storage
├── aee/page.py         drives the app's window through its WebView's DevTools socket
├── aee/apk.py          reads an APK without a device
├── aee/checks.py       the checks, a registry of functions
├── aee/report.py       report.json and report.md
├── apps/<app>.json     what the checks need to know about one app
├── LICENSE, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## the engine as a whole

### the released APK, on Google's x86_64 image, through its arm64 translator
- refers-to: engine.json :: packages.image-34; aee/page.py
- kind: decision
- logged: v0.1.0 · 2026-12-24

The Form APKs hold `arm64-v8a` only. The emulator does not run arm64 images on an x86_64 machine, and GitHub's Arm runners offer no KVM, so an x86_64 image has to run arm64 code. `google_apis` images do (`ro.product.cpu.abilist` is `x86_64,arm64-v8a`, through libndk_translation); the lighter `google_atd` image does not (`x86_64` alone), which rules it out although it boots faster. Building an x86_64 APK for the test was the other way, and it would test an APK nobody downloads.

The image is `userdebug`. On such a build the WebView opens its DevTools socket for every app, so a release APK can be driven with no change, and `adb root` works. The Play Store images are `user` builds and give neither.

Android 14 because it is the apps' `minSdk`. Another version is one more `image-<api>` entry in engine.json and `--api`.

### it is a tool, not a release
- refers-to: ../README.md; ../.github/workflows/android-emulation-engine.yml
- kind: decision
- logged: v0.1.0 · 2026-12-24

The other folders here publish an archive under a tag because an app installs it. Nobody installs this: formcompiler checks the folder out from `main`. So it has no record, no pack script and no tag. Nothing of Google's is stored here; the packages come from dl.google.com to the machine that runs the engine, each checked against the SHA-256 in engine.json.

## aee/device.py

### boot, SOFTWARE_PACE, keep · no KVM means slow, not impossible
- kind: decision
- logged: v0.1.0 · 2026-12-24

The emulator refuses to start without a CPU accelerator and names its own switch for going on in software, `ANDROID_I_WANT_MY_TCG=yes`; `--accel software` sets it. Every wait is then ten times as long.

Measured on a cloud machine with 2 CPUs, 8 GB and no KVM: a first boot took 589 s with a 2560 by 1600 screen. The first run gave the guest 4 GB and the emulator was killed for memory at 6.2 GB while an app started, so in software the guest gets 2560 MB and the translation cache 768 MB (`-tb-size`), which held at about 3.3 GB. A device booted in software is saved as the snapshot `formai-ready` and the next run resumes it; `--fresh` boots again. With KVM a boot is short and the runner is new each time, so nothing is kept there.

### quiet · Google's own apps are switched off
- refers-to: engine.json :: quiet
- kind: decision
- logged: v0.1.0 · 2026-12-24

On the first boot the search app, Play services and others start by themselves; on software emulation the load was 28 and they hit ANR limits before the app under test got a turn. They are disabled for the user, not removed. DocumentsUI, the WebView, the media store and the keyboard stay, since the checks need them.

## emulate.py

### do_check · --attach and a real phone
- kind: decision
- logged: v0.1.0 · 2026-12-24

The `start` check clears the app's data so that a first start is a first start. On an emulator that costs nothing; on a person's phone it would erase their work, so with `--attach` a device that is not an emulator and already has the app is refused until `--erase` is given. A real device also keeps its own settings and background apps: `quiet` runs only on a device the engine booted. A phone that is not `userdebug` gives no DevTools for a release APK, so there only `package`, `start` (as could not tell) and the crash report are of use.

## aee/apk.py

### native_files · the wheels are inside Chaquopy's archives
- kind: decision
- logged: v0.1.0 · 2026-12-24

zipalign and most tools look at `lib/` only. In a Chaquopy app numpy, cryptography, pydantic-core and the standard library's extensions are `.so` files inside `assets/chaquopy/*.imy`, which are zip archives, and they are unpacked and loaded on the device like any other. They count for the 16 KB rule as much, so they are read too. FormBlocks 0.29.1: 92 native files, all arm64, every LOAD segment aligned for 16 KB.

## aee/checks.py

### states · could not tell is not a pass
- kind: decision
- logged: v0.1.0 · 2026-12-24

A check that could not reach an answer (a sheet that never opened with no claim made, a window that did not answer) says so and does not fail the app. `fail` is kept for a fault that was seen: a notice that claims a save while no file is there, a value gone after a restart.

### exports · cancel first, then save
- kind: decision
- logged: v0.1.0 · 2026-12-24

Each export runs twice. The first sheet is cancelled, and the window must claim nothing; the second is saved, and a new file with bytes in it must lie in shared storage. The notice alone is never believed: that a window says "downloaded" with no file anywhere is the fault this check exists for.
