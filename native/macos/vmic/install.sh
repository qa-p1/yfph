#!/usr/bin/env bash
set -euo pipefail
SRC="${1:-build/yfph.driver}"
DEST="/Library/Audio/Plug-Ins/HAL/yfph.driver"
if [ ! -d "$SRC" ]; then
  echo "Driver bundle not found at $SRC" >&2
  exit 1
fi
sudo rm -rf "$DEST"
sudo cp -R "$SRC" "$DEST"
sudo chown -R root:wheel "$DEST"
sudo launchctl kickstart -kp system/com.apple.audio.coreaudiod
echo "Installed yfph.driver and restarted coreaudiod (no reboot needed)."
