#!/usr/bin/env bash
# What building yfph on Ubuntu needs. With `test` also what its tests do.
set -euo pipefail
# A mirror that hangs must not hold a build for an hour.
again() { for _ in 1 2 3; do sudo timeout -k 10 300 "$@" && return; sleep 5; done; return 1; }
again apt-get update -q
again apt-get install -y -q libgtk-3-dev libasound2-dev libpulse-dev libudev-dev libclang-dev clang libxtst-dev libxkbcommon-dev \
  libpipewire-0.3-dev libspa-0.2-dev libv4l-dev libsecret-1-dev libayatana-appindicator3-dev ninja-build cmake pkg-config liblzma-dev
if [ "${1:-}" = test ]; then again apt-get install -y -q xvfb xdotool xclip pulseaudio; fi
