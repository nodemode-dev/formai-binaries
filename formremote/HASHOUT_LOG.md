# HASHOUT_LOG · formremote

Living context log for `formremote/`. In-code comments stay near zero; the reasons and the choices live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
formremote/
├── Cargo.toml                    the workspace, [workspace.metadata.formremote] version, the profiles
├── crates/formremote-proto/      messages, framing, limits, key names, the Injector trait
├── crates/formremote-session/    certificates, TLS 1.3, the code, the limits on tries, the rights
├── crates/formremote-capture/    the Capture trait, X11, changes, compression; wayland, macos, windows say no
├── crates/formremote-input/      pointer, keys, text; its own HASHOUT_LOG.md
├── crates/formremote-files/      one file at a time; its own HASHOUT_LOG.md
├── crates/formremote/            the program
│   ├── share.rs                  listens until one right code came
│   ├── sharer.rs                 the session on the computer being helped
│   ├── view.rs                   the session on the helping computer
│   ├── link.rs                   the reader and the writer of a connection
│   ├── screen.rs, hands.rs       the capture thread and the input thread
│   ├── notice/                   the notice on the sharer's screen, X11
│   ├── window.rs                 the loopback WebSocket for the app's window
│   └── talk.rs, options.rs       JSON lines or a terminal; the command line
├── pack.py, build/build.sh       licences, notices, stage, record, pack
├── records/                      formremote-licence.json
├── THREAT_MODEL.md, README.md, NOTICE.md, LICENSE, CHANGELOG.md
```

## the program as a whole

### one session, then nothing
- refers-to: crates/formremote/src/share.rs :: wait; crates/formremote/src/sharer.rs :: run
- kind: decision
- logged: v0.1.0 · 2026-12-26

A program that goes on listening after a session is halfway to unattended access. So the listeners close with the first right code, the program exits with the session, and a new one needs a new run, a new certificate and a new code. A dropped connection is not taken up again for the same reason. `idle_until` ends a session in which the other side asks for nothing and has nothing.

### standard input is the leash
- refers-to: crates/formremote/src/talk.rs :: Talk.hear
- kind: decision
- logged: v0.1.0 · 2026-12-26

When FormTools crashes, its child must not keep the screen open. The end of standard input is therefore the same as a stop. It also means that `formremote share < /dev/null` ends at once, which is intended.

## crates/formremote-proto

### JSON for small messages, raw bytes for pictures and files
- refers-to: src/frame.rs
- kind: rationale
- logged: v0.1.0 · 2026-12-26

Pointer moves are at most a few hundred a second, so JSON costs nothing that can be measured, is refused when it holds a field nobody knows, and can be read in a log of a fault. Tiles, pointer shapes and file chunks are raw. The limit belongs to the kind, and `parse_header` refuses before anything is allocated. `check` runs on both ways, so this side never sends what the other must refuse.

### keys by place, under their W3C names
- refers-to: src/key.rs
- kind: rationale
- logged: v0.1.0 · 2026-12-26

A viewer window hands over `KeyboardEvent.code`, a name for the place of a key. The number inside is the USB HID usage, which every platform's tables start from. What a key means is the sharer's layout; `Message::Text` is for text that must arrive as typed.

## crates/formremote-session

### SPAKE2 and not a comparison of short words
- refers-to: src/pair.rs
- kind: decision
- logged: v0.1.0 · 2026-12-26

Three ways were open. A long random secret in a link cannot be read out over a phone. Short words to compare on both screens (as Bluetooth does) need both people to look, and people press yes. A key exchange over the code needs one person to type nine digits and fails by itself when anything stands between. The code is the password, the SHA-256 of both certificates are the identities, and the proof runs over a transcript with the TLS exporter as well, so it binds this connection and not only these two computers. The viewer proves first: a stranger who connects learns nothing from the sharer before the proof is right, and a false sharer gets one guess from a viewer.

`spake2` 0.4.0 is the last release that is not a pre-release. It does no key confirmation, and it does not check that an element is in the prime order group, which RFC 9382 section 7 demands; `Proofs` and `sound` do both. Its message format is not RFC 9382's, so another implementation has to follow the crate.

### ring although rustls calls it deprecated
- refers-to: src/identity.rs :: provider
- kind: decision
- logged: v0.1.0 · 2026-12-26

rustls 0.23.48 marks its ring provider deprecated for one reason, given in the attribute: it has no post-quantum key exchange. aws-lc-rs has, and its licences are fine too, but it builds a large C library with its own tools on four platforms. ring needs less, and a session is a view of a screen, not a store of secrets. The threat model says so. To change it: the feature of rustls, tokio-rustls and rcgen, and this one function.

### a try is charged before it is answered
- refers-to: src/guard.rs :: Guard.charge
- kind: rationale
- logged: v0.1.0 · 2026-12-26

Counting only false proofs would let somebody open many exchanges at once and send the proofs together. So the charge comes before the sharer's half of the exchange goes out, and it is not given back for a broken connection. A lost connection in just that moment costs an honest person one of three tries; that is the cheaper fault.

## crates/formremote-capture

### the picture is compared, the server only wakes us
- refers-to: src/x11.rs :: X11.grab; src/changes.rs :: Changes.take
- kind: rationale
- logged: v0.1.0 · 2026-12-26

XDamage tells that something changed, but its rectangles are often much too large under a compositor. So it only decides whether to read at all, and a comparison of 64 pixel tiles finds what differs. Without the extension the screen is read at every step. It is read once a second in any case, which also finds a new resolution.

### PNG for few colours, JPEG for the rest
- refers-to: src/compress.rs :: compress
- kind: rationale
- logged: v0.1.0 · 2026-12-26

Every browser window decodes both without a library, so the viewer passes the bytes on and never decodes them itself. A tile of text or window has few colours: PNG is smaller there and stays sharp. `image` writes JPEG without halving the colour resolution, which keeps coloured text readable. `jpeg-encoder` is faster, but its licence includes the IJG licence, which the family's list does not name.

## crates/formremote

### two frames ahead, and the quality follows the delay
- refers-to: src/screen.rs :: AHEAD, run
- kind: rationale
- logged: v0.1.0 · 2026-12-26

TCP queues whatever it is given, so a sender that does not count makes the picture late by seconds. The sharer sends at most two frames that the window has not confirmed as drawn, and a confirmation comes from the window, not from the viewer program. Late confirmations lower the JPEG quality, quick ones raise it.

### Esc of the person here, and of the viewer
- refers-to: src/notice/x11.rs :: Board.event; src/hands.rs :: FarEscape
- kind: decision
- logged: v0.1.0 · 2026-12-26

A helper in a text editor presses Esc often, and that must not end the session. An Esc is passed over only when it comes from the server's XTEST keyboard within 300 ms of one that the viewer sent. Every other Esc counts, from a real keyboard always, so the doubt falls on the side of stopping.

### a screen larger than 8K is sent smaller
- refers-to: crates/formremote-proto/src/lib.rs :: limits; crates/formremote-capture/src/shrink.rs; src/screen.rs :: run
- kind: decision
- logged: v0.1.0 · 2026-12-26

A frame of 16384 on both sides would cost the helper's window a gigabyte, and the sharer alone would decide that. The limit holds 8K UHD and 8K DCI, upright too. The mean of the pixels keeps thin lines visible. The viewer's pointer travels from 0 to 1, so it needs no change; the drawn pointer is counted down with the picture.

### a signal is a stop
- refers-to: src/talk.rs :: Talk.heed_signals
- kind: rationale
- logged: v0.1.0 · 2026-12-26

Ctrl+C is how a terminal session is ended, and it left held keys and half a file behind. The sender is held weakly, else a closed standard input would no longer be noticed.

### typed text goes in by sixteen characters
- refers-to: src/hands.rs :: Hands.start, TEXT_AT_ONCE
- kind: rationale
- logged: v0.1.0 · 2026-12-26

A message may hold 2048 characters, and typing those that the layout lacks takes seven seconds. Typed in one go, a text that ends in Tab and Enter went on over a question that opened meanwhile, and over a Stop. So the thread looks between the pieces whether input rests.

### the notice looks where it is
- refers-to: src/notice/x11.rs :: Board.keep, Board.settle
- kind: rationale
- logged: v0.1.0 · 2026-12-26

The server reports no covered window while a compositor runs, and says nothing about a screen that became smaller. Four times a second the notice reads its place, its size and the order of the windows itself, and puts right what is wrong.

### stopped means ended within three seconds
- refers-to: src/notice/x11.rs :: Notice.show, PATIENCE
- kind: decision
- logged: v0.1.0 · 2026-12-26

The session loop can wait: for an app that does not read its lines, or for a slow disk. The thread of the notice waits for nobody, so it ends the program when the session has not ended by itself. A key that the viewer held may then stay down until it is pressed, or until the next control.

### odd numbers for the sharer's files, even ones for the viewer's
- refers-to: src/files.rs :: Files.first, Files.is_ours
- kind: rationale
- logged: v0.1.0 · 2026-12-26

`FileDone` goes both ways, from the sender as the end and from the receiver as the receipt. With numbers that both sides count from one, a receipt for file 1 could be read as the end of the other side's file 1.

### the answer goes out before the first picture
- refers-to: src/sharer.rs :: Sharer.answer
- kind: rationale
- logged: v0.1.0 · 2026-12-26

A viewer ends the session when a picture comes without the right to see it. The right is therefore sent first and the capture starts after it; when the capture then cannot start, the right is taken back.

### the notice's own words are in English
- refers-to: src/notice/mod.rs :: Shown.rights; src/notice/x11.rs :: Board.new
- kind: todo
- logged: v0.1.0 · 2026-12-26

The notice draws with the X server's own bitmap fonts, so that it needs no font library and cannot fail for lack of one. Those fonts lack many scripts. Translated words need a text renderer first.
