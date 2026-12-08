#!/usr/bin/env bash
# Downloads the figures the level puts in it, from the Khronos Group's glTF-Sample-Assets, into this folder, where `main.som` finds them and plays their animations:
#   CesiumMan.glb  a skinned walking figure (Cesium; CC BY 4.0), and
#   BrainStem.glb  a skinned robot with 59 materials and 18 joints (Keith Hunter, Pixar-style rig by Cesium; CC BY 4.0).
# Each one's README, with its licence, is in the repository, under Models/. It skips a file that is already there.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
for name in CesiumMan BrainStem; do
    if [ -f "$here/$name.glb" ]; then
        echo "already there: $here/$name.glb"
    else
        curl -fsSL -o "$here/$name.glb" "https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models/$name/glTF-Binary/$name.glb"
        echo "ready: $here/$name.glb"
    fi
done
