# ttfautohint {release} ({triple})

The ttfautohint command line program, built for FormMark. FormMark downloads this archive the first time someone builds a TrueType font with automatic hinting, checks every file against the record it ships, and runs the program as a separate process. It never sits inside FormMark's installer and FormMark never links it.

- `ttfautohint` (`ttfautohint.exe` on Windows) is the program. FreeType and HarfBuzz are built into it, so there is no library folder.
- On Android (`aarch64-linux-android`, API level 34 and later) FormMark takes this archive when its APK is built and ships the program as `jniLibs/arm64-v8a/libttfautohint.so`, because Android does not let an app run a program from its writable storage.
- It is distributed under the FreeType License (`FTL.TXT`); `THIRD-PARTY-NOTICES.txt` names every part and its licence.
- The bundled gnulib code is under the GNU LGPL 2.1 or later; `LGPL-OFFER.txt` is the written offer of its source. The full source is on the release page `ttfautohint-{release}` of https://github.com/nodemode-dev/formai-binaries.
- Check this archive with `SHA256SUMS` from the release page.
