#!/usr/bin/env bash
# Downloads Crytek Sponza (Frank Meinl, Crytek; CC BY 3.0) from Morgan McGuire's Computer
# Graphics Archive, https://casual-effects.com/data, into `model/` beside this script: the model,
# its materials, their textures (in `model/textures`, where the materials name them) and its
# copyright note. Once: it does nothing if all of them are there.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
model="$here/model"
if [ -f "$model/sponza.obj" ] && [ -f "$model/sponza.mtl" ] && ls "$model"/textures/*.png > /dev/null 2>&1; then
    echo "already there: $model/sponza.obj, $model/sponza.mtl, $model/textures"
    exit 0
fi
zip="$(mktemp -d)/sponza.zip"
echo "downloading Crytek Sponza (80 MB, mostly textures; the archive is slow)…"
curl -fL --progress-bar -o "$zip" https://casual-effects.com/g3d/data10/common/model/crytek_sponza/sponza.zip
mkdir -p "$model/textures"
unzip -o -j "$zip" '*.obj' '*.mtl' '*copyright*' -d "$model" > /dev/null
unzip -o -j "$zip" '*.png' -d "$model/textures" > /dev/null
rm -f "$zip"
echo "ready: $model/sponza.obj, $model/sponza.mtl, $model/textures"
