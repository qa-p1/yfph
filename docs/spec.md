# yfph: what it does

What yfph does, screen by screen.

**Your fav peripheral hub.** Any device you own can become any part of your computer: its webcam,
mic, touchpad, keyboard, gamepad, control deck or second screen, several at once.

Today this takes a different app for each job, most with ads or a paywall. yfph is one app that does
all of it, looks good, and is free with no account.

**Who uses it:** people in calls with a bad laptop camera, students, streamers, gamers, people
presenting, people drawing, people on the sofa, and anyone with an old phone in a drawer.

## Words

- **Computer**: Windows, macOS or Linux running yfph. It receives.
- **Phone**: A phone or tablet running yfph. It provides.
- **Role**: One thing a phone can be: webcam, mic, deck and so on.
- **Preset**: Several roles with their settings, started by one tap.
- **Virtual camera / mic**: What other apps see: "yfph Camera" and "yfph Mic".
- **Engine**: The background program on the computer that does the work.

## Rules for every feature

- Pair once. After that, devices reconnect by themselves within 3 seconds of seeing each other.
- Everything is encrypted between the two devices, on the local network or a cable. Nothing goes to
  the internet.
- Several phones can serve one computer at the same time. A phone serves one computer at a time and
  can switch.
- Everything works in light and dark, upright and sideways, on phones, tablets and computers.
- Anything live shows on both sides, with **Stop all** one tap away.
- If the link drops, the role stays on, shows "Reconnecting", and carries on when the link is back.
  The virtual camera shows a still "yfph is reconnecting" picture, and the virtual mic is silent.
- Every permission is asked for when it is first needed, after one sentence that says why.
- Settings are kept when the app closes.

## Speed

Targets, with both devices on the same 5 GHz Wi-Fi:

- **Scan to connected**: 2 s.
- **Touch to pointer movement**: 20 ms, never over 40.
- **Webcam at 1080p30, lens to virtual camera**: 150 ms.
- **Mic, voice to virtual mic, with noise removal**: 60 ms.
- **Gamepad press to game**: 15 ms.
- **Deck button to action**: 100 ms.

## What each system allows

"Proven by" names the task that must confirm it on a real machine. Until then it is an expectation.

### Computers

- **Touchpad, keyboard, media** (proven by C1)
  - Windows: Built in. Apps run as administrator ignore it.
  - macOS: Needs Accessibility permission.
  - Linux: One-time setup with a password, then built in.
- **Webcam** (proven by M1)
  - Windows: 11: built in, installed once by our installer. 10: an older method, also installed once.
  - macOS: Through the free OBS Studio's camera. Apple charges for our own.
  - Linux: One-time setup of `v4l2loopback`.
- **Mic** (proven by M2)
  - Windows: Through the free VB-CABLE, which the person installs.
  - macOS: Our own audio plug-in, installed with a password.
  - Linux: Built in with PipeWire or PulseAudio.
- **Gamepad** (proven by G1)
  - Windows: ViGEmBus 1.22.0, free, signed, no longer updated.
  - macOS: No system support: keys and mouse mapping only.
  - Linux: Built in after the one-time setup.
- **PC sound on phone** (proven by A3)
  - Windows: Built in.
  - macOS: macOS 13 or later, needs Screen Recording permission.
  - Linux: Built in.
- **Second screen** (proven by D1)
  - Windows: Virtual-Display-Driver, free and signed.
  - macOS: Private Apple interface: may stop working after an update.
  - Linux: Depends on the desktop.

### Phones

- **Camera**
  - Android: Works with the screen off or another app open, with a notification.
  - iPhone and iPad: Only while yfph is open.
- **Mic**
  - Android: Works in the background, with a notification.
  - iPhone and iPad: Works in the background.
- **No-install Bluetooth mode**
  - Android: Android 9 or later. Some makers switch it off.
  - iPhone and iPad: Not possible.
- **Being controlled by the computer**
  - Android: With Accessibility permission.
  - iPhone and iPad: Not possible.
- **Install**
  - Android: APK.
  - iPhone and iPad: Unsigned IPA through the person's own sideloading tool. With a free Apple ID it needs renewing every 7 days.

**Windows mic:** an open-source signed driver exists, but people with Secure Boot report Windows
refusing it (error 52). M2 tests it. If it loads with Secure Boot on, use it in place of VB-CABLE.
VB-CABLE belongs to VB-Audio: link to its page, never bundle it.

---

## Screens

Pictures: `prototype/screens/<Name>.png`. The words and layout there are part of this spec, and
every control in them works. All of it ships together in one release.

### Phone

**Main (welcome).** Shown until the first device is paired. "Connect a computer" opens Pair. "Look
around first" opens Home with nothing connected; tapping a role there opens Pair.

**Pair.** Three tabs: Scan, USB cable, Type code.
- Scan: camera view that reads the computer's QR. A QR that is not ours says "That code isn't from
  yfph". An expired one says "That code is old. Make a new one on your computer."
- Type code: six digits. The device to pair with is chosen under "Found nearby"; if only one is
  found it is chosen already. After three wrong tries the computer shows a new code.
- USB cable: a picture of what to do for this phone and computer, and "Waiting for the cable" until the
  link comes over it.
- Found nearby lists computers on the network that show their pairing page. Tapping one opens Type
  code for it. If none is found in 6 seconds: "Nothing found. Check that both are on the same
  Wi-Fi", with a link to help.
- If camera permission is refused, Type code opens by itself.

**Home.** Top: wordmark and the connected computer, which opens Devices. Preset tiles. The role
grid is as pictured. A role that is on shows its state ("1080p to Zoom") and the
moving tide. "Stop all" appears only when something is on. Not connected: the grid is dimmed, with
one line about why and a Reconnect button.

**Roles.** Every role in groups with a search field. Roles this phone cannot do are listed with the
reason.

**Presets.** Built in: Meeting (webcam, mic, mute), Gaming (gamepad, voice chat, soundboard),
Streaming (two cameras, deck, sound mixer), Presenting (slides, laser, timer), Drawing (tablet with undo
keys), Couch (touchpad, PC sound, volume), Class (document camera, whiteboard) and Nap time (watch, cry
alert, lullaby). Long press: edit, copy, delete, reset.

**PresetEdit.** Name, the roles with their settings, order by dragging. "Start it when":
an app opens, this phone joins a Wi-Fi network, or an NFC tag is tapped (Android).

**Meeting (preset running).** Big mute button, camera view, flip, blur, raise hand, leave call. Raise
hand and Leave send the shortcut of the call app in front, from `shortcuts.json`. If the app in front
is unknown, those two buttons are hidden.

**Camera.**
- Lens: front, back, and every back lens as zoom steps. Pinch to zoom.
- Tap the picture to focus there; long press to lock focus and exposure.
- Quality 720p, 1080p or 4K, 30 or 60 fps, only what the phone supports. Torch.
- Brightness, warmth, mirror, rotate. The picture turns with the phone.
- "Following you" (face framing) is a digital crop that keeps the face centred.
- After 60 seconds without touch the screen goes nearly black to stay cool; a tap wakes it.
- "On in Zoom" names the app that reads the virtual camera, when the system tells us.
- Focus is automatic until the slider is moved. On phones that do not let an app set focus by hand, show
  Auto and Locked chips in its place.

**CameraLook.** Background: my room, blur (three strengths), built-in pictures, own photo, green
screen (plain green). Filters: none, warm, cool, mono, film. Skin smooth, face light,
follow my face, look at the lens, gesture zoom.

**Mic.** Mute button (the largest thing on the page), level, always on, push to talk, when I speak,
remove noise, remove echo, steady my volume, hear myself, three-band tone. Rows
to the voice changer, the soundboard and a second mic.

**Touchpad.** Move, tap to click, two fingers scroll, two-finger tap right click, tap then drag,
pinch to zoom, three fingers switch apps, four fingers show desktop, left and right buttons. Speed
and natural scrolling in a sheet. Air mouse: point the phone at the screen.
Laser: a red dot on the computer while held. Media keys and volume sit in
a small strip that can be hidden.

**Keyboard.** The phone's own keyboard types into the computer, including other languages and emoji.
Below it: Esc, Tab, Ctrl, Alt, Win or Cmd, Del, arrows and F1 to F12. A modifier taps on, and long
press locks it. Numpad tab. Media tab. Shortcuts tab that follows the app in front, from
`shortcuts.json`. The bar at the top shows what was typed.

**Deck.** Pages of buttons, 4 across upright and 6 sideways. Tap, long press, two-state buttons,
folders, a volume button that slides. "Follow the open app" switches page by itself. Rows to the PC monitor, TV remote and Automations.

**DeckEdit.** Label, icon (searchable, all Phosphor icons) or own picture, colour, the steps when
tapped, the steps on long press, second state. Steps: keys, text, open app, open website, open
file or folder, media, volume, play sound, wait, window (snap left, right, full), lock, sleep, OBS
(scene, stream, record, mute source), run a script, or anything a plugin adds. A script is off until allowed once per button on
the computer itself.

**Slides.** Next, back, timer, "buzz at 5 minutes left", black screen, white screen. Volume keys go
next and back. Slide number and notes from PowerPoint and Keynote. Laser, spotlight, magnify and
draw on the slide.

**Devices.** Computers with state, phones and tablets of the same computer, make this one active,
rename, ring, test, "Remove a lost device" (removes trust on both sides at once if the other side is
reachable, otherwise next time it appears).

**Settings.** As pictured. Export and import presets, deck and settings as one `.yfph` file. "Help and
fixes" is a list of problems with the exact fix for the connected system.

### Computer

**PCPair.** QR and six-digit code, both renewed every 5 minutes. A person without the app who scans it
with a normal camera lands on the download page. Shown at first start and from "Add a device".

**PCHome.** Each phone with its picture, link quality, battery, active roles and "Give it a job".
"In use right now" names the apps using the camera and mic when known. Presets run on the chosen
phone. "Stop all".

**PCCameras.** Live picture, the settings of Camera and CameraLook, "Test" which opens the picture in
a window as other apps see it, and the state of the virtual camera with a fix button. Several
cameras, picture in picture, cut to whoever talks, teleprompter.

**PCSound.** Mic level, mute, noise, echo, steady volume, tone, and the state of the virtual mic with
a fix button. Mixer, soundboard and voice changer.

**PCDeck.** The same deck with drag and drop, folders by dropping one button on another, and the
steps on the side. "Show this page when [app] opens".

**PCInput.** Global hotkeys for mute, camera, next camera, ring, stop all. Touchpad speed and
scrolling. Connected gamepads. One keyboard for all your devices. Unlock this PC from my phone, after a
fingerprint, only on systems with a safe way to do it; hidden on the others.

**Tray.** Mic and camera state, mute, presets, volume, phones, stop all, open, quit. The icon changes
while something is live. Closing the window keeps yfph in the tray; the first time, say so.

**Setup helper.** Each thing that needs setup shows: what it is, why, one button that does it, and a
test that proves it worked. Every setup has an "undo".

### Camera screens

**Multicam.** Every phone camera and the PC screen as tiles with name and battery. Tap a tile and it is what
the call sees. Picture in picture puts a small one in a corner, moved by dragging. "Cut to whoever talks"
follows the loudest mic. Cuts can fade.

**Prompter.** Your script over the camera, next to the lens so your eyes stay right. Type, paste or open a
text file. Speed, text size, "Scroll with my voice" (it waits when you stop talking), mirror for glass rigs,
time left.

**Scan.** Four tabs. Live desk: your desk straightened, as the webcam. Page: finds the edges, flattens and
cleans it, "Keep scanning" makes one PDF. Text: copies printed or handwritten text to the PC. Code: a QR or
barcode is typed where the PC's cursor is, with its meaning shown first ("Wi-Fi Home 5G").

**Avatar.** Fox, Robot, "Just me", or your own VRM model. Face, hands and whole body can be switched on
separately. Send as webcam, as tracking data for VTuber apps, or both.

**Watch.** Pet, Baby and Home. Live picture with night view, talk, lullaby, light. Alerts for movement (only
inside the area you draw), crying or barking, and low battery. "Last night" lists the clips saved on the PC.

**Shoot.** Time-lapse: every how long, for how long, and how long the film will be. Stop motion: a ghost of the
last picture, speed, frame count. Remote: shutter from the computer, a countdown, or a raised hand.

### Voice and sound screens

**Voice.** Me, Deep, High, Robot, Radio, Monster, Cave, Helium, Phone, Alien, Tune, Old film. Pitch, size,
echo, grit. "Hear it first" before anyone else does. "Save as mine". It works on yfph Mic, so in every game,
call and recording. The page says that it cannot copy a real person's voice.

**Soundboard.** Pages Stream, Meme, Music, Mine. Tap plays, tap again stops, long press edits. Volume in the
call and for me. "Lower my mic while a clip plays". Stop all sounds. Keys on the computer play clips too.

**Dictate.** Type on PC: words appear at the PC's cursor, and it says in which app. Captions: over any call or
video on the PC. Translate: shows and can speak it. Spoken commands: "New line", "Delete that", "Open
Chrome", "Mute me". Everything stays on your devices.

**Sound.** PC to phone, with "PC stays silent". Speakers: several phones play as left, right and back, and line
up by listening to each other. Phone to PC (Android). A mixer with a volume for every app, which speaker to
use, mute the PC's own mic, and what is playing with its controls.

### Mouse, keyboard and pen screens

**Jog.** A big wheel for video editors. Frame, second and shuttle. It ticks as it turns. Mark in, cut, play,
ripple, undo, zoom, gain, export: the keys of the editor in front.

**Bluetooth (Android).** The phone becomes a normal Bluetooth keyboard and mouse, so nothing is installed on the
other side: computers, TVs, tablets. Shows what works this way and what needs yfph on the computer. Says at once
if this phone's maker switched it off.

**Draw.** Pen pad: draws in the app that is open on the PC. Whiteboard: a page of its own, shown on the PC and
saved as a picture or PDF. Signature: lands in the document at the cursor. Pressure curve, ignore my palm, pen
tilt, pointer before touching, and where it draws: main monitor, whole screen or one window. Keys at the side.

### Gaming and music screens

**Gamepad.** Two sticks, triggers, bumpers, pad, four buttons, start and select, for either thumb. Tilt to aim,
vibration, chat mic. The game sees an Xbox-style controller on Windows and Linux. On a Mac it sends keys and
mouse, and says so.

**Wheel.** Tilt to steer, with the angle shown. Pedals that take half presses, handbrake, gears, horn, camera.

**Layouts.** Gamepad, Wheel, Flight stick, Arcade stick, Dance pad, One hand, Second screen (map and inventory),
Stream the game. Tilt speed, vibration, stick size. Move and resize every button. Share a layout by QR.

**Stream.** The PC's game on the phone, with the gamepad on top and its sound.

**Party.** Friends scan and play from their browser, up to 8. Everyone gets a gamepad, two buttons, a buzzer or a
drawing pad. "Buzzer locks after first press".

**Pads.** Sixteen pads, piano, and DJ decks with crossfade, cue, sync, loop, filter and reverb. MIDI to any music
app. Snap to scale, tempo, record as MIDI.

### Screen screens

**Screens.** Extend, mirror, or just one app. Drag the screens to match the desk. Touch as mouse, pen pressure,
turn with the phone, sharpness, smoothness.

**Extended.** The phone is a monitor. Nothing else is on it except a small pill to leave, which hides itself.

**Remote.** The PC's screen on the phone: touch it directly, or use the strip as a touchpad. Volume, sleep, lock,
sound, keyboard, deck. Pinch to zoom.

**Wall.** Video wall: one picture over many devices; one photo of them all lines them up. Frame: photos from the
PC. Clock: time, weather only if the PC already shows it, next event, PC temperature. Light: warmth and
brightness. "One to many" shows a screen to a class.

### Control screens

**Stats.** Processor, graphics, memory, heat, network, disk, what uses the most, how long the PC is on. "Tell me
above 85°". Lock, sleep, wake, restart, shut down now or in a while. "Lock when I walk away", "Wake when I get
home".

**TV.** TV, streaming stick or projector on the network: arrows, OK, back, home, volume, apps. "Put my phone on the
TV" sends photos, videos or the whole screen.

**Access.** Move with the head, click with a raised brow. Look to scroll. Voice control. Switch control with one or
two big buttons. Speed, hold to click, ignore shaky taps, big buttons, one-handed layouts, bigger text.

**Auto.** "When this happens, do that", in plain sentences. Triggers: an app opens, a game starts, I walk away, I tap
a tag, the time, the battery. Plugins are listed under them, with what each may use.

### More computer pages

**PCScreens.** All screens drawn to scale, drag to arrange, settings for each, "Keep chat here always", "Sleep with
the PC", video wall, share to a class (30 browsers, view only), send to a TV.

**PCPhone (Android).** The phone's screen in a window: click, type, screenshot, record, ring. Notifications with
reply. Calls answered with the PC's speakers and mic. Messages. Files are not dragged onto it: that is not
yfph's job.

**PCAuto.** The automation editor: when, only if, do, then. "Run now". Plugins. The command line, with examples to
copy: `yfph start webcam`, `yfph preset "Meeting"`, `yfph mute --toggle`.

## Never

An account, a subscription, ads, tracking, copying a real person's voice, hiding that a camera or mic
is on, or a "pro" version.
