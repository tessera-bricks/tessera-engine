#!/bin/bash
# Renders scenes with the desktop app: tools/render.sh [theme ...]   (all themes with a scene.json if none)
# Output: scenes/_shots/<theme>.png (git-ignored). Env: MODEL (default LDraw's car.ldr), LDRAW, SIZE, YAW, PITCH, ZOOM.
set -e
cd "$(dirname "$0")/.."
LDRAW=${LDRAW:-"$HOME/Library/Application Support/Tessera/ldraw"}
MODEL=${MODEL:-$LDRAW/models/car.ldr}
SIZE=${SIZE:-960x600}
mkdir -p _shots
themes=("$@")
if [ ${#themes[@]} -eq 0 ]; then
  for f in */scene.json; do themes+=("${f%/scene.json}"); done
fi
( cd ../../tessera-studio && cargo build -q -p tessera-studio )
BIN=../../tessera-studio/target/debug/tessera-studio
for t in "${themes[@]}"; do
  # A scene can set its own camera (an interior needs the camera inside): <theme>/camera.env = e.g. "ZOOM=1.6 PITCH=12"
  unset ZOOM_T YAW_T PITCH_T; [ -f "$t/camera.env" ] && source "$t/camera.env"
  $BIN shot "$MODEL" "_shots/$t.png" --ldraw "$LDRAW" --size "$SIZE" --yaw "${YAW:-${YAW_T:--35}}" --pitch "${PITCH:-${PITCH_T:-12}}" --zoom "${ZOOM:-${ZOOM_T:-2.4}}" --stage "$t" 2>&1 | grep -v FakeAssoc || true
  echo "$t -> _shots/$t.png"
done
