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

Measured on a cloud machine with 2 CPUs, 8 GB and no KVM: a first boot took 589 s with a 2560 by 1600 screen. The first run gave the guest 4 GB and the emulator was killed for memory at 6.2 GB while an app started, so in software the guest gets 2560 MB and the translation cache 768 MB (`-tb-size`), which held at about 3.3 GB. With KVM a boot is short and the runner is new each time, so nothing is kept there.

### boot, READY · a kept device is its disk, not a snapshot
- kind: fix (replaces the snapshot of v0.1.0)
- logged: v0.1.1 · 2026-12-24

v0.1.0 saved a snapshot after the first boot and resumed it. It saved in 3 s and never loaded: the emulator answered "Length mismatch: : 0x4000000 in != 0x10000" for a nameless block of memory and booted from nothing, without saying so to the engine. What makes a first boot long is Android preparing its own apps, and that stays on the device's disk, so the disk is what is kept. The file `formai-ready` in the device's folder holds the SHA-256 of the image it was made from; another image, or `--fresh`, makes a new device. On the machine above the first boot took about 11 minutes and two boots from the kept disk 232 s and 213 s, with Google's apps still switched off.

`svc bluetooth disable` runs after every boot: the image's Bluetooth app aborts and restarts about every 110 seconds on software emulation, and the switch does not last over a restart.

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

## aee/report.py

### annotation · the result can be read without signing in
- kind: feature
- logged: v0.1.1 · 2026-12-24

GitHub shows a run's logs, job summary and artifacts to signed-in people only, but its annotations to anyone who can open the run. The first run on GitHub (pull request #37) said only that there was a fault, and where was out of reach for the chat that has to fix it. On a runner each result is now one annotation, a warning for a fault and a notice otherwise. GitHub shows at most ten of each per step; there are nine checks.

## apps/formmark.json

### exports, open, change · a dialog with two steps, a question, and a button that needs a name
- kind: decision
- logged: v0.1.3 · 2026-12-24

Build Font and Export Icons show a dialog, work, and then list the files. `wait` is asked every half second: it presses the dialog's main button once (the dialog is marked with `data-aee`) and is true when the list holds a file of the right kind; `click` then presses that file's Save.

`enter` opens a demo, which is an unsaved copy, so FormMark asks about it before the sample opens. `opened` answers that question with Open without Saving, as a person who only looked would.

`change` adds a glyph. Its button needs a name in the field beside it, a new one each time, so the expression writes the name and answers the button.

The sample is a packed `.fmark` project with one drawn letter, 3 KB, kept as `base64`.

Run in Chromium against FormMark 0.24.0's window with a stand-in for its Android shell, at 1280 by 752 and 412 by 840: every expression answers as the checks need. Not yet run on the emulated device: the machine this was written on has no KVM.

## aee/checks.py

### background, seen_after · the app's own button, not its key
- refers-to: apps/formblocks.json :: change
- kind: fix
- logged: v0.1.2 · 2026-12-24

The check sent a request with the window's key, read from the page. FormBlocks deletes the key from the page as soon as it has read it, so the header was empty, Python raised a TypeError, and the run ended with exit code 1, the code for a fault in the app. The first two runs on GitHub were reported as a fault in FormBlocks for that reason alone.

The check now presses a button whose effect reaches the window only through its live link (FormBlocks: New Tab). That is also what a person does, and no check has to hold a key.

### states · a broken check is its own state
- refers-to: ../emulate.py :: run_checks, do_check; report.py :: ORDER, WORDS, stopped
- kind: fix
- logged: v0.1.2 · 2026-12-24

Python ends with exit code 1 on any uncaught error, and 1 meant a fault. Every error in a check is now caught and reported as `broken`, with its text, and the run ends with 2; an error outside the checks ends with 2 as well and is an annotation on GitHub. The workflow also treats a run without a report as an engine that did not work.

### touch · five points, not the middle
- kind: fix
- logged: v0.1.2 · 2026-12-24

A control counted only when the page answered it at its middle point, so a button lying under another one was dropped before the overlaps were looked for, which is the very case the check is for. It now counts when any of five points answers. FormBlocks' Step Back touch key under the view buttons at the lower right was found this way.

### Run.crash · only the app's own crash counts
- kind: fix
- logged: v0.1.1 · 2026-12-24

It took any line with a signal in Android's crash log, so the image's Bluetooth app, which aborts by itself, could have been reported as the app stopping. The lines are now grouped by the process that wrote them, and a group counts only when it names the app's package, or its last 15 characters in brackets, which is how libc writes a process name.

### one_export · only a new file counts
- kind: fix
- logged: v0.1.1 · 2026-12-24

The files present are listed before the export starts. On a kept device a file left by an earlier run would otherwise have hidden a window that claims a download and writes nothing.

### states · could not tell is not a pass
- kind: decision
- logged: v0.1.0 · 2026-12-24

A check that could not reach an answer (a sheet that never opened with no claim made, a window that did not answer) says so and does not fail the app. `fail` is kept for a fault that was seen: a notice that claims a save while no file is there, a value gone after a restart.

### exports · cancel first, then save
- kind: decision
- logged: v0.1.0 · 2026-12-24

Each export runs twice. The first sheet is cancelled, and the window must claim nothing; the second is saved, and a new file with bytes in it must lie in shared storage. The notice alone is never believed: that a window says "downloaded" with no file anywhere is the fault this check exists for.
