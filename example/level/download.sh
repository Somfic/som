#!/usr/bin/env bash
# Downloads the figures the level puts in it, from the Khronos Group's glTF-Sample-Assets, into this folder, where `main.som` finds them and plays their animations:
#   CesiumMan.glb  a skinned walking figure (Cesium; CC BY 4.0), and
#   BrainStem.glb  a skinned robot with 59 materials and 18 joints (Keith Hunter, Pixar-style rig by Cesium; CC BY 4.0), and
#   RiggedFigure.glb  a simple skinned humanoid (Cesium; CC BY 4.0), which the ragdoll tests use.
# Each one's README, with its licence, is in the repository, under Models/. It also gets ManBaseRigged.glb, Grab3D's rigged base mesh of a man (CC0), which the level puts in. It skips a file that is already there.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
for name in CesiumMan BrainStem RiggedFigure; do
    if [ -f "$here/$name.glb" ]; then
        echo "already there: $here/$name.glb"
    else
        curl -fsSL -o "$here/$name.glb" "https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models/$name/glTF-Binary/$name.glb"
        echo "ready: $here/$name.glb"
    fi
done
if [ -f "$here/ManBaseRigged.glb" ]; then
    echo "already there: $here/ManBaseRigged.glb"
else
    curl -fsSL -o "$here/ManBaseRigged.glb" "https://grab3d.com/dl/man-base-character-rigged/man-base-character-rigged.glb"
    echo "ready: $here/ManBaseRigged.glb"
fi
