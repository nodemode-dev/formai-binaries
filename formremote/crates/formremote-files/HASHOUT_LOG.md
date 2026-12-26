# HASHOUT_LOG · formremote-files

Living context log for `formremote/crates/formremote-files/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
formremote-files/
├── src/lib.rs           Step, Event, small helpers
├── src/name.rs          clean_name, can_run, size_text
├── src/send.rs          Sender: one file offered, resumed, sent, confirmed
├── src/receive.rs       Receiver: the question, the unfinished file, the check, the final name
```

## Table of contents

- src/lib.rs · where a resume travels
- src/name.rs · cleaned here although the protocol refuses
- src/receive.rs · the unfinished file; no file is ever replaced; one question at a time

## src/lib.rs

### where a resume travels
- refers-to: src/receive.rs :: Receiver::accept; src/send.rs :: Sender::resume
- kind: decision
- logged: v0.1.0 · 2026-12-26

An accepted answer says what the receiver already holds: `from` is the number of bytes and `held` their SHA-256. The sender goes on from there only when its own first bytes have that hash, else it starts at 0, and the receiver takes a first chunk at either place. A sender that ignores the fields still works.

## src/name.rs

### cleaned here although the protocol refuses
- refers-to: src/name.rs :: clean_name
- kind: decision
- logged: v0.1.0 · 2026-12-26

`formremote-proto` refuses a bad file name when it reads the message. The sending side needs names cleaned, because a file on Linux may be called `a:b.txt`, and the receiving side cleans once more so that no caller can hand it a path. What is allowed is asked of `clean_file_name`, one character at a time, so there is one list and it is the protocol's. The device names and the trailing dot and space follow Microsoft's "Naming Files, Paths, and Namespaces".

## src/receive.rs

### the unfinished file
- refers-to: src/receive.rs :: Incoming::open, is_part
- kind: decision
- logged: v0.1.0 · 2026-12-26

It lies in the folder the person chose, so the last step is a rename on one disk, and its name is made from the size and the name of the offer, so the same offer finds it again after a broken connection. A cancel, a wrong hash, a full disk or a session that a person ended deletes it; only a broken connection keeps it, and the person is told. `Begun` names it to the app, which clears it away when this program cannot. An offered file whose own name looks like an unfinished one gets a `_` in front, else a later offer could open a finished file and write into it.

### no file is ever replaced
- refers-to: src/receive.rs :: Incoming::place
- kind: decision
- logged: v0.1.0 · 2026-12-26

A rename replaces on Linux and macOS. A hard link fails when the name is taken, also by a link that leads nowhere, and `create_new` does the same on a disk without hard links, where the bytes are copied. Neither has a moment between looking and writing. The file never gets the right to run, and nothing here opens it.

### a number never comes back
- refers-to: src/receive.rs :: Receiver::offered
- kind: rationale
- logged: v0.1.0 · 2026-12-26

A sender could offer `notes.txt`, cancel it and offer `evil.sh` under the same number at once. An app that goes by the number still shows the first name, and the yes takes the second file. Numbers therefore only rise.

### one question at a time
- refers-to: src/receive.rs :: Receiver::question
- kind: decision
- logged: v0.1.0 · 2026-12-26

The person answers one file, then it arrives, then the next is asked. Offers wait up to the protocol's `FILES_AT_ONCE`; more are refused by themselves.
