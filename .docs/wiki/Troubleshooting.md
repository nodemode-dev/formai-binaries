# Troubleshooting

Real failure modes, taken from the commit history, the READMEs and the build scripts, each with its fix.

## Building and packing

| Symptom | Cause | Fix |
| --- | --- | --- |
| A build script stops: an archive "is not the pinned archive" | A downloaded source does not match the SHA-256 the script pins | Delete it from the dist folder and run again; if upstream changed the file, the pin must change in a reviewed pull request |
| `pack_release.py` packs nothing | A staged file differs from its record entry | Re-record the build with `update_record.py` from the staged files, or stage the exact recorded build |
| `update_record.py` cannot read a build | objdump is missing for that target | Install objdump; `x86_64-w64-mingw32-objdump` for Windows; the NDK's `llvm-objdump` on PATH for Android |
| `build/android.sh` refuses a build | A program is not position-independent, a RUNPATH differs, a file is not aligned for 16 KB pages, or a file needs a library outside the bundle and Android's public system libraries | Fix the build; the check is the point. `ANDROID_NDK_HOME` (or `NDK_HOME`) must name NDK 28.2.13676358 |
| `formmark/build/ttfautohint.sh` stopped on macOS with an unbound variable | macOS's bash 3.2 treats an empty array as unset under `set -u` | Fixed on main (aa2350e, 2026-12-16) |
| `ttfautohint.exe` needed `libgcc_s_seh-1.dll` | It was not linked fully static | Fixed on main (aa2350e): linked with libtool's `-all-static` |
| The macOS arm64 ttfautohint job was cancelled before it started | GitHub cancelled the macos-14 runner job | Fixed on main (d63a2bf): the job runs on macos-15 and still targets macOS 11.0 |
| `formcad-preflight` cannot check out FormCAD | It compares the records with the copies inside the FormCAD repository and needs read access to it | Give the workflow's token read access to the nodemode-dev/formCAD repository |

## Publishing

| Symptom | Cause | Fix |
| --- | --- | --- |
| A workflow publishes nothing and says the tag exists | The release name is already published, and published tags are never replaced | Leave the input empty (the next free name is taken) or give a new name such as `1.8.4-2` |
| An app still downloads the old release after a new one is out | The app pins the release in its own copy of the record | Put the filled record into the app through a pull request ([[Using-the-Binaries]]) |
| The record in git disagrees with the latest release | The filled record has not come back through a pull request yet | Take it from the release assets or the run's artifacts and open the pull request ([[Releasing]]) |

## In the apps

| Symptom | Cause | Fix |
| --- | --- | --- |
| An app cannot download FFmpeg | The address under formai-binaries failed | The app tries formcut-binaries next; `FORMCUT_FFMPEG_RELEASE` points it at a mirror, which is then its only source |
| An app's Android build stops: no Android archive | The release the app's record names has no `aarch64-linux-android` target | Use a record whose release carries Android; FormVis also accepts `FORMAI_ANDROID_ALLOW_MISSING_BINARIES=1` to build without video |
| An app reports a changed file and installs nothing | A downloaded file's SHA-256 differs from the record | Expected protection: check the mirror or the download, never edit the record to match |

## Related

[[Releasing]] · [[Development-Workflow]] · [[Records-and-Archives]]
