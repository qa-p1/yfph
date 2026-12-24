# Group P: The phone on the computer

What was built in this part, and what the next person must know.

## P1: See and control the phone, P2: Notifications and calls

`android/.../{PhoneScreen,Notifications}.kt`, `lib/media/phone_screen_sender.dart`, `rust/engine/src/features/`, `lib/desk/phone/`. The first
version had only helpers in Kotlin that nothing called; now both services are registered, the picture goes over the same link as
the webcam, and a click on the computer is a tap at the same place of the phone. Nothing of a notification is written to disk, and
a locked computer hides the text. Tested with a stand-in for the phone. Not tried: a real Android phone.

## P3: One keyboard, many computers

`rust/engine/src/edge/` (line, push, visitor, one capture per system), `features/edge.rs`, `hotkeys/`, `features/keys.rs`,
`lib/desk/input/`, `lib/media/phone_edge.dart`. Tested: `rust/engine/tests/edge.rs` leads a session over a real link and cuts it
with a key held, and hears hotkeys, a push at the side and a typed capital letter on a real X server; the unit tests of the
line; `test/media/phone_edge_test.dart`. Not tried: Windows hooks, the event tap of a Mac, the portal of Wayland, an Android
phone. The steps are in `docs/device-tests.md`.

The window, the tray, one running copy and the hidden start were run on Linux (X11 with a test tray): the place and size
come back, closing hides and says so once, a second start shows the window, and Quit ends the engine.
