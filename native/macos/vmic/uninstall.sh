#!/usr/bin/env bash
set -euo pipefail
DEST="/Library/Audio/Plug-Ins/HAL/yfph.driver"
sudo rm -rf "$DEST"
sudo launchctl kickstart -kp system/com.apple.audio.coreaudiod
echo "Removed yfph.driver and restarted coreaudiod."
