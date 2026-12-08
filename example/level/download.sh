#!/usr/bin/env bash
# Downloads CesiumMan, a skinned walking figure (Cesium; CC BY 4.0, see its README in the glTF-Sample-Assets repository), from the Khronos Group's glTF-Sample-Assets, into
# this folder as `CesiumMan.glb`, which `main.som` puts in the level and plays the walk of. It does nothing if it's there.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
if [ -f "$here/CesiumMan.glb" ]; then
    echo "already there: $here/CesiumMan.glb"
else
    curl -fsSL -o "$here/CesiumMan.glb" "https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models/CesiumMan/glTF-Binary/CesiumMan.glb"
    echo "ready: $here/CesiumMan.glb"
fi
