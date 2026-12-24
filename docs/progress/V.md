# Group V: More cameras

What was built in this part, and what the next person must know.

## V1: Several cameras
- **Files:** `rust/engine/src/media/director.rs`, `lib/phone/multicam/multicam_screen.dart`, `lib/desk/cameras/pc_cameras_screen.dart`
- **Summary:** Implemented `Director` multi-camera switcher with fixed output dimensions, 300 ms cross-fade, corner PiP compositing, automatic fallback when the active source vanishes, and voice-driven auto-cut (1.2 s lead, 4 s hold, ignores simultaneous speakers). Built `MulticamScreen` (`Multicam-dark.png`).
- **Tests:** `rust/engine/tests/audio_video.rs` (`v1_director_fixed_size_vanishing_source_and_auto_cut_stability`) + `test/phone/sound_video_test.dart`.

## V2: Teleprompter
- **Files:** `lib/core/prompter.dart`, `lib/phone/prompter/prompter_screen.dart`
- **Summary:** Implemented `PrompterScroll` supporting lines/min speed, voice-gated silence stop within 400 ms, duration estimation, glass-rig mirroring, script editing, and `PrompterScreen` (`Prompter-dark.png`).
- **Tests:** `test/phone/sound_video_test.dart` (unit + widget + 320px/1.6x + shot).

## V3: Webcam on Windows 10
- **Files:** `native/windows/vcam10/{CMakeLists.txt,vcam10.def,softcam_filter.cpp}`, `rust/engine/src/vcam/windows10.rs`
- **Summary:** Implemented MIT DirectShow virtual camera filter (64-bit/32-bit buildable) and Windows build number selector (`19045 -> Win10DirectShow`, `22000/26100 -> Win11MediaFoundation`).
- **Tests:** `rust/engine/tests/audio_video.rs` (`v3_windows_build_selector_chooses_directshow_for_win10_and_mf_for_win11`).

## V4: Tracking and avatar
- **Files:** `rust/engine/src/track/mod.rs`, `rust/engine/src/avatar/mod.rs`, `lib/phone/avatar/avatar_screen.dart`
- **Summary:** Implemented `Tracker` producing 52 ARKit-compatible blendshapes (neutral frame `< 0.1`), 4-byte aligned VMC OSC UDP sender (`127.0.0.1:39539`), VRM/GLB header validator rejecting corrupt files with plain errors, and `AvatarScreen` (`Avatar-dark.png`) with Fox/Robot/Just me presets and face/hands/body/output controls.
- **Tests:** `rust/engine/tests/audio_video.rs` (`v4_tracker_neutral_face_vmc_osc_packet_and_corrupt_vrm_rejection`) + `test/phone/sound_video_test.dart`.

## V4 again: Avatar

What was there guessed a face from brightness and drew nothing. Now: `rust/engine/src/avatar/` (`eyes` looks, `rig` makes turns of bones, `vrm` reads files,
`stage` draws them, `toon` draws the fox and the robot, `vmc` sends data), `features/avatar.rs`, `lib/phone/avatar/`, `lib/media/avatar_sender.dart`.

Tested: a photo of a person over a real connection becomes the fox in the camera of other apps and on the phone, and its smile arrives as VMC; a body with its
arms out is the T-pose; a raised hand shows its palm; every way to cut off a file gives a sentence. Looked at: three avatars of other people (VRM 0.51 and
1.0) and photos of a face, hands and a yoga pose. Not tried: a real phone, VSeeFace, Warudo.

Multi-camera, the computer's window, the tray and the deck now count the desk camera and the avatar as webcams.
