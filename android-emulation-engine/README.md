# android-emulation-engine

Runs a Form app's released Android APK on an emulated Android 14 device, drives its window the way a person would, and says in plain words what works and what does not, with screenshots. formcompiler runs it on every APK it builds, and anyone (a chat included) can run it on an x86_64 Linux machine.

It tests the APK people download, unchanged. The Form APKs hold arm64 code only; Google's `google_apis` x86_64 image runs arm64 apps through its own translator, and because it is a `userdebug` build it lets DevTools into every WebView, so no debug build and no test code in the app are needed.

## Run it

```bash
python3 android-emulation-engine/emulate.py check formblocks --release 0.29.1 --out report
python3 android-emulation-engine/emulate.py check formblocks --apk path/to/formblocks-0.30.0-android-arm64.apk --out report
```

The first run downloads the pinned emulator, tools and Android image from Google (2.0 GB, 5.3 GB unpacked; the emulator then asks for 7.4 GB free, so allow 13 GB) into `~/.cache/formai/android-emulation-engine`, or the folder `FORMAI_EMULATION_HOME` names. `report/report.md` is the result to read, `report/report.json` the same for programs; the screenshots, `emulator.log` and `logcat.txt` lie beside them.

| Command | What it does |
| --- | --- |
| `emulate.py setup` | fetches the packages and nothing else |
| `emulate.py boot [--device phone]` | boots a device and leaves it running; prints its serial |
| `emulate.py check APP ... --attach SERIAL` | uses a device that already runs, a real phone over USB included |
| `emulate.py list` | the apps with a profile, and the checks |

`check` also takes `--device tablet` (1280 by 800, the default) or `phone` (with `--attach` and no `--device`, the device's own screen decides), `--only exports,settings` for some of the checks, `--keep` to leave the device running, and `--accel auto`, `kvm` or `software`.

| Exit code | Meaning |
| --- | --- |
| 0 | no check found a fault |
| 1 | a check found a fault in the app |
| 2 | the engine could not run, or one of its checks broke; the report says which, and a broken check says nothing about the app |

Needs: x86_64 Linux, Python 3.11 or newer (standard library only), `unzip`, 8 GB of memory and `/dev/kvm`. GitHub's Ubuntu runners have KVM.

**Without KVM** the engine falls back to software emulation and gives every wait ten times as long. The first boot takes about 11 minutes on 2 CPUs; the device is kept, and later boots take about 4 to 9, unless `--fresh` is given. On the machine it was last tried on, the image's WebView could show no page at all this way, in any app, so `start` answered `could not tell` and the checks that need the window were skipped: use a machine with KVM for those. HASHOUT_LOG.md has the measurements.

**On a real phone** the checks erase the app's data, so a phone that already has the app is refused until `--erase` is added.

## The checks

| Name | Question | Fault in FORMAI-ANDROID-GUIDE.md |
| --- | --- | --- |
| `package` | Is every native file arm64 and fit for 16 KB pages, is `minSdk` 34, does it refuse `file:` addresses, is it not debuggable? | section 11 |
| `start` | Does it install, start its engine and show its window? | |
| `window` | Does the page get WebGL2 and the right layout, with no script error and nothing wider than the screen? | |
| `exports` | Does each export open Android's save sheet, does a cancelled one claim nothing, and does the file arrive in shared storage with bytes in it? | 1 and 2 |
| `open` | Does a file handed over by another app open? | 1, step 6 |
| `settings` | Is what the window kept still there after a restart? | 3 |
| `background` | After 90 seconds frozen, does a change made in the engine show in the window? | 4 |
| `keyboard` | Does the keyboard open and stay for a tapped field, with the field in view and its cursor kept? | 5 |
| `touch` | Are controls at least 36 px, and does none overlap another? | 6, in part |

Each answers `works`, `FAULT`, `could not tell` or `skipped`. `could not tell` never counts as a pass.

## Add an app

Write `apps/<app>.json`, named as the app's entry in formcompiler's `apps/`. Start from `apps/formblocks.json`, or from `apps/formmorpheus.json` for an app that needs an open document before it can export. No code changes.

| Field | What it holds |
| --- | --- |
| `package`, `activity`, `repository`, `title` | the app |
| `ready` | JavaScript that is true once the window can be used |
| `notice`, `claims` | JavaScript that answers the text of the notice line, and a pattern of the words that claim a save |
| `exports` | one entry per export: the `keys` or the JavaScript (`run`) that start it, optionally `before`, `wait`, `click` and `seconds`, and `file`, the name pattern to look for |
| `open` | a small sample file (`text`, or `base64` for a binary one), its type, and JavaScript that is true once it is open |
| `enter` | optional: JavaScript that leaves a start page (`run`), and JavaScript that is true once it is gone (`done`) |
| `change` | a change that reaches the window through its live link: its `name`, the button to `click`, and JavaScript that `count`s it in the window; without it `background` is skipped |
| `buttons` | the selector for the controls `touch` measures |

A new kind of check is one function in `aee/checks.py` with `@check(name, title)`.

## In formcompiler

The `android-check` job of `release.yml` runs after the android extra, on the APK that release just built. It is a report: a fault is a warning and a table in the job summary, and no release waits for it. An app with no profile here is skipped with a notice. It holds no secret.

## What it cannot show

A real phone's speed, graphics driver, memory pressure, the maker's own keyboard and file manager, cloud drives in the save sheet, and how touch feels. The image's WebView is the one it shipped with, older than an updated phone's. The ten minute device script in FORMAI-ANDROID-GUIDE.md section 11 is still worth doing before a big release.

## Licence

Apache-2.0 ([`LICENSE`](LICENSE)). The Android emulator, tools and system image are Google's, come from Google's servers under the [Android SDK licence](https://developer.android.com/studio/terms) to the machine that runs this, and are neither in this repository nor in its releases. Running the engine accepts that licence.
