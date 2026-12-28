# HASHOUT_LOG · formremote-input

Living context log for `formremote/crates/formremote-input/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
formremote-input/
├── src/lib.rs           open, permission, ask_permission, Hold, the Platform trait
├── src/control.rs       Control: pause, Esc three times, hold; the keeper thread
├── src/typed.rs         small parts Windows and macOS share
├── src/x11/mod.rs       XTEST: pointer, buttons, wheel, keys, text, stuck keys
├── src/x11/keymap.rs    XKB: keys by place, characters in the active layout, free keys
├── src/x11/watch.rs     XInput 2.2 raw events: a hand or a program
├── src/x11/screen.rs    locked screens and password prompts
├── src/windows.rs       SendInput, hooks, secure desktop, integrity
├── src/macos.rs         CGEvent, event tap, permission, secure input
```

## Table of contents

- src/control.rs · the rules sit in front of every platform
- src/x11/mod.rs · why Wayland says no; text on a layout that lacks the character; stuck keys
- src/x11/screen.rs · how a lock is recognised, and what is not seen
- src/windows.rs · what Windows does not tell; not run
- src/macos.rs · the permission; not run

## src/control.rs

### the rules sit in front of every platform
- refers-to: src/control.rs :: Control, keep, look
- kind: decision
- logged: v0.1.0 · 2026-12-26

A platform only injects, listens for a hand, and says why nothing may go in. Pausing, counting Esc and letting go of held keys are done once, in `Control`. The keeper thread is needed because a helper may hold a key and send nothing more: the key has to come up the moment the person moves, not at the helper's next message. Input during a pause is dropped, not queued, or it would land somewhere else later. A press looks at the screen first, because a password prompt can open between two looks. When the watcher fails, control ends: without it nobody could stop the helper by hand.

The helper's own Esc does not count. The watcher passes on only that something was touched and whether it was Esc.

## src/x11/mod.rs

### why Wayland says no
- refers-to: src/x11/mod.rs :: on_wayland
- kind: decision, todo
- logged: v0.1.0 · 2026-12-26

On Wayland, XTEST reaches only XWayland windows, so half of the desktop would ignore the helper. The way in is the portal `org.freedesktop.portal.RemoteDesktop`: CreateSession, SelectDevices, Start with the system's own dialog, then the Notify methods or ConnectToEIS. `NotifyPointerMotionAbsolute` needs a stream of the same session, so the picture and the pointer have to come from one portal session, which the capture crate would open. Until that is built, `open` and `permission` say plainly that control is not available. TODO: one portal session shared by capture and input.

### text on a layout that lacks the character
- refers-to: src/x11/mod.rs :: X11::lend, X11::type_chars
- kind: decision
- logged: v0.1.0 · 2026-12-26

Text first uses the keys of the active layout, plain or with Shift. Any other character borrows a key that has no meaning in the layout. Programs read the keyboard table after they hear it changed, so all characters of a run are lent before the first is typed and up to 24 keys take turns; giving the table back happens when control ends. Caps Lock is switched off for the text and on again, and modifiers the helper holds come up and go down again.

### stuck keys
- refers-to: src/x11/mod.rs :: X11::release_stuck
- kind: decision
- logged: v0.1.0 · 2026-12-26

The server keeps an XTEST key down after the program that pressed it was killed. `open` asks the XTEST devices what they hold and lets go of it. Drop covers every other end.

## src/x11/screen.rs

### how a lock is recognised, and what is not seen
- refers-to: src/x11/screen.rs :: covered, prompt, follow_session
- kind: decision, limit
- logged: v0.1.0 · 2026-12-26

XTEST input does reach a screen locker, so this crate has to hold back by itself. Locked is: logind's LockedHint, or a viewable override-redirect window over the whole screen that takes clicks. A compositor's drawing window also covers the screen, but its input shape is empty. A full screen game of the same kind is held back too, which is the safe mistake. A password prompt is known by the window class of the programs in `PROMPTS`. Not seen: a prompt the desktop shell draws itself inside its own window (GNOME Shell on X11), a prompt of a program not in the list, and a password field in a web page or an app.

## src/windows.rs

### what Windows does not tell; not run
- refers-to: src/windows.rs :: higher_in_front, on_own_desktop
- kind: decision, limit
- logged: v0.1.0 · 2026-12-26

Microsoft's page on SendInput says it is subject to UIPI: only windows of equal or lower integrity take the input, and neither the return value nor GetLastError says that UIPI stopped it. So the integrity of the window in front is compared with our own and the helper is told. The program does not ask for `uiAccess` and does not run elevated. The lock screen, sign-in and the elevation question are on another desktop; when the input desktop is not `Default` input is held back. Type-checked for `x86_64-pc-windows-gnu`; never linked or run.

## src/macos.rs

### the permission; not run
- refers-to: src/macos.rs :: allowed, NEEDED
- kind: decision, limit
- logged: v0.1.0 · 2026-12-26

Both the Accessibility trust and the access to post events are checked, before start and at every look, because a person can take them back or let the system ask each time. Apple's developer news of 16 November 2026 splits the setting in macOS 27.3 into Accessibility and System & App Protection Override and says old grants stay; it does not say which of the two covers posted events, so the explanation names both. TODO: settle it on a Mac with 27.3. Secure event input, which password fields switch on, holds everything back. The two session keys in `locked` were written from memory and not checked against Apple's headers; TODO: check both on a Mac.

Coordinates of events are points. `pointer` takes the desktop as points from its top left, which has to match what a macOS capture will report. Type-checked for `aarch64-apple-darwin`; never linked or run.
