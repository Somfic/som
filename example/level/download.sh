#!/usr/bin/env bash
# Downloads the figures the level puts in it, from the Khronos Group's glTF-Sample-Assets, into this folder, where `main.som` finds them and plays their animations:
#   CesiumMan.glb  a skinned walking figure (Cesium; CC BY 4.0), and
#   BrainStem.glb  a skinned robot with 59 materials and 18 joints (Keith Hunter, Pixar-style rig by Cesium; CC BY 4.0), and
#   RiggedFigure.glb  a simple skinned humanoid (Cesium; CC BY 4.0), which the ragdoll tests use.
# Each one's README, with its licence, is in the repository, under Models/. It also gets ManBaseRigged.glb, Grab3D's rigged base mesh of a man (CC0), and GoodKnight.glb, Polygonal Mind's
# Good Knight (100Avatars, avatar 202; CC0, as its own VRM metadata says), a knight with a Mixamo rig that has its fingers, which the level makes the player. A VRM is a glTF binary: it is saved as one.
# It skips a file that is already there.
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
if [ -f "$here/GoodKnight.glb" ]; then
    echo "already there: $here/GoodKnight.glb"
else
    curl -fsSL -o "$here/GoodKnight.glb" "https://arweave.net/GssJhnk0HJsS6u3ZNN6fTk4TEL7g4AbVGoCztUgjAu0"
    echo "ready: $here/GoodKnight.glb"
fi
