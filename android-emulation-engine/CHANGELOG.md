# android-emulation-engine changes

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
