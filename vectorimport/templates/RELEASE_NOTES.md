vectorimport {release}, the program the Form apps use to open `.cdr` and `.cmx` drawings, built from the pinned sources of libcdr {libcdr} and librevenge {librevenge}.

An app downloads the archive for its computer when a person first opens such a file, and checks every file against the record it ships. Nothing here is meant to be installed by hand.

- One archive per computer: macOS on Apple silicon, macOS on Intel, Linux on 64-bit Intel or AMD, Windows on 64-bit Intel or AMD.
- The program is under the Apache License 2.0; libcdr and librevenge are under the Mozilla Public License 2.0, unmodified. Their source, with everything else needed to build the program but the Boost headers, is the `vectorimport-source-{release}.tar.gz` asset.
- `vectorimport.json` is the record an app ships; `vectorimport-licence.json` is the full record of every file and its source; `SHA256SUMS` covers every asset.
