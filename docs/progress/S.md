# Progress: Group S (core screens)

## S1: Shared parts
- Implemented `lib/ui/{roles,mute_button,role_card,preset_tile,device_card,qr_card,key_row,deck_grid,failure_card,ask_sheet,parts}.dart`.
- Exported `failure.dart` from `lib/core/models.dart` so `lib/ui/` stays strictly within its import boundary (`lib/core/models.dart` only).
- Verified `test/ui/parts_test.dart` (320px/1.6x text scale, >=44px tap targets, all states, light & dark shots `build/shots/ui-parts-{light,dark}.png` visually inspected).

## S2: Main and Pair
- Implemented `lib/phone/main/main_screen.dart` and `lib/phone/pair/pair_screen.dart` (camera permission notice + Scan / USB cable / Type code segmented tabs, 6-digit auto-submit with paste support, `Nothing found` timeout, `wrong_code` / `not_ours` `FailureCard`, tide-filled success transition).
- Verified `test/phone/main_pair_test.dart` (320px/1.6x, shots `Main-{light,dark}.png` and `Pair-dark.png` visually compared against `prototype/screens/`).

## S3: Home, Roles, Devices
- Implemented `lib/phone/home/home_screen.dart`, `lib/phone/roles/roles_screen.dart` (search aliases across `lib/ui/roles.dart`, Android-only note on iOS), and `lib/phone/devices/devices_screen.dart` (computers, phones/tablets, ring test, remove lost device).
- Verified `test/phone/home_roles_devices_test.dart` (320px/1.6x, empty/disconnected states, shots `Home`, `Roles`, `Devices` visually compared against `prototype/screens/`).
