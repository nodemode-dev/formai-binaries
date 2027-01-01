# formai-binaries

The programs the Form apps depend on and do not carry in their installers,
published as release archives for every app of the family to download and
verify when it needs them. Each set has its own folder or section and its own
release tags:

- **ffmpeg**, the LGPL builds the media apps use, one archive per platform.
  The rest of this page describes them.
- **FormCAD's workers**, the two LGPL programs behind its geometry kernel
  and its mesher, the GPL BIM worker it runs as a separate process, and
  EnergyPlus version 26.2.0, unmodified files of its official release archives
  that FormCAD installs on request for its energy study. They have their own folder and page: [`formcad/`](formcad/README.md).
- **FormMark's ttfautohint**, the program that adds TrueType hinting to the
  fonts FormMark builds, under the FreeType License with LGPL gnulib code
  inside. It has its own folder and page: [`formmark/`](formmark/README.md).
- **vectorimport**, the program that reads `.cdr` and `.cmx` drawings into SVG
  for the drawing apps, over libcdr (MPL-2.0, unmodified). It has its own folder
  and page: [`vectorimport/`](vectorimport/README.md).
- **formvector**, the vector library FormPath, FormMorpheus, FormVis and
  FormDesign share: the document engine, the drawing and editing tools, their icons, settings and
  strings, as TypeScript source under Apache-2.0. See [formvector](#formvector)
  below and its page, [`formvector/`](formvector/README.md).
- **formsync**, the audio sync FormCut and FormWav share: separately recorded
  clips lined up by their sound, with the drift of their clocks, as a Python
  package under Apache-2.0. See [formsync](#formsync) below and its page,
  [`formsync/`](formsync/README.md).
- **formtranslate**, translation on the person's own computer: FormLingo's
  engine and models, a translation memory, terms and exchange files, as Python
  source under Apache-2.0, and a worker program per platform for apps that are
  not Python. FormPDF and form.md use it. See its page, [`formtranslate/`](formtranslate/README.md).
- **ctranslate2's wheels**, the engine FormLingo, FormPDF and FormAT translate
  and recognise speech with, built from CTranslate2's unchanged source (MIT)
  without Intel's libraries, for Linux, Windows and Intel Macs. See their page,
  [`ctranslate2-wheels/`](ctranslate2-wheels/README.md).
- **formlink**, how the Form apps on one computer see each other and send work
  to each other: the contract, a JSON schema, and small Python, TypeScript and
  Go packages, under Apache-2.0. See [formlink](#formlink) below and its page,
  [`formlink/`](formlink/README.md).
- **form3d**, the 3D Rust engine the 3D apps share: FormRig's document,
  skinning, weights, controls, face and morph crates, and the family's wgpu
  viewport `form3d-view`, as Rust source under Apache-2.0. See [form3d](#form3d) below and its page, [`form3d/`](form3d/README.md).
- **form3d-bodies**, the body data form3d's `frg-body` reads: the Momentum
  Human Rig (Apache-2.0) and the MPFB2 base mesh and targets (CC0), converted
  into F3BODY files at pack time from pinned upstream files. See
  [form3d-bodies](#form3d-bodies) below and its page, [`form3d-bodies/`](form3d-bodies/README.md).
- **Nine more form3d data packs**, each with its own page:
  [`form3d-anatomy/`](form3d-anatomy/README.md), [`form3d-basemeshes/`](form3d-basemeshes/README.md),
  [`form3d-ellie/`](form3d-ellie/README.md), [`form3d-gnm/`](form3d-gnm/README.md),
  [`form3d-groom/`](form3d-groom/README.md), [`form3d-looks/`](form3d-looks/README.md),
  [`form3d-motion/`](form3d-motion/README.md), [`form3d-poses/`](form3d-poses/README.md) and
  [`form3d-vision/`](form3d-vision/README.md).

- **formremote**, the program FormTools starts when one person helps another
  on the same private network, in Rust under Apache-2.0, one archive per
  platform. It has its own folder and page: [`formremote/`](formremote/README.md).

- **android-emulation-engine**, which runs a Form app's released Android APK on
  an emulated Android 14 device and reports what works, for formcompiler and for
  anyone with an x86_64 Linux machine. It is a tool and publishes no release. See
  its page, [`android-emulation-engine/`](android-emulation-engine/README.md).

A dependency another Form app needs later gets its own folder and its own
release tags here in the same way.

## ffmpeg

An app does not ship ffmpeg inside its installer: on first run, when
no ffmpeg is found, it downloads the archive for its machine from a release
here and checks every file against the SHA-256 recorded in
[`ffmpeg-licence.json`](ffmpeg-licence.json), a copy of which each app carries. If
one file differs, nothing is installed.

This repository was called `formcut-binaries` before, because FormCut was the
first app to use it. The old address, `https://github.com/nodemode-dev/formcut-binaries`,
keeps working, and builds made before the rename download from it, so release
tags, file names and archive layout have not changed and never will for a
published release. The apps that use these builds today are FormAvatar, FormCraft,
FormCut, FormDAM, FormEncoder, FormLit, FormMorpheus, FormPromo, FormShot,
FormTools, FormVFX, FormVis and FormWav.

This repository holds text only. The binaries live on the
[releases](https://github.com/nodemode-dev/formai-binaries/releases) page, never
in the git history.

## What a release holds

A release is tagged `ffmpeg-<release>`: the FFmpeg version, as in `ffmpeg-7.1.5`, or that version with a rebuild number when the same FFmpeg is built again, as in `ffmpeg-7.1.5-2`, so a published release is never replaced. The record's `release` field holds the name, and `update_record.py` writes it with each build's files. A release carries:

| Asset | What it is |
| --- | --- |
| `ffmpeg-lgpl-7.1.5-aarch64-apple-darwin.tar.gz` | macOS, Apple silicon |
| `ffmpeg-lgpl-7.1.5-x86_64-apple-darwin.tar.gz` | macOS, Intel |
| `ffmpeg-lgpl-7.1.5-x86_64-unknown-linux-gnu.tar.gz` | Linux, x86_64 |
| `ffmpeg-lgpl-7.1.5-x86_64-pc-windows-msvc.tar.gz` | Windows, x86_64 |
| `ffmpeg-lgpl-7.1.5-aarch64-linux-android.tar.gz` | Android 14 (API level 34) and later, arm64, from the first release that carries it; see [Android](#android) |
| `ffmpeg-7.1.5.tar.xz`, `libopus-1.6.1.tar.gz`, `libvpx-1.17.0.tar.gz` | the source these were built from |
| `SHA256SUMS` | the SHA-256 of every asset |

The table shows the names of `ffmpeg-7.1.5`; a later release puts its own name
in the same place (`ffmpeg-lgpl-7.1.5-2-<triple>.tar.gz`).

| Triple | Platform | Built by |
| --- | --- | --- |
| `aarch64-apple-darwin` | macOS 11 and later, Apple silicon | the build Mac |
| `x86_64-apple-darwin` | macOS 11 and later, Intel | the build Mac |
| `x86_64-unknown-linux-gnu` | Linux, x86_64, glibc 2.35 and later | `build/linux.sh`, `build` workflow |
| `x86_64-pc-windows-msvc` | Windows, x86_64 | `build/windows-cross.sh`, `build` workflow |
| `aarch64-linux-android` | Android 14 (API level 34) and later, arm64-v8a | `build/android.sh`, `build-android` workflow |

Each archive holds one folder of the same name:

```
ffmpeg-lgpl-7.1.5-<triple>/
  ffmpeg-<triple>          (ffmpeg-<triple>.exe on Windows)
  ffprobe-<triple>
  lib-<triple>/            the seven FFmpeg libraries, found through a relative path
  LGPL-2.1.txt
  THIRD-PARTY-NOTICES.txt
  ffmpeg-licence.json
```

An app builds the download address as
`https://github.com/nodemode-dev/formai-binaries/releases/download/ffmpeg-<version>/ffmpeg-lgpl-<version>-<triple>.tar.gz`,
and tries the same path under `nodemode-dev/formcut-binaries` if that fails (builds
made before the rename try only that one), so the tag and the file names must be
exactly these. `FORMCUT_FFMPEG_RELEASE` points an app at a mirror holding the
same files, and is then the only source. On disk the apps keep the install folder
`formcut-binaries/ffmpeg-<release>`, so a build that is already installed is found.

## Android

The Android build (`aarch64-linux-android`) comes from `build/android.sh`: the
same pinned FFmpeg, libopus and libvpx and the same configure as the Linux build,
cross-compiled with Android NDK 28.2.13676358 for API level 34, in the same
archive layout. NVENC and VA-API do not exist on Android; `--enable-mediacodec` takes
their place, so H.264 and HEVC are encoded and decoded by the device's own
hardware through the system's `libmediandk`, which is not bundled. Every file is
an AArch64 ELF aligned for 16 KB pages and needs only bundled libraries and
public Android system libraries; the script refuses a build that does not.

Android does not let an app run a program from its writable storage, so nothing
here is downloaded at run time on Android. An app's `setup/build_android`
downloads the archive when the APK is built, from the same address with the
triple `aarch64-linux-android`, checks every file against the same record, and
places the files flat in `jniLibs/arm64-v8a/`, where Android installs them as
executable files in the app's `nativeLibraryDir` (with
`android:extractNativeLibs="true"` and `packaging.jniLibs.useLegacyPackaging = true`):

| In the archive | In `jniLibs/arm64-v8a/` |
| --- | --- |
| `ffmpeg-aarch64-linux-android` | `libffmpeg.so` |
| `ffprobe-aarch64-linux-android` | `libffprobe.so` |
| `lib-aarch64-linux-android/libavcodec.so` and the six other libraries | the same name: `libavcodec.so`, `libavdevice.so`, `libavfilter.so`, `libavformat.so`, `libavutil.so`, `libswresample.so`, `libswscale.so` |

The two programs are position-independent executables (`-fPIE -pie`) built for
API level 34; the app starts them from `nativeLibraryDir` as separate processes
and never links them. Their RUNPATH is `$ORIGIN/lib-aarch64-linux-android:$ORIGIN`,
so they find the libraries both in the archive's layout and flat in
`nativeLibraryDir`; each library carries `$ORIGIN`. The libraries keep their
names because the programs ask for them by name. `build/android.sh` refuses a
build in which a program is not position-independent or a RUNPATH differs.

Since every app reads one `release` from the record, the Android archive is
published in a new release that carries all five targets. The `build-android`
workflow builds Android, takes the four desktop builds from the archives of the
release the record names (checked against its `SHA256SUMS` and against the
record before they are packed again, unchanged), records the Android build with
`update_record.py` and packs everything with `pack_release.py`. It runs by
itself when the workflow or `build/android.sh` changes on `main`, or from
Actions with nothing to type: it takes the next free name after the release the
record names (for `ffmpeg-7.1.5-2` in the record, `7.1.5-3`), or a name given
there. It publishes `ffmpeg-<release>` (the five archives, the source,
`SHA256SUMS` and `ffmpeg-licence.json`, the record with the Android target
filled in, with `RELEASE_NOTES.md` as its text) and keeps the same files as the
run's artifacts. It never replaces a published tag. Then put the record here
and into each app through pull requests, so the apps pin the new release.

`ffmpeg-7.1.5-2` and every other published release stay as they are. A desktop
app that takes the new record downloads the same desktop files again under the
new tag, once. An Android app's build stops while no release carries the
Android archive, as its own build script says.

Written offer of source for the Android archives: they are built from
`ffmpeg-7.1.5.tar.xz`, `libopus-1.6.1.tar.gz` and `libvpx-1.17.0.tar.gz`, which
the release that carries them holds as assets, with the configure line in the
record and `build/android.sh` in this repository at the commit the release was
built from. The source stays on that release page for at least three years after
the last distribution of the build; if the page cannot be reached, write through
https://github.com/nodemode-dev/formai-binaries/issues and the source will be sent
for no more than the cost of distribution. The FFmpeg libraries are shared files
in `lib-aarch64-linux-android/` (in an app, separate `.so` files in its
`jniLibs`) and can be replaced with your own build, as the LGPL asks; an app
that ships them puts this offer and `LGPL-2.1.txt` in its notices.

## Other apps

Every form app pulls its binaries from this one place. FormCAD's worker
releases, tagged `occt-<release>`, `mesher-<release>` and `bim-<release>`, its
EnergyPlus releases, tagged `energyplus-<release>`, and their records live under
`formcad/`; the tag `dwg-<release>` is kept for DWG tools that have never been
released. See [`formcad/README.md`](formcad/README.md). They never touch the `ffmpeg-<release>`
releases above. FormMark's ttfautohint releases, tagged `ttfautohint-<release>`,
and their record live under `formmark/`; see [`formmark/README.md`](formmark/README.md).

On Android, FormMark's ttfautohint is built for `aarch64-linux-android` by the
`formmark-ttfautohint` workflow, which builds all five triples. FormCAD's
workers (kernel, mesher, BIM and the DWG tools) are desktop only;
[`formcad/README.md`](formcad/README.md#android) says why.

## formvector

`formvector/` holds `@formai/vector`, the vector library FormPath and
FormMorpheus share: FormPath's document engine, its drawing and editing tools,
their cursors, icons and option descriptors, and their strings in 29
languages, with a registry where every tool says which kinds of object it
acts on. It is source, not a build, and it is published like the binaries:
the tag `formvector-<version>` carries `formvector-<version>.tar`, uncompressed so its hash does not depend on a zlib (one top
folder `formvector-<version>/` with the source, `LICENSE` and
`THIRD-PARTY-NOTICES.txt`), the record `formvector-<version>.json` and
`SHA256SUMS`. The record is also committed as
`formvector/records/formvector-<version>.json`.

An app carries a copy of the record, downloads
`https://github.com/nodemode-dev/formai-binaries/releases/download/formvector-<version>/formvector-<version>.tar`,
checks its SHA-256 against the record, and unpacks the top folder to its
vendor folder; if the hash differs, nothing is installed.
`FORMVECTOR_ARCHIVE=/path/to/formvector-<version>.tar` makes it use a local
archive instead, still checked against the record. The app resolves
`@formai/vector` to that folder through a path alias.

`python3 formvector/pack.py` packs the committed tree reproducibly and writes
the record; `--check` compares a fresh pack with the committed record. The
`formvector` workflow typechecks the library and runs that check on every pull
request that touches it, and on the tag `formvector-<version>` it publishes
the release, refusing a release that exists. How to cut a version is in
[`formvector/README.md`](formvector/README.md#cutting-a-new-version).

## formsync

`formsync/` holds the Python package FormCut and FormWav line recordings up
with: every clip is matched by its sound over its whole length to a fraction of
a sample, its clock's drift is measured, and a clip that sounds like nothing
else stays where it is. It is published like formvector: the tag
`formsync-<version>` carries `formsync-<version>.tar`, uncompressed (one top
folder `formsync-<version>/`, which is the package), the record
`formsync-<version>.json` and `SHA256SUMS`. The record is also committed as
`formsync/records/formsync-<version>.json`.

An app carries a copy of the record as `backend/formsync.json` and of
[`formsync/install/formsync.py`](formsync/install/formsync.py) as
`setup/formsync.py`, which downloads
`https://github.com/nodemode-dev/formai-binaries/releases/download/formsync-<version>/formsync-<version>.tar`,
checks its SHA-256 against the record, and unpacks the top folder to
`backend/vendor/formsync/`; if the hash differs, nothing is installed.
`FORMSYNC_ARCHIVE=/path/to/formsync-<version>.tar` makes it use a local archive
instead, still checked against the record.

`python3 formsync/pack.py` packs the committed tree reproducibly and writes the
record; `--check` compares a fresh pack with the committed record. The
`formsync` workflow runs that check on every pull request that touches it, and
on the tag it publishes the release, refusing a release that exists. How to cut
a version is in [`formsync/README.md`](formsync/README.md#cutting-a-new-version).
## formlink

`formlink/` holds the way the Form apps on one computer hand work to each
other: a drawing goes from one app to another and comes back into its place.
A running app leaves a record in one private folder, a parcel is a folder of
files with their SHA-256 in the receiver's inbox, and the receiver asks the
person before it opens one. [`formlink/SPEC.md`](formlink/SPEC.md) is the
contract. It is source, published like formvector: the tag
`formlink-<version>` carries `formlink-<version>.tar`, uncompressed, the record
`formlink-<version>.json` and `SHA256SUMS`, and the record is also committed as
`formlink/records/formlink-<version>.json`.

An app carries a copy of the record as `backend/formlink.json` and the script
[`formlink/install/formlink.py`](formlink/install/formlink.py), which checks
the archive's SHA-256 and unpacks the Python package to
`backend/vendor/formlink/` and the TypeScript client to
`frontend/vendor/formlink/`; if the hash differs, nothing is installed.
`FORMLINK_ARCHIVE=/path/to/formlink-<version>.tar` makes it use a local archive
instead, still checked against the record.

`python3 formlink/pack.py` packs the committed tree reproducibly and writes the
record; `--check` compares a fresh pack with the committed record. The
`formlink` workflow does so on every pull request that touches it, and on the
tag it publishes the release, refusing a release that exists.

## form3d

`form3d/` holds the 3D Rust engine the Form apps with characters share:
FormRig's `frg-core`, `frg-drive`, `frg-skin`, `frg-weights`, `frg-control`,
`frg-face`, `frg-facefit` and `frg-morph`, with `frg-anim`, `frg-analyze` and
`frg-rig`, which they need, as one Cargo workspace under FormRig's crate names,
and `form3d-view`, the real-time 3D viewport on wgpu (since 0.2.0), `frg-body`, the
parametric body (since 0.3.0, with the 30 body sliders, region blending and
layered evaluation since 0.5.0), `frg-measure` and `frg-facesolve`, the tape
measures with their pinned-measurement solve and the face solving (since 0.4.0;
the fat adjustment since 0.5.0, the face rig, jaw edits and fairing operator
since 0.8.0), `frg-layers`, the edit layers and crease clearance (since 0.6.0),
`frg-pose` and `frg-attach`, posing with stances, IK and joint limits and
accessory bindings (since 0.7.0, with shape-dependent weights, the
four-influence reduction and garment weight transfer added to `frg-weights`),
the eye motion generator in `frg-face` (since 0.8.0), and `frg-mouth`, teeth,
gums, tongue, lip strips and their placement in the heads (since 0.9.0), and
`frg-groom` and `frg-hairsim`, hair grooming with brows and lashes and hair
dynamics (since 0.10.0, with its style library in the form3d-groom pack), and
`frg-look` and `frg-toon`, skin, makeup and eye looks and the stylised head
with outlines (since 0.11.0, with baked data in the form3d-looks pack), and
`frg-tissue`, `frg-photofit` and `frg-dna`, body and facial soft tissue, photo
fitting and bring-your-own DNA files (since 0.12.0, with the form3d-anatomy and
form3d-vision packs), and `frg-motion`, clips, retargeting with full-body IK
and a procedural idle (since 0.13.0, with the Rocketbox clips in the
form3d-motion pack), and `form3d-export`, rigged, animation and game GLB, OBJ,
CSV and Alembic hair exports, with skin, eye, toon, hair and studio light
previews in `form3d-view` (since 0.14.0), with MHR's opening mouth, external
loads on body tissue and Alembic grooms in the public groom attribute
convention added and round 4's engine parity fixes made in 0.15.0, and with
hair rebuilt (dense clumped strands, a hair shading pass, steadier dynamics),
MHR's opening eyes and teeth that follow the face in 0.16.0, and `frg-gnm`,
Google's GNM Head, `frg-basemesh`, Blender Studio's Human Base Meshes ready to
pose, and pose libraries in `frg-pose` (since 0.17.0, with the form3d-gnm,
form3d-basemeshes and form3d-poses packs; the form3d-ellie pack holds a clothed
character as GLB that no crate here reads), and `frg-cloth`, live cloth a hand
can pull, `frg-regroom`, hair made from a mesh, `frg-figure`, any character read
from GLB, glTF, VRM or OBJ, and `frg-transfer`, one body's sliders and
expressions given to another (since 0.19.0). It holds no
C code and no build script; only `form3d-view` does I/O, to the GPU. It is source, not a build,
and it is published like formvector: the tag `form3d-<version>` carries
`form3d-<version>.tar`, uncompressed (one top folder `form3d-<version>/` with
the workspace, its `Cargo.lock`, the crates, `LICENSE`, `NOTICE.md` and
`THIRD-PARTY-NOTICES.txt`), the record `form3d-<version>.json` and
`SHA256SUMS`. The record is also committed as
`form3d/records/form3d-<version>.json`.

An app carries a copy of the record, downloads
`https://github.com/nodemode-dev/formai-binaries/releases/download/form3d-<version>/form3d-<version>.tar`,
checks its SHA-256 against the record, and unpacks the top folder to
`vendor/form3d-<version>/`; if the hash differs, nothing is installed.
`FORM3D_ARCHIVE=/path/to/form3d-<version>.tar` makes it use a local archive
instead, still checked against the record. The app's Cargo workspace points at
the crates through path dependencies.

`python3 form3d/pack.py` packs the committed tree reproducibly and writes the
record; `--check` compares a fresh pack with the committed record. The `form3d`
workflow runs `cargo check --workspace --locked` and that check on every pull
request that touches it, and on the tag `form3d-<version>` it publishes the
release, refusing a release that exists. How to cut a version is in
[`form3d/README.md`](form3d/README.md#cutting-a-new-version).

## form3d-bodies

`form3d-bodies/` makes the body data form3d's `frg-body` (form3d 0.3.0 and
later) reads: `bodies/mhr-lod1.f3body` from the Momentum Human Rig v1.2.2 and
`bodies/mpfb2.f3body` from the MPFB2 base mesh, rig, weights and shape targets
(with its face targets since 0.2.0, which form3d's `frg-facesolve` uses).
Git holds the converter (`convert.py`, standard-library Python that never
unpickles), the pack script, `bodies.json` (every upstream file with its
address and SHA-256), the upstream licences and the notice; the data itself is
made at pack time and lives only on the releases page. The tag
`form3d-bodies-<version>` carries `form3d-bodies-<version>.tar`, uncompressed
(one top folder with `bodies/`, `NOTICE.md`, `LICENSE`, `licences/`,
`bodies.json` and `README.md`), the record `form3d-bodies-<version>.json`
(with the SHA-256 of every file inside) and `SHA256SUMS`; the record is also
committed as `form3d-bodies/records/form3d-bodies-<version>.json`.

An app downloads it only when the user wants a body, checks it against the
record it carries, unpacks it to its data folder and hands the bytes of a
body file to `frg_body::BodyModel::from_bytes`; if the hash differs, nothing is
installed. The apps do not bundle this data in their builds: by installing
the pack the user receives the files under their own licences.

`python3 form3d-bodies/pack.py` fetches the upstream files (or takes local
copies), checks each SHA-256, converts and packs them and writes the record;
`--check` compares a fresh pack with the committed record. The
`form3d-bodies` workflow runs that check on every pull request that touches
it, and on the tag it publishes the release, refusing a release that exists.

## Licences

ffmpeg is built with `--disable-gpl --disable-nonfree`, so it is
**LGPL-2.1-or-later** ([`LGPL-2.1.txt`](LGPL-2.1.txt)); libopus and libvpx,
built into libavcodec, are **BSD-3-Clause**
([`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt)). The libraries are shared
and found through a relative path, so they can be replaced, as the LGPL
requires. Each app runs ffmpeg as a separate program, which is why an app
that is Apache-2.0 stays so. The exact source is attached to each release, and the
record names every upstream download, its SHA-256 and the configure line of
each target.

The scripts and documents of this repository are Apache-2.0 ([`LICENSE`](LICENSE)).
formvector is Apache-2.0 too ([`formvector/LICENSE`](formvector/LICENSE), FormPath's,
the same owner); its one dependency, paper.js (MIT), is installed by each app
and is not inside its archive. formsync is Apache-2.0 too ([`formsync/LICENSE`](formsync/LICENSE)),
from FormCut's and FormWav's code, the same owner; NumPy (BSD-3-Clause) is installed by each app
and is not inside its archive. form3d is Apache-2.0 too ([`form3d/LICENSE`](form3d/LICENSE),
FormRig's code, the same owner); the face template inside `frg-facefit` is
derived from ICT-FaceKit Light (MIT), whose notice and change list
[`form3d/THIRD-PARTY-NOTICES.txt`](form3d/THIRD-PARTY-NOTICES.txt) carries and
every app that links `frg-facefit` carries in its own notices. Its crates.io
dependencies (MIT or Apache-2.0) are downloaded by cargo and are not inside its archive.
form3d-bodies' text and converter are Apache-2.0 ([`form3d-bodies/LICENSE`](form3d-bodies/LICENSE));
its MHR body is Apache-2.0 (Meta Platforms, Inc. and affiliates), modified as
[`form3d-bodies/NOTICE.md`](form3d-bodies/NOTICE.md) lists, and its MPFB2 body is CC0 1.0.

## Publishing a build

1. Put the builds in one folder the way FormCut's `src-tauri/binaries` holds
   them: `ffmpeg-<triple>`, `ffprobe-<triple>` and `lib-<triple>/` per target.
2. Copy FormCut's `src-tauri/binaries/ffmpeg-licence.json` here if it changed.
   It must be the record the apps ship, since that is what the fetch checks.
3. Pack and check:

   ```
   python pack_release.py --binaries path/to/binaries --sources
   ```

   Every recorded file must match its SHA-256 or nothing is packed. The
   archives are reproducible, so packing the same files again gives the same
   hashes. The results go to `dist/`, which git ignores.
4. Publish, as a release rather than a draft, since the apps download
   anonymously:

   ```
   gh release create ffmpeg-7.1.5 dist/* --title "ffmpeg 7.1.5 (LGPL) for the Form apps" --notes-file dist/RELEASE_NOTES.md
   ```

   or on github.com: Releases, Draft a new release, tag `ffmpeg-7.1.5`, attach
   everything in `dist/`, Publish.

Never replace an asset under a tag that has been published. The apps pin every
file by hash, so a changed build goes out as a new record in the apps and a new
tag here.

## Android releases to publish

The Android builds are made by two workflows. Each runs by itself when its own
files change on `main` (so merging the change that made them publish runs both
once), and can be run again from Actions with nothing to type. Each publishes
its release itself and never replaces a published tag; its files also stay as
the run's artifacts.

| Workflow | Input | Tag it publishes | What it carries |
| --- | --- | --- | --- |
| `build-android` | none (or a name) | the next free name after the release the record names | the five ffmpeg archives (the four desktop builds of the recorded release, unchanged, and Android), the source, `SHA256SUMS`, `ffmpeg-licence.json` with the Android target; `RELEASE_NOTES.md` as its text |
| `formmark-ttfautohint` | none | `ttfautohint-1.8.4` | the first ttfautohint release, five triples, its source asset, record and `SHA256SUMS`; `RELEASE_NOTES.md` as its text |

After each, the filled record goes into this repository and into the apps
through pull requests, so the record in git is the one the release carries.

## Checking a download

```
sha256sum -c SHA256SUMS              # Linux
shasum -a 256 -c SHA256SUMS          # macOS
```

## Tests

```
pip install -r tests/requirements.txt
python3 -m pytest
```

The tests cover the ffmpeg release tools, the FormCAD record tools, the build
scripts (nothing is built or downloaded) and the records and licence texts as
they stand. `tests/README.md` says what each file tests and what a test must
do. The `tests` workflow runs them on every pull request and on `main`.
