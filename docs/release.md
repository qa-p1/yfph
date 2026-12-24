**Your phone is the hardware your computer is missing.** Turn it into the webcam, microphone, touchpad, keyboard, controller, control deck or second screen of your computer, several at once. Free, private, no account.

## What it does

- **Webcam:** your phone's camera in Zoom, Discord, OBS and every other app, with looks, blur, new backgrounds, a teleprompter and several phones as cameras.
- **Microphone:** without the noise around you, with voices and a soundboard.
- **Touchpad and keyboard**, a **control deck** with your own buttons, **slides** with a laser, **jog wheel**, **TV remote**.
- **Controller**, steering wheel and your own layouts. Friends join a **party** with their browser.
- **Second screen**, the computer's screen on the phone, a **pen tablet**, a video wall.
- **Sound of the computer on your phone**, also on several phones at the same moment.
- **Dictate, captions and translate**, worked out on your own computer.
- **Watch** for a pet, a baby or your home, a **document camera**, time-lapse, **avatars**, music pads, automations and plugins.

Nobody counts what you do. Phone and computer talk to each other directly and encrypted, over your own network or a cable. yfph goes to the internet only when you start a download: speech and translation models from Hugging Face, and on Windows the free drivers that some features need, from the pages of their makers. It also talks to a TV, lamp or OBS in your own network when you add one, and to what a plugin of yours names.

## Install it

Put yfph on your computer and on your phone. The computer shows a code, and the phone scans it. That is all.

- **Android 7 or later:** `yfph-android-arm64.apk`. Open it and allow your browser to install apps. If it does not fit your phone, take `yfph-android-universal.apk`.
- **iPhone, iPad, iOS 15 or later:** `altstore.json` or `yfph-ios-unsigned.ipa`. See below.
- **Windows 11, or Windows 10 with its last update (22H2):** `yfph-windows-setup.exe`. Windows does not know yfph and warns. Press More info, then Run anyway. It asks once more for the camera and the firewall. Without installing: `yfph-windows-x64.zip`.
- **macOS 13 or later:** `yfph-macos.dmg`. Drag yfph into Applications and open it. macOS refuses the first time: System Settings, Privacy and Security, Open Anyway.
- **Debian 12, Ubuntu 22.04, Mint 21, or later:** `yfph-linux-amd64.deb`. Install it with `sudo apt install ./yfph-linux-amd64.deb`.
- **Other Linux as new as those:** `yfph-linux-x86_64.AppImage`. Allow it to run and open it. To unpack yourself: `yfph-linux-x64.tar.gz`.

The apps for Windows and Linux are for 64-bit Intel and AMD processors.

**iPhone and iPad.** Apple lets an app from outside its store in only with your own Apple ID; a free one is enough. In AltStore or SideStore add this source: `https://github.com/qa-p1/yfph/releases/latest/download/altstore.json`. Or open the `.ipa` with Sideloadly. With a free Apple ID it has to be renewed every 7 days.

**What some features need once.** yfph shows each under Settings with a button:

- **Windows**
  - Camera: Comes with the installer.
  - Microphone: The free [VB-CABLE](https://vb-audio.com/Cable/).
  - Touchpad and keyboard: Nothing.
  - Controller: The free [ViGEmBus](https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0).
  - Extra screen: The free Virtual Display Driver.
- **macOS**
  - Camera: The free [OBS Studio](https://obsproject.com/download), whose camera yfph uses.
  - Microphone: Your password, for yfph Mic.
  - Touchpad and keyboard: Allow yfph under Accessibility.
  - Controller: It plays as keys and mouse.
  - Extra screen: Allow Screen Recording.
- **Linux**
  - Camera: Your password, for `v4l2loopback`.
  - Microphone: Nothing.
  - Touchpad and keyboard: Your password.
  - Controller: The same as touchpad.
  - Extra screen: Depends on your desktop.

**Is it the right file?** `SHA256SUMS.txt` has the checksum of each one: `sha256sum -c SHA256SUMS.txt --ignore-missing`.

## Not tried on a real device

yfph is built and tested by machines. These things were written with care, but nobody has done them with the real devices in hand yet. The steps for each are in [docs/device-tests.md](https://github.com/qa-p1/yfph/blob/{tag}/docs/device-tests.md).

<!-- open tests -->
