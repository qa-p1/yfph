# Group D: Screens and drawing

The first version of the engine part (`7243d4d`) had only stand-ins: every screen backend returned no
picture, the pen backends only remembered the last event, and the virtual screens were entries in a list.
They were replaced.

## Works, with tests that run here

- **Taking the screen** (`rust/engine/src/media/screen/`): `Screens` takes each screen or window once,
  however many phones look. Each phone gets its own speed, size and part of the picture. X11 is tested on a
  real X server (`tests/screen_x11.rs`): size, pointer, changes only, colours.
- **To the phone** (`rust/engine/src/media/host/shows.rs`): streams `screen`, `remote`, `game`, `draw` and
  `wall`, tested from the picture to the phone and back to the mouse and pen (`tests/media.rs`).
- **The screen as a camera** next to the phones (`director {with_screen}`).
- **Wall and edge logic** (`tests/wall_edge.rs`): finding five slanted markers, 30 viewers, handing the
  keyboard over and back.

## Written and compiled, not yet seen on a real computer

- Windows Graphics Capture with the older copy as fallback; ScreenCaptureKit; the portal with PipeWire in
  the helper `yfph-screen` (`rust/screen/`).
- Extra screens: Virtual Display Driver on Windows, `CGVirtualDisplay` on a Mac, Hyprland, Sway, and the
  portal's virtual source on GNOME and KDE. X11 cannot add one and says so.
- Pens: synthetic pointer on Windows, tablet events on a Mac, a `uinput` tablet on Linux.

`cargo run --example screen_proof [-- --extra]` shows on a computer whether these work.

## The pages

- **Phone:** `lib/phone/{screens,draw,wall}/` with Screens, Extended, Remote, Stream, Draw, Wall, Frame, Clock and Light. **Computer:**
  `lib/desk/{screens,board}/` with the arranging page, the whiteboard and sharing to a class (`web/view/`).
- What can only be seen on real computers is in `docs/device-tests.md` under Screens.
