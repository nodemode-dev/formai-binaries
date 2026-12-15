# formcad-dwg-tools {release} ({triple})

LibreDWG's `dwg2dxf` and `dxf2dwg`, built for FormCAD. FormCAD downloads this archive when someone opens or saves a DWG file, checks every file against the record it ships, and runs the two programs as separate processes. They never sit inside the signed application and the application never links them.

- `dwg2dxf` and `dxf2dwg` are the programs; a library folder beside them, where a platform's build has one, holds their shared libraries.
- On Android (`aarch64-linux-android`, API level 34 and later) LibreDWG is linked into the programs, which need only the system's C library. FormCAD takes this archive when its APK is built and ships them as `jniLibs/arm64-v8a/libdwg2dxf.so` and `libdxf2dwg.so`, because Android does not let an app run a program from its writable storage.
- The programs are under the GNU General Public License, version 3 or later. `GPL-3.0.txt` is the licence text and `THIRD-PARTY-NOTICES.txt` names every part.
- `GPL-OFFER.txt` is the written offer of the complete corresponding source. The source is on the release page `dwg-{release}` of https://github.com/nodemode-dev/formai-binaries.
- Check this archive with `SHA256SUMS` from the release page.
