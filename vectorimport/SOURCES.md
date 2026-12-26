# Sources

Where the source of every part of a vectorimport release lives. The pins are in `records/vectorimport-licence.json`. `build/vectorimport.sh` refuses any source that does not match its SHA-256, and `tools/vibin.py pack` puts the same archives, this program's own source and the build script into the `vectorimport-source-<release>.tar.gz` asset.

| Part | Licence | Source | Notes |
| --- | --- | --- | --- |
| vectorimport | Apache-2.0 | this folder | the program, over the public API of the two libraries below |
| libcdr 0.1.11 | MPL-2.0 | `https://dev-www.libreoffice.org/src/libcdr/libcdr-0.1.11.tar.xz` | unmodified. Built without ICU, an option of its own since 0.1.10: text is converted by the system's iconv, or by Windows itself. The same SHA-256 is in LibreOffice's `download.lst` and in Debian's source package |
| librevenge 0.0.7 | MPL-2.0 or LGPL-2.1-or-later; distributed here under the MPL-2.0 | `https://downloads.sourceforge.net/project/libwpd/librevenge/librevenge-0.0.7/librevenge-0.0.7.tar.bz2` | unmodified; the base and stream libraries. The same SHA-256 is in LibreOffice's `download.lst` |
| Little CMS 2.20 | MIT | `https://github.com/mm2/Little-CMS/releases/download/lcms2.20/lcms2-2.20.tar.gz` | linked statically. Its two GPL-3.0 plugins (`plugins/fast_float`, `plugins/threaded`) are not built |
| zlib 1.4 | Zlib | `https://github.com/madler/zlib/releases/download/v1.4/zlib-1.4.tar.xz` | linked statically |
| Boost 1.93.0 | BSL-1.0 | `https://archives.boost.io/release/1.93.0/source/boost_1_93_0.tar.bz2` | headers only, used while building; not in the source asset, which names the address and the SHA-256 instead |
| mingw-w64 runtime, Windows build only | see `licences/MINGW-W64-RUNTIME.txt` and `licences/WINPTHREADS-COPYING.txt` | `https://github.com/mingw-w64/mingw-w64` | linked statically, with libgcc and libstdc++ under the GCC Runtime Library Exception |

ICU is not used, so no ICU data file ships.
