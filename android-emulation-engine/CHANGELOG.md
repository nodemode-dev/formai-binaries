# android-emulation-engine changes

## v0.1.7 · 2026-12-25

- Starting a device while one is already running on the port stops with a message. Before, the running device's disk was rewritten and the device shut down at the end.
- A name given to `--only` that is not a check is refused, with the list of checks. Before, the run ended as if nothing was wrong.
- With `--attach` and no `--device`, the screen of the device decides phone or tablet. Before, a phone was reported as faulty.

## v0.1.6 · 2026-12-25

- Two more APKs are run and checked: FormAnything from 0.15.0 on and FormLingo from 0.17.0. FormAnything lists no export, since it saves through the folder sheet only.

## v0.1.5 · 2026-12-25

- Six more APKs are run and checked: FormSubstrate from 0.31.0 on, FormChem from 0.19.0, FormCraft from 0.21.0, FormPromo from 2.16.0, FormRef from 0.51.0 and FormEncoder from 0.19.0. Earlier versions of these stop at the engine's start on Android, which `start` reports.
- FormChem and FormPromo name no `change`, so `background` is skipped for them.

## v0.1.4 · 2026-12-24

- `apps/formmorpheus.json`: FormMorpheus's APK is run and checked too, from FormMorpheus 1.2.0 on. Its exports are the movie file (`.fmo`), the current frame (`.png`) and the HTML page (`.html`). It names no `change`, so `background` is skipped for it.
- An export can be started with JavaScript (`run`) instead of `keys`, for a menu command that has no shortcut.
- `open` hands its file over as the shell user, and indexes it by its full address. As root, Android gives the app no right to read the file, so the check could only fail.
- When the app's page process ends, `start` tries Android's own HTML Viewer. If that fails too, the answer is "could not tell": the device's WebView is broken, not the app.
- README.md: the disk the first boot asks for, as measured, and that the image's WebView showed no page on software emulation.

## v0.1.3 · 2026-12-24

- `apps/formmark.json`: FormMark's APK is run and checked too, from FormMark 0.24.0 on. Its exports are Save As (`.fmark`), Build Font (`.otf`) and Export Icons (`.svg`).
- The sample file for the `open` check can be binary: `base64` in the profile instead of `text`.

## v0.1.2 · 2026-12-24

- An error inside a check is reported as "check broke" with its text, the other checks go on, the report is written, and the exit code is 2. In 0.1.0 and 0.1.1 such an error ended the run with exit code 1, which reads as a fault in the app: both runs on GitHub said so about FormBlocks 0.29.1 and neither had finished.
- The background check presses a button of the app instead of sending a request with the window's key. FormBlocks takes that key out of the page once it is read, and the check broke on it.
- A profile can leave the app's start page first (`enter`). The keyboard and touch checks had measured FormBlocks' start page.
- The sample file is opened before the exports, so that there is something to export. An app that takes a place and then says why it cannot export is "could not tell", not a fault.
- An overlap is found when the middle of one control is covered. FormBlocks' view cube is left out of the measuring.
- Android's own reason is kept when an APK does not install, and only a refusal by Android is a fault.

## v0.1.1 · 2026-12-24

- On GitHub every result is an annotation of the run, so it can be read without signing in.
- A crash of another app on the device, such as the image's own Bluetooth app, is no longer taken for a crash of the app under test.
- An export counts only when a new file arrives; one left from an earlier run no longer hides a fault.
- On software emulation the device is kept as its disk. The snapshot of 0.1.0 was saved and could not be loaded.

## v0.1.0 · 2026-12-24

- The first version: `emulate.py` fetches a pinned Android emulator, tools and Android 14 image, boots a tablet or a phone, installs a Form app's released APK unchanged and runs nine checks on it: package, start, window, exports, open, settings, background, keyboard and touch. It writes `report.md`, `report.json` and screenshots.
- `apps/formblocks.json`, the first app profile.
- Runs with KVM (GitHub's runners) or on software emulation, where the booted device is kept and the next run starts from it.
- The `android-emulation-engine` workflow runs it by hand for any app with a profile, and on pull requests that touch the engine.
