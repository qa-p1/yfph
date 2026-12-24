# Checks that need a real device

Everything that was built but could not be tried without hardware. One entry each: the task, the devices
needed, the exact steps, what should happen, and where to look in the code if it does not. Remove an entry
when it was tried and works.

## L3: Reconnect after Wi-Fi toggle
- **Devices needed:** One computer (Windows, macOS, or Linux) + one Android phone and one iPhone on the same Wi-Fi network.
- **Steps:** Pair phone and computer. Confirm the phone shows connected on Home. Turn Wi-Fi off on the phone for 10 seconds, then turn Wi-Fi back on.
- **Expected:** The link drops to `Reconnecting`, active roles pause, and the phone reconnects automatically within 3 seconds of Wi-Fi coming back and restores paused roles.
- **Where to look if it fails:** `rust/core/src/reconnect.rs`, `rust/engine/src/discovery.rs`, `lib/core/discovery.dart`, `lib/core/real_core.dart`.

## L4: First pairing between phone and computer
- **Devices needed:** One computer running yfph desktop + one Android phone and one iPhone running yfph.
- **Steps:** Open yfph on the computer (opens `/desk/pair` with QR and 6-digit code). Open yfph on the phone, tap `Connect a computer`, scan the QR code (and separately test typing the 6-digit code).
- **Expected:** Both devices trust each other, appear on each other's Home / Devices pages, and survive restarting both apps without re-pairing.
- **Where to look if it fails:** `rust/core/src/handshake.rs`, `rust/engine/src/ipc.rs`, `rust/bridge/src/session.rs`, `lib/core/engine_core.dart`, `lib/core/real_core.dart`.

## C1: Pointer, dragging, multi-click, smooth scroll and shortcuts on real OSes
- **Devices needed:** Windows 10/11 PC, macOS 13+ Mac, and Ubuntu/Wayland/X11 Linux PC + one paired phone.
- **Steps:** Complete one-time input setup where prompted (Linux udev rule, macOS Accessibility). Open Touchpad on the phone and move the cursor slowly, tap-and-drag a window by its title bar, double-tap to select a word, two-finger scroll a long web page, and press Ctrl+C / Cmd+C from Keyboard.
- **Expected:** Cursor tracks smoothly without jitter, dragging moves windows cleanly on macOS/Windows/Linux, double-click highlights words, scroll glides smoothly, and Ctrl/Cmd+C copies text. Locking the phone while holding Shift releases Shift immediately.
- **Where to look if it fails:** `rust/engine/src/input/{windows,macos,linux,keymap}.rs`, `rust/engine/src/setup/input.rs`, `lib/core/gestures.dart`.

## C2: International Unicode typing ("Café ☕ नमस्ते")
- **Devices needed:** Windows, macOS, and Linux computer + one paired phone.
- **Steps:** Open a web browser address/search box and a plain text editor on the computer. Open Keyboard on the phone and type or paste `"Café ☕ नमस्ते"`, including autocorrecting a word and backspacing an emoji.
- **Expected:** The exact string `"Café ☕ नमस्ते"` arrives whole and in order in both browser and editor; on Linux, clipboard contents prior to pasting Unicode are restored afterward.
- **Where to look if it fails:** `lib/core/type_sync.dart`, `rust/engine/src/input/{text,windows,macos,linux}.rs`.

## M1: Virtual camera visibility across host apps
- **Devices needed:** Windows 11 PC (build >= 22000), Linux PC with PipeWire + `v4l2loopback`, and macOS 13+ Mac with OBS Studio 30+.
- **Steps:**
  - Windows 11: Run the installer with "Add yfph Camera" on, start the webcam, and open Windows Camera, Chrome, Zoom, Teams, Discord, and OBS.
  - Linux: Run camera setup (`v4l2loopback` with `exclusive_caps=1 card_label="yfph Camera"`), run `vcam_proof`, and check Chrome, Firefox, OBS, and a Flatpak app on PipeWire.
  - macOS: Start OBS Virtual Camera once, quit OBS, run `vcam_proof`, and check FaceTime, Chrome, Zoom, and Safari.
- **Expected:** Moving bar test pattern with counter renders upright with right colours at 1280×720 30 fps; stopping `vcam_proof` displays the calm still frame cleanly without freezing host apps.
- **Where to look if it fails:** `native/windows/vcam/vcam.cpp`, `rust/engine/src/vcam/{windows,macos,linux}.rs`, `rust/engine/src/setup/vcam.rs`.

## M2: Virtual microphone visibility and latency across host apps
- **Devices needed:** Windows PC (Secure Boot on + VB-CABLE), macOS 13+ Mac, and Linux PC with PulseAudio/PipeWire.
- **Steps:**
  - Linux: Run `cargo run --example vmic_proof` and record `yfph Mic` in Chrome, Zoom, and Discord.
  - macOS: Set up yfph Mic in the app (without rebooting), run `vmic_proof`, record `yfph Mic`, then undo the setup and see that it is gone without rebooting.
  - Windows: Install VB-CABLE (and optionally test VirtualDrivers Virtual-Audio-Driver with Secure Boot enabled), run `vmic_proof`, and record `CABLE Output` in Chrome, Zoom, and Discord.
- **Expected:** Clean 440 Hz tone recorded with push-to-recording delay under 40 ms and no clicks; modules/driver remove cleanly without reboot.
- **Where to look if it fails:** `native/macos/vmic/yfph_audio_driver.c`, `rust/engine/src/vmic/{windows,macos,linux}.rs`, `rust/engine/src/setup/vmic.rs`.

## M4: 10-minute 1080p30 webcam call and clock-latency measurement
- **Devices needed:** One computer (Windows, macOS, Linux) + one Android phone and one iPhone.
- **Steps:** Start Webcam at 1080p30 on the phone and open a 10-minute video call or preview on the computer. Point the phone camera at a millisecond clock on the computer screen, rotate the phone 90° and back, switch front/back lenses, and toggle Wi-Fi briefly.
- **Expected:** Output resolution stays fixed without app renegotiation; upright phone gets blurred side pillars; 2s disconnect shows the reconnecting still at 5 fps; glass-to-glass latency matches the speed targets.
- **Where to look if it fails:** `lib/media/{camera_sender,rtc_session}.dart`, `rust/engine/src/media/{rtc,framing}.rs`.

## M6: 30-minute microphone call without clicks or drift
- **Devices needed:** One computer + one Android phone and one iPhone.
- **Steps:** Run a 30-minute voice call using `yfph Mic` with Denoise, Steady volume, and When I speak tested, plus headphone-only Hear myself monitoring.
- **Expected:** Clear voice with background fan/typing suppressed, zero clicks, steady latency over 30 minutes, mute silences audio on the phone, and Hear myself refuses to play on phone speaker.
- **Where to look if it fails:** `lib/media/mic_sender.dart`, `rust/engine/src/media/voice.rs`, `rust/engine/src/vmic/`.

## M8: 1-hour webcam soak on charger and phone-call interruption
- **Devices needed:** One Android phone and one iPhone on chargers + paired computer.
- **Steps:** Run Webcam + Mic for 1 hour continuously; place an incoming phone call midway and hang up; also verify foreground notification Stop button on Android and iPhone background audio survival.
- **Expected:** Session runs the full hour without OS killing it; battery/thermal care drops smoothly to 720p30/720p24 if warm and recovers after 2 minutes; phone call pauses mic and resumes automatically afterward.
- **Where to look if it fails:** `lib/media/{care,background}.dart`, `android/app/src/main/AndroidManifest.xml`, `ios/Runner/Info.plist`.

## A1–A4: Voice changer, soundboard, PC loopback & mixer on real OSes
- **Devices needed:** Windows, macOS, and Linux computer + one Android phone and one iPhone.
- **Steps:** Enable Voice changer ("Robot" & "Me") in a call; play built-in clips from Soundboard and test `Lower my mic while a clip plays` and `Stop all sounds`; turn on `PC to phone` with `PC stays silent` and kill `yfph-engine` mid-session then relaunch; on Android test `Phone to PC` playback capture; adjust per-app volumes in Mixer (and verify macOS shows main volume + plain explanation).
- **Expected:** Smooth click-free voice switching with <30 ms added delay; dual-mix clips reach call & headphones cleanly; PC speaker volume restores automatically on restart after kill; iOS hides `Phone to PC`; Android warns when mic + speaker are active without headphones.
- **Where to look if it fails:** `rust/engine/src/media/{voicefx,clips}.rs`, `rust/engine/src/media/loopback/`, `rust/engine/src/apps/mixer/`, `lib/phone/{voice,soundboard,sound}/`.

## V1–V4: Multi-camera, teleprompter, Windows 10 DirectShow camera & VMC avatar
- **Devices needed:** Windows 10 PC (build 19045), Windows 11 / macOS / Linux PC, and two paired phones + VSeeFace/Warudo/OBS.
- **Steps:** Connect two phones on Multi-camera, test PiP, fade, and voice auto-cut; test Teleprompter voice-gated scrolling and rotation retention; run the installer on Windows 10 and verify `yfph Camera` in Chrome, Zoom, and Discord; run Avatar and receive VMC UDP on `127.0.0.1:39539`.
- **Expected:** Fixed output size across cuts; auto-cut waits 1.2 s and holds 4 s; teleprompter stops within 400 ms of silence; Windows 10 shows `yfph Camera` in Chrome/Zoom/Discord; VSeeFace receives head/blendshape VMC packets.
- **Where to look if it fails:** `rust/engine/src/media/director.rs`, `lib/core/prompter.dart`, `native/windows/vcam/`, `rust/engine/src/{features/avatar.rs,avatar/}`.

## G1–G4: Virtual gamepad, steering wheel, presentation overlay & Party mode
- **Devices needed:** Windows PC (ViGEmBus 1.22.0), Linux PC (`uinput`), macOS Mac (keymap mode), 1 host phone + 2 guest phones/browsers.
- **Steps:** Open Gamepad on the phone and check hardwaregamepadtester.com plus one Steam game (verify rumble vibration reaches phone); test Steering wheel tilt calibration; open Slides in PowerPoint/Keynote and verify Laser/Spotlight/Ink overlay and speaker notes; start Party mode and join from 2 browser tabs via QR, test buzzer race and Stop Party port closure.
- **Expected:** Zero stuck inputs after disconnect, rumble felt on phone, PowerPoint/Keynote notes appear while non-slide apps hide them, browser Party controls work without installing anything.
- **Where to look if it fails:** `rust/engine/src/gamepad/`, `rust/engine/src/overlay/`, `rust/engine/src/apps/slides/`, `rust/engine/src/party/`, `lib/phone/{gamepad,wheel,layouts,party}/`.

## K1–K3: USB cable unplug failover, Android Bluetooth HID, Wake-on-LAN & walk-away lock
- **Devices needed:** Android 9+ phone, iPhone, Windows/macOS/Linux PC, and a Bluetooth host (TV or laptop without yfph installed).
- **Steps:** Connect phone via USB tethering with Webcam active, verify `"USB"` badge, then unplug cable; do the same with USB debugging on and Wi-Fi off; open No-install mode on Android and pair directly to a laptop/TV without yfph; test Wake-on-LAN packet from phone and 20 s Bluetooth walk-away lock + Linux `loginctl` fingerprint unlock.
- **Expected:** Unplugging USB switches to Wi-Fi within 3 s without stopping the camera; Android types and moves cursor over Bluetooth HID (or displays `"Your phone's maker turned this off"` if OEM disabled HID); WoL wakes sleeping PC.
- **Where to look if it fails:** `rust/engine/src/usb.rs`, `android/app/src/main/kotlin/io/github/qap1/yfph/HidBridge.kt`, `lib/core/bluetooth_keyboard.dart`, `rust/engine/src/apps/power.rs`.

## Screens

- **Taking and adding screens:** On Windows 10 and 11, macOS 13 or newer, GNOME, KDE, Hyprland, Sway and X11 run
  `cargo run --example screen_proof` and look at `screen.png`; then the same with `-- --extra`. The extra
  screen is gone afterwards, and also after the program was killed and started again.
- **Pen:** Pressure and tilt show in Krita on all three systems.

## Automations, plugins and presets

1. Computer: Automations, "New automation": when a program of yours opens, start the webcam, "Take it back
   afterwards" on. Open the program: the phone's camera turns on. Close it: the camera turns off.
2. The same with "I walk away with my phone" and "Lock the computer". Put the phone in a pocket and walk ten steps.
3. Android: Automations, new, "I tap an NFC tag", hold the phone to an empty tag. Save it with a step. Lock and unlock the
   phone, close yfph, tap the tag: yfph opens and the step runs.
4. Android: a rule with "Quiet the phone". The first time yfph asks for Do not disturb; allow it, run it again.
5. Plugins: add "Smart lights", allow it on the computer, type the address of a WLED, Tasmota or Shelly light, and put
   "Light on or off" on a deck button.
6. Preset "Meeting" while the touchpad is on: end the preset. The touchpad stays on.

## The computer's window, keys and mouse

1. Close the window: it says once that yfph keeps running, and the icon stays in the tray (Mac: menu bar). Windows and
   Mac: a click on the icon opens the small panel beside it, a click elsewhere closes it. Right click: the menu.
2. Start a webcam: the icon changes, and the menu says "In use: Webcam". "Quit" ends the camera and the engine.
3. Settings, "Start with the computer": sign out and in. yfph is in the tray without a window, and the phone finds it.
4. In any other program press Ctrl Alt M: the mic of the phone is muted. Under Keys and mouse give a hotkey keys that
   another program has: it says so and keeps the old ones.
5. Two computers: on both open yfph. On the first: Keys and mouse, "Add a device to the line", the second one, and type
   the code from its "Add a device" page. Push the pointer past the side for a moment: it goes over with the keyboard.
   Hold Shift and pull the network cable: the pointer is back at once, and Shift is not stuck on either.
   Ctrl Alt Home brings it back, too. Try it with Windows, a Mac and Linux (X11) as the first one.
6. The same with an Android phone: "Allow it on the phone", then point, click, scroll and type in a text field.
7. Linux: "Unlock this PC from my phone", lock the computer, and on the phone: Computer, Unlock. It wants a fingerprint.
8. Turn "Show as an Xbox-style controller" off and open the gamepad: a text editor gets W A S D.
9. A Watch alert while the window is closed shows a notification of the system.

## Music pads

1. Play the pads with several fingers, and roll the thumb: soft and hard sound different on phones that can tell.
2. Mac or Linux: open a music program and choose `yfph` as MIDI input. A pad and a key arrive there; turn "Sounds of yfph" off.
   Windows: install loopMIDI, make a port, choose it under "MIDI to ...", and choose it in the program too.
3. Hold a key and turn the phone's Wi-Fi off: the note ends within a few seconds.
4. DJ: load two songs, play the first, "Sync" the second and play it: the beats fall together. Move the crossfader.
5. "Record as MIDI", play, turn it off, and open the file from Music, yfph.

## TV remote

Do 1 to 5 for each kind you have: Roku, Android TV or Google TV, Samsung (2016 or newer), LG (webOS), Chromecast, and any other TV. Write
the model and what worked in `docs/findings.md`.

1. The TV is on and in the same network as the computer. Phone: TV remote. The TV is in the list with its own name. Choose it.
   Android TV shows a code: type it. Samsung and LG ask on the TV: choose Allow.
2. Arrows, OK, Back, Home, volume, mute, and play in a film app. Hold an arrow: it goes on.
3. Open the search on the TV, tap the keyboard, send a word with an accent, "Erase", "Enter".
4. Open an app from the remote. "All": pin another one.
5. Power: the TV goes off. Power again: it wakes (some TVs need "Turn on with Wi-Fi" in their settings) and is connected again.
6. "Put my phone on the TV": three photos, go on with the arrows, one that was taken upright. A film: pause, 10 seconds on. "Take it off".
7. The screen of an Android phone, turned both ways, and the screen of the computer with sound. Note how late it is.
8. Turn the TV off at the wall while the page is open: it says so within ten seconds.

## Dictate, captions and translate

1. Phone: Dictate, download "Quick". Stop it half way with the Wi-Fi off, then "Go on".
2. Click into a mail on the computer, "Start listening", say two sentences, "new line", another one, "delete that". Try the same in a chat
   (nothing is sent), in a browser and in Word. Windows and Mac: "Cursor found" shows, and "No text field" on the empty desktop.
3. "Open <a program>", "mute me" while the phone is the mic of a call, "stop listening".
4. Captions: play a video on the computer. The words are on the phone and over the video, also in full screen. Windows: also while a call shares the screen.
5. Translate from another language into English with "Say it out loud" on: the phone reads it, and does not hear itself.
6. Translate into French: it asks for a download the first time, and works after it with the internet off.
7. TV remote: the microphone, say a film in the search of the TV.
8. Lock the phone while it listens: it goes on (Android shows its notification, an iPhone its orange dot).

## Easy control

1. Put the phone in front of you, switch on "Move with my head". After "Look straight ahead", turn: the mouse follows. Look ahead: it rests.
2. Raise a brow: one click. Rest the pointer on a button for the time of "Hold to click": one click, and no second one.
3. "Look to scroll": look at the lower edge of the screen for a moment.
4. "Voice control": "Open <browser>", "Click <a link>", "Scroll down", "Type hello", "Undo". Windows and Mac: also in Settings and in a mail.
5. "Switch control" with one button, and with a Bluetooth switch or keyboard (space and enter). Close and open yfph: the switches are there again.
6. "Ignore shaky taps": tremble while you tap the touchpad. Nothing is dragged.
7. "One-handed layouts": open the touchpad, keyboard, deck and TV remote. Move it to the other hand.
8. "Call family": the phone asks before it calls.
9. **Touchpad, keyboard, slides and jog right after opening them:** the first touch already works, and the computer shows that the phone is used.
   After half a minute without a touch that is gone again.

## Party

1. Two other phones scan the code, one iPhone in Safari and one Android in Chrome. "Start the game" with a game for several players.
2. Each phone moves its own player. One phone locks its screen while a button is held: the computer lets go of it.
3. Buzzer: both press at once. One is first, on all screens. "Next question".
4. Drawing pad: both draw at the same time on the whiteboard of the computer.
5. Take one player out. The same phone cannot come back with the code.
6. Windows: the firewall does not ask, or asks once.

## V4: Avatar
- **Devices needed:** A computer, one Android phone and one iPhone, VSeeFace or Warudo, and a `.vrm` file of your own.
- **Steps:** Open Avatar and tap Start. Blink, open the mouth, raise the brows, turn the head, show both hands. Switch to Robot and "Just me".
  Tap Import and choose the `.vrm` file. Turn on Whole body, put the phone 2 m away and walk. In VSeeFace turn on the VMC receiver at port
  39539. Open the camera in Zoom.
- **Expected:** The phone shows the avatar like a mirror and it follows within a quarter of a second; Zoom shows the same avatar, not mirrored;
  VSeeFace moves too. With "Data" Zoom loses the picture and VSeeFace goes on. A file that is no avatar gives one sentence.
- **Where to look if it fails:** `rust/engine/src/features/avatar.rs`, `rust/engine/src/avatar/`, `lib/media/avatar_sender.dart`.

## T3: Several phones as speakers
- **Devices needed:** A computer and two or more phones, one of them an iPhone.
- **Steps:** Sound, Speakers, turn on two phones and play music with drums. Walk around. Tap "Line them up" while holding the phone between the others. Let it play
  for ten minutes. Turn a third phone on. Try Left, Right and Back.
- **Expected:** After lining up there is one sound and no echo, also after ten minutes. The third phone starts in time. The computer stays silent.
- **Where to look if it fails:** `rust/core/src/clock.rs`, `rust/bridge/src/speaker.rs`, `InTimeSpeaker.kt`, `rust/engine/src/media/ear.rs`.

## Scan

1. Live desk: put a phone over a sheet of paper, start it, and look at yfph Camera in a call. The sheet is straight and upright.
2. Page: three pages with "Keep scanning", then one PDF. Try a crumpled page and a receipt in bad light.
3. Text: printed words and handwriting, in the light and in the dark. They arrive where the cursor of the computer is.
4. Code: the code of a Wi-Fi network, a web page and the barcode of a book. The meaning shows first.

## Watch

1. An old phone on a charger looks at a room for a night. In the morning "Last night" has the clips, and the phone is not hot.
2. Draw an area. Walk past outside of it: nothing. Walk through it: an alert on the computer and on your other phone.
3. Bark, crying and glass from a video, one metre away. Talk back through the phone, play the lullaby, turn the light on.
4. Set the computer to sleep after a minute and leave it alone while a phone watches. It stays awake. Stop watching: it sleeps.
5. While a phone watches, turn the Wi-Fi of your other phone off, walk past, and turn it on within two minutes. The alert comes, once.

## Shoot

1. Time-lapse: one picture every 5 seconds for an hour with the phone on a charger. The film is as long as it said before.
2. Stop motion: twenty pictures with the ghost of the last one. Take the last one back.
3. Release the shutter from the computer, with the countdown, and with a raised hand.

## OBS

1. In OBS: Tools, WebSocket Server Settings, turn it on. In yfph put "OBS" on a deck button and type the password.
2. Change the scene, start and stop recording, and mute a sound. The button shows what is on. Close OBS and press: it says so.

## R1: When things go wrong

One phone is webcam and keyboard in a call. Do each, and afterwards nothing needs a restart of either app: the picture is back, no key is
stuck, and the call kept its camera.

1. The computer sleeps and wakes. The phone is locked and unlocked.
2. The phone changes its Wi-Fi, from 5 GHz to 2.4 GHz and back. A VPN is turned on, on the phone and on the computer.
3. Swipe the phone app away and open it. End `yfph-engine` in the task manager.
4. Open the camera app of the phone. Take the camera permission away in the settings of the phone.
5. A second phone starts its camera, too.

## R2: Speed and size

1. Both devices on 5 GHz. Film a clock with milliseconds on the computer, and photograph the clock and yfph Camera together: the difference is
   the delay of the webcam. Write it in the speed list of `docs/findings.md`, one line for each system.
2. The same for the pointer: film the finger and the screen with 240 pictures a second.
3. `dart run tool/measure.dart` while a webcam in 1080p30 runs, on a laptop that is about five years old.

## R3: Installing and removing

1. Windows 11 and 10: install with everything on. Windows asks once. "yfph Camera" is in the Camera app, the phone connects without a question
   of the firewall, `yfph status` works in a new terminal, and yfph is there after signing in. Uninstall: all of it is gone.
2. macOS on both kinds of processor: the image opens, "Open Anyway" works, and the microphone can be set up and undone.
3. The .deb on Debian 12 and Ubuntu 24.04, the AppImage on Fedora and Arch.
4. An iPhone with AltStore: add the source, install, and renew.
5. An Android phone: open the APK from the browser. Then a newer one over it: the paired devices are still there.
