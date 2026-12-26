# formremote · threat model

Written for version 0.1.0. It says what the program defends, how, and what it leaves open.

## What is protected

- the screen, the input and the files of the computer that shares;
- the person who shares: they always know who is connected and can end it at once;
- the computer that helps, which reads pictures and names from a computer it does not know.

## Who may attack

1. Anyone else on the same network who can connect, guess, listen, change or repeat traffic.
2. A computer that stands between the two and pretends to each to be the other.
3. The person who was let in, or their computer, doing more than was allowed.
4. The computer that is being helped, attacking the helper.
5. Another program or web page on either computer.

Outside the model: somebody who already controls one of the two computers, a person who is talked into telling the code and allowing everything, and traffic analysis. The sizes and times of messages are visible to the network.

## The defences

| Threat | What stops it |
| --- | --- |
| reading or changing traffic | TLS 1.3 only (rustls), with a new P-256 key and certificate on each side for every run, held in memory and never written. No resumption, no tickets, no early data, no older version. |
| a computer in the middle | Nobody signs these certificates, so TLS alone does not say who is there. The code does. Both sides run SPAKE2 over the code with the SHA-256 of both certificates as identities, and then prove the result over a transcript that also holds the TLS exporter of this connection. A computer in the middle has another certificate and another exporter, so the proofs do not match, even when it passes every message on unchanged. |
| guessing the code offline | SPAKE2 gives an attacker one guess for each run and nothing to test guesses against later. Received elements outside the prime order group are refused, as RFC 9382 section 7 demands. |
| guessing the code online | Nine digits from the system's random source. Three tries for an address, with a growing wait between them, and ten for everybody together; then the sharing ends. A try is charged before it is answered and given back only when it was right, so tries at the same time or broken off do not win a guess. All ten succeed with a chance of one in a hundred million. |
| repeating a recorded session | Every connection has its own exporter and fresh exchange, and a code works once. |
| using the code later | It is gone after the first session, changes after ten minutes, and after three codes without a session the program ends. |
| a stranger who has the code | The person is asked before anything is seen. The question shows the name, which is only a claim, and the address. No answer within a minute is a no. |
| doing more than was allowed | Each message names the right it needs, and the sharer's program checks it. A message for a right that was never given ends the session. Three refusals of a right and it is not asked again. |
| answering a question from afar | Control could click Allow on the sharer's own screen. While a question is open there, all input from the viewer is thrown away and every key it held is released. |
| working against the person at the keyboard | A touch of the mouse or keyboard by the person there pauses the viewer's input. At a lock screen or a password prompt that is recognised, nothing goes in. |
| a harmful file | Each file is one more question, with its size and a warning when it can be started. It is checked against its SHA-256, never replaces another, and is never opened. No answer within a minute is a no. |
| staying unnoticed | The session starts only after the notice is on the screen. It is put back on top when something covers it, and when it is closed or cannot be shown the session ends. The program has no option to hide it. |
| not letting go | Stop, Esc three times, or the end of the app that started the program ends the session. It does not wait for the network. Keys and buttons that were held are released. |
| reaching it from the internet | It binds to private addresses one by one, never to all, and refuses a caller or a target whose address is not private (RFC 1918, RFC 3927, RFC 4193, link-local). |
| filling memory | Each kind of message has its own limit, checked from the five byte header before anything is allocated. At most four connections wait at a time, each for ten seconds. Queues have fixed lengths. |
| a screen too large for the helper | A frame of more than 8192 pixels on a side, or 8192 x 4320 in all, ends the session with a message before the window hears of it. The FormTools window checks the same again before it sizes its canvas. |
| a false picture for the helper | A tile must lie in its frame, and the size in its PNG or JPEG head must be the size it names, before the window gets it. The window's own decoder does the rest. |
| misleading names | Control and direction characters are removed from names that are shown. A file name with a path, a leading dot or a Windows device name is refused. |
| another program at the window's socket | It listens on 127.0.0.1, on a path of 256 random bits, and takes messages of at most 16 KB. `--origin` also binds it to one page. |

## What is left open

- **Control is control.** Once it is allowed, the other person can do what the person at the keyboard can: open a terminal, change settings, start other programs. The rights limit what formremote does, not what can be done with a keyboard. The question should say so.
- **The notice can be fought.** A program running as the same user can draw over it, slow it or end formremote. X11 does not separate programs of one user. The notice comes back on top, four times a second at most.
- **A key after a crash.** X11 keeps a key down when the program that pressed it dies. If formremote is killed while the viewer holds one, it stays down until somebody presses it or control is given again.
- **Half a file.** When the connection breaks while a file arrives, the part that came stays in the chosen folder as `formremote-….part`, and the last message says so. Every other end removes it. If formremote itself is killed it can do neither; an app has the path and removes the file, but in a terminal it stays until the same file is sent again or the person deletes it.
- **Esc from a program** on the sharer's computer that comes within 300 ms of an Esc of the viewer is taken for the viewer's and not counted. An Esc from a real keyboard always counts.
- **The answer is trusted.** formremote believes its standard input. Another program of the same user that can type into the app could answer for the person.
- **Anyone on the network can end the sharing** by giving ten wrong codes from four addresses. That is chosen: ending is safer than waiting.
- **The code has 30 bits,** which is enough only because tries are few. Do not raise the limits without a longer code.
- **`spake2` has had no independent audit,** as its own documentation says, and neither has formremote.
- **No protection against a future quantum computer.** The TLS provider is ring, without a hybrid key exchange. Somebody who records a session now could read it then.
- **Private does not mean trusted.** On a guest network everybody has a private address. The code and the questions are the protection, not the address.
- **IPv6 link-local addresses** are accepted as callers but not listened on.
- Names, addresses and the window's address go to standard output. An app must not log them.
