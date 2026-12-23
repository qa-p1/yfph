#!/usr/bin/env bash
# What building yfph on Ubuntu needs. With `test` also what its tests do.
set -euo pipefail
# A mirror that hangs must not hold a build for an hour.
again() { for _ in 1 2 3; do sudo timeout -k 10 300 "$@" && return; sleep 5; done; return 1; }
again apt-get update -q
again apt-get install -y -q libgtk-3-dev libasound2-dev libpulse-dev libudev-dev libclang-dev clang libxtst-dev libxkbcommon-dev \
  libpipewire-0.3-dev libspa-0.2-dev libv4l-dev libsecret-1-dev libayatana-appindicator3-dev ninja-build cmake pkg-config liblzma-dev
if [ "${1:-}" = test ]; then again apt-get install -y -q xvfb xdotool xclip pulseaudio; fi

# Ubuntu 22.04 has PipeWire 0.3.48, whose headers are too old for the `pipewire` crate. Those of 24.04 are only read: what is linked
# is still the old library, so that the result runs on both.
if [ "$(. /etc/os-release && echo "$VERSION_ID")" = 22.04 ]; then
  at=${RUNNER_TEMP:-/tmp}/pipewire
  mkdir -p "$at/pc"
  while read -r sum file; do
    curl -fsSL --retry 5 -o "$at/$file" "http://archive.ubuntu.com/ubuntu/pool/main/p/pipewire/$file"
    echo "$sum  $at/$file" | sha256sum -c --quiet
    dpkg-deb -x "$at/$file" "$at"
  done <<'FILES'
c0b34ed6a34391a94c0711966dbea9b6b5a98758d88813824c05d6662e0b60c9 libpipewire-0.3-dev_1.0.5-1_amd64.deb
6c99d162e23e13cacf8bc3edc312c60545281078398e52e34dc5ebb4209649dc libspa-0.2-dev_1.0.5-1_amd64.deb
FILES
  for pc in "$at"/usr/lib/x86_64-linux-gnu/pkgconfig/*.pc; do
    sed "s,^includedir=.*,includedir=$at/usr/include," "$pc" > "$at/pc/$(basename "$pc")"
  done
  echo "PKG_CONFIG_PATH=$at/pc" >> "${GITHUB_ENV:-/dev/stdout}"
fi
