# Sources

Where the source of every part of a ttfautohint release lives. The pins are in `records/ttfautohint-licence.json`: a SHA-256 for each upstream archive and a commit for HarfBuzz. `build/ttfautohint.sh` refuses any source that does not match its pin, and `tools/fmbin.py pack` packs the same archives, the commit and the build script into the `ttfautohint-source-<release>.tar.gz` asset on the release page.

## ttfautohint (tag `ttfautohint-<release>`)

| Part | Licence | Source | Notes |
| --- | --- | --- | --- |
| ttfautohint 1.8.4 | FTL or GPL-2.0-or-later; distributed here under the FTL | `https://download.savannah.gnu.org/releases/freetype/ttfautohint-1.8.4.tar.gz`, sha256 `8a876117fa6ebfd2ffe1b3682a9a98c802c0f47189f57d3db4b99774206832e1` | built with `--without-qt --without-doc`: the command line program only, never the Qt GUI |
| FreeType 2.14.3 | FTL or GPL-2.0-only; distributed here under the FTL | `https://download.savannah.gnu.org/releases/freetype/freetype-2.14.3.tar.xz`, sha256 `36bc4f1cc413335368ee656c42afca65c5a3987e8768cc28cf11ba775e785a5f` | static, without zlib, bzip2, libpng, HarfBuzz or Brotli |
| HarfBuzz 15.2.0 | Old MIT | `https://github.com/harfbuzz/harfbuzz`, tag `15.2.0`, commit `ed51d202cfd0c29372d3ee056eb0dc715688a410` | static, with FreeType and no other optional library |
| LLVM libc++ and libc++abi, Android build only | Apache-2.0 WITH LLVM-exception | Android NDK 28.2.13676358 (`https://developer.android.com/ndk/downloads`), from LLVM's `https://github.com/llvm/llvm-project` | linked statically; the LLVM exception waives the notice for code compiled into a program |
| gnulib, as bundled in the ttfautohint 1.8.4 archive | LGPL-2.1-or-later | the `gnulib/` folder of the ttfautohint archive above | linked statically; the source asset and the build script let anyone change it and build again |

The ttfautohint archive also carries build files under other licences (`bootstrap`, some `m4` files, GPL only; `lib/llrb.h`, X11; `lib/sds.c`, BSD-2-Clause). The GPL-only ones configure the build and are not part of the program; the X11 and BSD files are permissive.
