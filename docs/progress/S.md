# Progress: Group S (core screens)

What was built in this part, and what the next person must know.

## S1: Shared parts
- Implemented `lib/ui/{roles,mute_button,role_card,preset_tile,device_card,qr_card,key_row,deck_grid,failure_card,ask_sheet,parts}.dart`.
- Verified `test/ui/parts_test.dart` (320px/1.6x, >=44px tap targets, light & dark shots inspected).

## S2: Main and Pair
- Implemented `lib/phone/main/main_screen.dart` and `lib/phone/pair/pair_screen.dart`.
- Verified `test/phone/main_pair_test.dart` and inspected `Main` & `Pair` shots.

## S3: Home, Roles, Devices
- Implemented `lib/phone/home/home_screen.dart`, `lib/phone/roles/roles_screen.dart`, and `lib/phone/devices/devices_screen.dart`.
- Verified `test/phone/home_roles_devices_test.dart` and inspected `Home`, `Roles`, and `Devices` shots.

## S4: Camera and CameraLook
- Implemented `lib/phone/camera/{camera_screen,camera_look_screen}.dart` (full-bleed viewfinder, zoom pills, focus/brightness/warmth sliders, 60s screen dim, backgrounds, filters, skin smooth, face light, face-follow & tracking toggles).
- Verified `test/phone/camera_test.dart` (320px/1.6x, failure state, dark shots `Camera-dark.png` & `CameraLook-dark.png` visually matched).

## S5: Mic
- Implemented `lib/phone/mic/mic_screen.dart` (high-contrast `MuteButton`, live level meter, Always on / Push to talk / When I speak, noise/echo/steady/monitor toggles, 3-band Tone sliders, Voice changer / Soundboard / guest mic links).
- Verified `test/phone/mic_test.dart` (320px/1.6x, failure state, dark shot `Mic-dark.png` visually matched).

## S6: Touchpad and Keyboard
- Implemented `lib/phone/touchpad/touchpad_screen.dart` (C3 `Gestures` integration, Air mouse / Laser modes, scroll rail, Left/Middle/Right buttons, settings sheet, landscape tablet side-by-side layout) and `lib/phone/keyboard/keyboard_screen.dart` (C2 `TypeSync` diffing, app shortcut grid, 400ms/25Hz key repeat, numpad, media controls).
- Verified `test/phone/touchpad_keyboard_test.dart` (320px/1.6x, dark shots `Touchpad-dark.png` & `Keyboard-dark.png` visually matched).

## S8: Slides
- Implemented `lib/phone/slides/slides_screen.dart` (dominant Next button, persistent `SlidesTimerState`, volume key bindings, Laser/Spotlight/Magnify/Draw modes, Black/White screen toggles, buzz reminder).
- Verified `test/phone/slides_test.dart` (320px/1.6x, dark shot `Slides-dark.png` visually matched).

## S9: Presets, PresetEdit, Meeting
- Implemented `lib/phone/presets/{presets_screen,preset_edit_screen,meeting_screen}.dart` (one-thumb Meeting view hiding Raise hand & Leave call when call app is unknown, growing `MuteButton`; PresetEdit with swatches, role toggles, triggers).
- Verified `test/phone/presets_test.dart` (320px/1.6x, shots `Presets`, `PresetEdit`, `Meeting-dark` visually matched).

## S10: Settings, .yfph backup zip, and help sheet
- Implemented `assets/help.json`, `lib/core/backup.dart` (pure-Dart standard ZIP `.yfph` excluding `identity.key`/`trust.json`), `lib/phone/settings/settings_screen.dart`.
- Verified `test/phone/settings_test.dart` (round-trip backup exclusion, 320px/1.6x, light/dark `Settings` shots visually matched).

## S11: PCPair and Tray
- Implemented `lib/desk/pair/pc_pair_screen.dart` (`PCPair` with scannable QR, 6-digit code, USB/Wi-Fi readiness, incoming approval banner) and `lib/desk/tray/tray_controller.dart` (`TrayController` + `TrayPopup` with live role indicators, mute, Stop all, Quit).
- Verified in `test/desk/desk_core_test.dart` and visually matched `PCPair` and `Tray` shots.

## S12: PCHome, PCCameras and PCSound
- Added `lib/ui/inline_button.dart` (shrink-wrapping 44px button safe in unbounded rows/trailing/actions).
- Implemented `lib/desk/home/pc_home_screen.dart`, `lib/desk/cameras/pc_cameras_screen.dart`, and `lib/desk/sound/pc_sound_screen.dart` with setup status cards, live previews, audio routing, and `Stop all`.
- Verified in `test/desk/desk_core_test.dart` and visually matched `PCHome`, `PCCameras`, `PCSound` shots.

## S13: PCDeck, PCInput and PCSettings
- Implemented `lib/desk/deck/pc_deck_screen.dart`, `lib/desk/input/pc_input_screen.dart`, and `lib/desk/settings/pc_settings_screen.dart`, wired into `lib/app/router.dart` inside `YfShell` at >=860px.
- Verified in `test/desk/desk_core_test.dart` and `test/app/router_test.dart` (all routes 320×568..1280×800), visually matched `PCDeck`, `PCInput`, `PCSettings` shots.

