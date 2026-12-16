ttfautohint {release} for FormMark, built from the pinned sources with FreeType {freetype} and HarfBuzz {harfbuzz} built in.

FormMark downloads the archive for its computer the first time a person builds a TrueType font with automatic hinting, and checks every file against the record it ships. Nothing here is meant to be installed by hand.

- One archive per computer: macOS on Apple silicon, macOS on Intel, Linux on 64-bit Intel or AMD, Windows on 64-bit Intel or AMD, Android on arm64 (API level 34 and later, built with NDK 28.2.13676358).
- Distributed under the FreeType License. The bundled gnulib code is under the GNU LGPL 2.1 or later; the source of everything is the `ttfautohint-source-{release}.tar.gz` asset.
- `ttfautohint-licence.json` is the record of every file and its SHA-256; `SHA256SUMS` covers every asset.
