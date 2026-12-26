# formremote

One program with two roles: `share`, on the computer of the person who needs help, and `view`, on the computer of the person who helps. FormTools starts it as a child process; it also works in a terminal. Rust, Apache-2.0.

It works between two computers on the same private network, once, while both people are there. There is no unattended access, no start with the computer, no hidden mode, no relay and no connection over the internet. What that does and does not protect against is in [THREAT_MODEL.md](THREAT_MODEL.md).

## A session

1. `formremote share` shows a code of nine digits and this computer's private addresses. It listens on those addresses only, and only until somebody gave the right code.
2. The other person runs `formremote view ADDRESS` and types the code. Both programs prove to each other that they hold the same code for these two certificates and this connection.
3. A notice comes on the sharer's screen with the name and address of the other person. It stays until the session ends.
4. The viewer asks to see the screen; the person who shares allows it or not. Control and files are two more questions, asked one at a time. While a question is open on the sharer's screen, input from the viewer rests.
5. Either person ends it at any time. On the sharer's computer the Stop on the notice does it, and so does pressing Esc three times within one and a half seconds. Then everything is over: the code is spent, nothing listens, the program exits.

## What works where

| | Linux, X11 | Linux, Wayland | macOS | Windows |
| --- | --- | --- | --- | --- |
| help another computer (`view`) | yes | yes | type-checked, not built or run yet | type-checked, not built or run yet |
| share this screen (`share`) | yes | no, and it says so | no, and it says so | no, and it says so |
| be controlled and exchange files, while sharing | yes | needs `share` first | needs `share` first | needs `share` first |

`formremote check` prints what the computer it runs on can do as one JSON object: `share`, `control`, `files` and `view`, each with `can` and, when it cannot, a `message` for the person.

## Commands

```
formremote share [--address IP]... [--port PORT] [--name NAME] [--lines]
formremote view ADDRESS[:PORT] [--name NAME] [--origin ORIGIN]... [--lines]
formremote check
```

The port is 47821 when it is free, else any free one, unless `--port` names one. `share` listens on every private address of the computer, or only on those given with `--address`. The exit code is 0 after a session that a person ended, 1 after a fault, 2 for a wrong command line.

## With an app: JSON lines

With `--lines`, or whenever standard input is not a terminal, each line on standard output is one event and each line on standard input is one answer. When standard input closes, the program stops: a session never outlives the app that started it.

Events of `share`:

| Event | Fields |
| --- | --- |
| `code` | `code` as shown (`"123 456 789"`), `addresses`, `seconds` it is valid; comes again with a new code when that time is over |
| `tried` | `address`, `reason` (`wrong-code`, `wait`, `blocked`, `locked`, `busy`, `version`), `message`, `left` tries |
| `connected` | `name` (a claim, not a proof), `address`, `fingerprint` |
| `ask` | `id`, `right` (`view`, `control`, `files`), `name`, `address`, `seconds` until it counts as no |
| `right` | `right`, `given` |
| `control` | `state` (`paused` while the person here uses the computer, `held` at a lock screen or a password prompt, `resumed`, `ended`), `message` |
| `error` | `kind`, `message`; the program goes on |
| `ended` | `reason`, `message`; always the last line |

Answers to `share`: `{"answer":"allow","id":1}`, `{"answer":"deny","id":1}`, `{"answer":"take","right":"control"}` to take a right back, `{"answer":"stop"}`.

Events of `view`: `code` with `address` and `left` asks for the code; then `connected`, `window` with a `url`, `right`, `error` and `ended`. It asks for `view` by itself.

Answers to `view`: `{"answer":"code","code":"123456789"}`, `{"answer":"ask","right":"control"}`, `{"answer":"stop"}`.

Files, once the right `files` is given, work the same on both sides:

| Event | Fields |
| --- | --- |
| `file-offered` | `id`, `name`, `size`: this side's file was offered |
| `file-ask` | `id`, `name`, `size`, `size_text`, `can_run`, `seconds` until it counts as no: the other side's file; the person here has to answer |
| `file-begun` | `id`, `path` of the unfinished file, `formremote-` and 16 hex digits and `.part`, in the folder that was chosen |
| `file-kept` | `id`, `path`: the connection broke and the unfinished file stays; `file-stopped` follows |
| `file-progress` | `id`, `done`, `size`, at most four times a second |
| `file-saved` | `id`, `path`, `size`, `sha256` |
| `file-sent` | `id`: the other side has it, with the same hash |
| `file-stopped` | `id`, `message` |

Answers: `{"answer":"send","path":"/home/me/a.pdf"}`, `{"answer":"accept","id":2,"folder":"/home/me/Downloads"}`, `{"answer":"refuse","id":2}`, `{"answer":"cancel","id":2}`. Files the sharer sends have odd numbers, the viewer's even ones.

When a session ends while a file arrives, the program removes the unfinished file and says so in the `message` of `ended`. Only when the connection broke (`lost`) does it keep it: the message names the folder, and the same file sent again goes on from there. An app that was told the `path` should remove it when nobody sends the file again, and after a crash of the program. Ctrl+C and SIGTERM end a session like `stop`.

Reasons of `ended`: `stopped` (the app or this person), `notice`, `escape`, `other-side`, `nobody`, `locked`, `lost`, `protocol`, `not-done`, `screen`, `network`, `window`, `certificate`, `code`, and for `view` also `wrong-code`, `not-proven`, `wait`, `blocked`, `busy`, `version`, `slow`, `gone`, `unreachable`, `tls`.

## The window

The `window` event names a WebSocket address on this computer, such as `ws://127.0.0.1:40123/` and 64 hex digits. The path is a random token that is new for every session: keep it out of logs. With `--origin` only a page of that origin may connect. One window is connected at a time; a new one takes the place of the old and gets the whole picture again. Without a window no pictures are sent.

Text messages to the window are JSON objects with a `type`:

| `type` | Fields |
| --- | --- |
| `displays` | `displays`, each with `index`, `name`, `x`, `y`, `width`, `height`, `primary` |
| `start` | `seq`, `display`, `width`, `height`: a frame begins; resize the canvas when the size changed |
| `end` | `seq`, `age_ms`: the frame is whole. Draw it, then answer `seen` |
| `cursor` | `x`, `y` in pixels of the frame, `visible` |
| `right` | `right`, `given` |
| `ended` | `reason`, `message` |

A frame has at most 8192 pixels on a side and 8192 x 4320 in all, which holds 8K. A larger screen is sent smaller, in the same shape; `displays` still says its real size. A viewer ends the session when a larger frame is announced, before it makes anything for it.

Binary messages, numbers big endian:

| First byte | Then |
| --- | --- |
| 1, a tile | `seq` u32, `x` u16, `y` u16, `width` u16, `height` u16, format u8 (0 PNG, 1 JPEG), the picture |
| 2, the pointer's shape | `width` u16, `height` u16, `hot_x` u16, `hot_y` u16, a PNG with alpha |

The window says, as JSON text:

```
{"type":"seen","seq":12}
{"type":"pointer","x":0.5,"y":0.25}                 0 to 1 across the frame
{"type":"button","button":"left","down":true}       left, middle, right, back, forward
{"type":"wheel","dx":0,"dy":1}                      notches, down is positive
{"type":"key","key":"KeyA","down":true}             KeyboardEvent.code
{"type":"text","text":"é"}
{"type":"release"}                                  every key and button up; send it on blur
{"type":"pick","display":1}
{"type":"refresh"}
{"type":"ask","right":"control"}
{"type":"stop"}
```

A window that never sends `seen` gets two frames and no more: that is how the picture stays recent on a slow network.

## The crates

| Crate | What it holds |
| --- | --- |
| `formremote-proto` | the messages, their framing and limits, the key names, the `Injector` trait |
| `formremote-session` | certificates, TLS 1.3, the code, the limits on tries, the rights |
| `formremote-capture` | the `Capture` trait, X11, what changed, compression; Wayland, macOS and Windows say that they are not done |
| `formremote-input` | pointer, keys and text on X11, Windows and macOS, which rest when the person at the computer moves |
| `formremote-files` | one file at a time, offered, accepted, checked, never replaced and never started |
| `formremote` | the program: `share`, `view`, `check`, the notice, the window's WebSocket |

## Build and release

```
formremote/build/build.sh x86_64-unknown-linux-gnu
```

builds with the locked versions and stages the archive folder under `formremote/dist/`. `pack.py` holds the rest: `licences` fails when a crate has no permissive licence, `stage` gathers the program and every licence text, `record` writes the hashes into `records/formremote-licence.json`, `pack` makes the reproducible archives and `check` compares the record with the tree. The `formremote` workflow does all of it for the four triples and publishes `formremote-<version>`; a published tag is never replaced.
