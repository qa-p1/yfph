# Group T and TV: words, music and the TV

What was built in this part, and what the next person must know.

## T2: Pads, piano and DJ

`rust/engine/src/music/`, `features/pads.rs`, `lib/phone/pads/`. Tested: notes come in pairs also after a lost phone, C minor never gives E,
the MIDI file opens with the same notes, the decks, and the page with several fingers. Not tried: MIDI ports of other programs on
Windows and Mac, force on an iPhone.

## U3: TV remote

`rust/engine/src/tv/`, `features/tv.rs`, `lib/phone/tv/`, `lib/ui/tv_parts.dart`, and "Send to a TV" under Screens on the computer. Tested against
made-up TVs that answer like Roku, Samsung, LG, Android TV (pairing over real TLS), Chromecast and DLNA; the live stream was read by
ffprobe without a complaint. Not tried: any real TV.

## T1: Dictate, captions and translate

`rust/engine/src/speech/`, `features/dictate.rs`, `overlay/words.rs`, `apps/field.rs`, `lib/phone/dictate/`, `lib/media/dictate_sender.dart`. Tested: the
real models with a recorded sentence, also without any network (`tests/speech.rs`, in the cloud as the job `speech`); commands and
"delete that" on a made-up text field; the voice over a real connection. Not tried: the page with a real phone.

## X1: Easy control

`rust/engine/src/access/`, `features/access.rs`, `lib/phone/access/`, `lib/media/access_sender.dart`, `lib/core/steady_touch.dart`, `lib/ui/one_hand.dart`. Tested: head, brow,
waiting and looking with made-up faces, the picture over a real connection, orders with a made-up ear, a real button pressed by
name on Linux, the switches, tremor and one hand. Not tried: a real face in front of a real phone, buttons by name on Windows and Mac.

Found on the way: the computer refused all touches of the touchpad, keyboard, slides and jog pages, because these pages never said that
they are in use. `lib/core/input_roles.dart` says it for every page.

## T3: Several phones as speakers

`rust/core/src/clock.rs`, `rust/bridge/src/speaker.rs`, `InTimeSpeaker.kt`, `lib/media/sync_player.dart`, `rust/engine/src/media/ear.rs`. Tested: clocks agree within 1 ms over a real link; a
click comes at the same moment for a minute from speakers that are too fast, too slow or at 44.1 kHz; two phones, one of which comes later, were 0.02 ms
apart over the real connection. The tone of "Line them up" is found in a noisy room. Not tried: real phones in a room.
