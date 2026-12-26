# formremote · notices

formremote, Copyright 2026 NodeAgentc, Inc., Apache-2.0 ([LICENSE](LICENSE)). All of its own code was written for it; none was copied from another remote help program.

It is linked with crates from crates.io under permissive licences. The ones it names itself:

| Crate | Licence | For |
| --- | --- | --- |
| rustls, tokio-rustls | Apache-2.0, ISC or MIT; MIT or Apache-2.0 | TLS 1.3 |
| rcgen | MIT or Apache-2.0 | the certificate |
| spake2, curve25519-dalek | MIT or Apache-2.0; BSD-3-Clause | the exchange over the code |
| hkdf, hmac, sha2, zeroize, getrandom | MIT or Apache-2.0 | keys, proofs, hashes, randomness |
| tokio, futures-util | MIT; MIT or Apache-2.0 | the connections |
| tokio-tungstenite | MIT | the window's WebSocket |
| x11rb, xkeysym | MIT or Apache-2.0; MIT, Apache-2.0 or zlib | X11 |
| windows-sys, core-foundation, core-graphics | MIT or Apache-2.0 | input on Windows and macOS |
| memmap2 | MIT or Apache-2.0 | shared memory with the X server |
| image, png | MIT or Apache-2.0 | JPEG and PNG |
| serde, serde_json | MIT or Apache-2.0 | messages |
| if-addrs | MIT or BSD-3-Clause | this computer's addresses |
| gethostname | Apache-2.0 | this computer's name |

`Cargo.lock` pins every version. Each release archive carries `THIRD-PARTY-NOTICES.txt` with the licence text of every crate in that build, gathered by `pack.py` from the crates themselves; it refuses a crate that offers no MIT, Apache-2.0, BSD, ISC, zlib, 0BSD or Unicode-3.0 licence.
