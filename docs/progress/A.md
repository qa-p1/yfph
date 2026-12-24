# Group A: Sound

What was built in this part, and what the next person must know.

## A1: Voice changer
- **Files:** `rust/engine/src/media/voicefx.rs`, `assets/voices.json`, `lib/phone/voice/voice_screen.dart`
- **Summary:** Implemented pure-Rust WSOLA phase-locked pitch shifter (`-12..+12` semitones, 16 ms added latency), independent formant size scaling, echo, soft-clip grit, ring modulation, band-pass filter, note snap, 5 ms click-free voice switching, byte-identical `"Me"` bypass, 12 built-in voices in `assets/voices.json`, and `VoiceScreen` (`Voice-dark.png`) with `YfTide`, live `YfMeter`, 12 voice tiles, sliders, 4s preview, and up to 30 custom saved voices.
- **Tests:** `rust/engine/tests/audio_video.rs` (`a1_voice_changer_pitch_bypass_smooth_switch_and_latency`) verified `200 Hz -> 400 Hz` within 1%, `"Me"` byte-identical, switch jump `< 0.1`, latency `< 30 ms`. `test/phone/sound_video_test.dart` rendered `Voice-dark.png` and verified 320px/1.6x layout.

## A2: Soundboard
- **Files:** `rust/engine/src/media/clips.rs`, `assets/sounds/` + `SOURCES.md`, `lib/phone/soundboard/soundboard_screen.dart`
- **Summary:** Implemented `Clips` WAV decoder/mixer with independent `call` and `me` volumes, 12 dB voice ducking, 8 simultaneous clips clamped `<= 0.98`, 30 ms fade-out on `stop_all()`, plain `AppFailure` error on corrupt/unreadable files, 11 original synthesized CC0/MIT WAV clips, and `SoundboardScreen` (`Soundboard-dark.png`).
- **Tests:** `rust/engine/tests/audio_video.rs` (`a2_soundboard_dual_mix_ducking_eight_clips_fade_and_bad_file`) + `test/phone/sound_video_test.dart`.

## A3: PC sound on phone & phone sound on PC
- **Files:** `rust/engine/src/media/loopback/{mod,windows,macos,linux}.rs`, `lib/media/sound_player.dart`, `lib/phone/sound/sound_screen.dart`
- **Summary:** Implemented cross-OS `Loopback` + crash-safe `SpeakerMuteGuard` persisting `speaker_restore.json` so a killed engine restores prior speaker volume on restart, stereo L/R preservation, `SoundPlayer.needsHeadphonesWarning` echo warning when mic + speaker are active without headphones, and `SoundScreen` (`Sound-light.png`, `Sound-dark.png`) hiding `Phone to PC` on iOS.
- **Tests:** `rust/engine/tests/audio_video.rs` (`a3_loopback_preserves_stereo_and_recovers_muted_speakers_after_crash`) + `test/phone/sound_video_test.dart`.

## A4: Mixer
- **Files:** `rust/engine/src/apps/mixer/{mod,windows,linux}.rs`, `lib/desk/sound/pc_sound_screen.dart`
- **Summary:** Implemented `Mixer` with PulseAudio/PipeWire `pactl` sink-input parser, Windows session adapter, macOS main-only honest notice, 20 Hz `MixerRateLimiter`, and `mix_guest_mic` dual-phone mic summing.
- **Tests:** `rust/engine/tests/audio_video.rs` (`a4_mixer_tracks_streams_rate_limits_and_mixes_guest_mic`).
