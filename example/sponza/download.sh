#!/usr/bin/env bash
# Downloads the scenes `main.som` shows, from Morgan McGuire's Computer Graphics Archive,
# https://casual-effects.com/data, into `model/` beside this script:
#   - Crytek Sponza (Frank Meinl, Crytek; CC BY 3.0): `model/sponza.obj`, its materials, their
#     textures (in `model/textures`, where the materials name them) and its copyright note;
#   - Sibenik Cathedral (Marko Dabrovic): `model/sibenik/`, the same.
# Each once: it does nothing for a scene that's all there. Give a name, `sponza` or `sibenik`,
# for just that one.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
model="$here/model"
archive=https://casual-effects.com/g3d/data10
wanted="${1:-all}"

if [ "$wanted" = all ] || [ "$wanted" = sponza ]; then
    if [ -f "$model/sponza.obj" ] && [ -f "$model/sponza.mtl" ] && ls "$model"/textures/*.png > /dev/null 2>&1; then
        echo "already there: $model/sponza.obj, $model/sponza.mtl, $model/textures"
    else
        zip="$(mktemp -d)/sponza.zip"
        echo "downloading Crytek Sponza (80 MB, mostly textures; the archive is slow)…"
        curl -fL --progress-bar -o "$zip" "$archive/common/model/crytek_sponza/sponza.zip"
        mkdir -p "$model/textures"
        unzip -o -j "$zip" '*.obj' '*.mtl' '*copyright*' -d "$model" > /dev/null
        unzip -o -j "$zip" '*.png' -d "$model/textures" > /dev/null
        rm -f "$zip"
        echo "ready: $model/sponza.obj, $model/sponza.mtl, $model/textures"
    fi
fi

if [ "$wanted" = all ] || [ "$wanted" = sibenik ]; then
    if [ -f "$model/sibenik/sibenik.obj" ] && [ -f "$model/sibenik/sibenik.mtl" ] && ls "$model"/sibenik/*.png > /dev/null 2>&1; then
        echo "already there: $model/sibenik"
    else
        zip="$(mktemp -d)/sibenik.zip"
        echo "downloading Sibenik Cathedral (2 MB)…"
        curl -fL --progress-bar -o "$zip" "$archive/research/model/sibenik/sibenik.zip"
        mkdir -p "$model/sibenik"
        unzip -o -j "$zip" -d "$model/sibenik" > /dev/null
        rm -f "$zip"
        echo "ready: $model/sibenik"
    fi
fi

case "$wanted" in
    all|sponza|sibenik) ;;
    *) echo "no scene called $wanted: sponza or sibenik" >&2; exit 1 ;;
esac
