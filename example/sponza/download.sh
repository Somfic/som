#!/usr/bin/env bash
# Downloads the scenes `main.som` shows, from Morgan McGuire's Computer Graphics Archive,
# https://casual-effects.com/data, into `model/` beside this script:
#   - Crytek Sponza (Frank Meinl, Crytek; CC BY 3.0): `model/sponza.obj`, its materials, their
#     textures (in `model/textures`, where the materials name them) and its copyright note;
#   - Sibenik Cathedral (Marko Dabrovic): `model/sibenik/`, the same.
#   - Sponza as the Khronos Group's glTF sample asset has it (Crytek's, remade with normal maps, in
#     metres), from the glTF-Sample-Assets repository: `model/khronos/Sponza.gltf`, its buffer and
#     its pictures.
#   - The glTF-Sample-Assets' PBR test models, `model/pbrtest/*.glb`: the Compare* models, which each
#     show one material property by a pair or a row of things differing in it, and ScatterTest.
#   - Three of their models for texture coordinates and vertex colours, `model/uvtest/*.glb`:
#     MultiUVTest (a second set of coordinates), VertexColorTest and TextureCoordinateTest.
#   - Models of things from the same repository, `model/samples/*.glb`: the CommercialRefrigerator, a glass door and bottles, and the CesiumMan, a walking skinned figure.
#     The ScatteringSkull (a solid that scatters light, `KHR_materials_scatter`) is there too, and the MandarinOrange (a rind that lets light through,
#     `KHR_materials_diffuse_transmission`), a glTF with its pictures beside it in `model/samples/MandarinOrange/`.
#   - Bistro-Demo-Tweaked (Godot project; CC BY 4.0), converted to one glTF by `crates/tools/bistro`:
#     `model/bistro/Bistro.gltf`, its buffers and pictures. Only when asked for, as `bistro`.
# Each once: it does nothing for a scene that's all there. Give a name, `sponza`, `sibenik` or
# `khronos`, `pbrtest`, `uvtest` or `samples`, for just that one.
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

if [ "$wanted" = all ] || [ "$wanted" = khronos ]; then
    gltf="$model/khronos/Sponza.gltf"
    base=https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models/Sponza/glTF
    mkdir -p "$model/khronos"
    if [ ! -f "$gltf" ]; then
        echo "downloading Sponza as glTF (50 MB, mostly textures)…"
        curl -fsSL -o "$gltf" "$base/Sponza.gltf"
    fi
    # What the file points at: its buffer and each picture, whichever of them isn't there yet.
    missing=0
    for uri in $(grep -o '"uri": *"[^"]*"' "$gltf" | sed 's/.*: *"\(.*\)"/\1/' | sort -u); do
        if [ ! -f "$model/khronos/$uri" ]; then
            curl -fsSL -o "$model/khronos/$uri" "$base/$uri"
            missing=1
        fi
    done
    if [ "$missing" = 1 ]; then echo "ready: $model/khronos"; else echo "already there: $model/khronos"; fi
fi

if [ "$wanted" = all ] || [ "$wanted" = pbrtest ]; then
    base=https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models
    mkdir -p "$model/pbrtest"
    fetched=0
    for name in CompareAlphaCoverage CompareAmbientOcclusion CompareAnisotropy CompareBaseColor \
        CompareClearcoat CompareDispersion CompareEmissiveStrength CompareIor CompareIridescence \
        CompareMetallic CompareNormal CompareRoughness CompareSheen CompareSpecular \
        CompareTransmission CompareVolume ScatterTest; do
        if [ ! -f "$model/pbrtest/$name.glb" ]; then
            curl -fsSL -o "$model/pbrtest/$name.glb" "$base/$name/glTF-Binary/$name.glb"
            fetched=1
        fi
    done
    if [ "$fetched" = 1 ]; then echo "ready: $model/pbrtest"; else echo "already there: $model/pbrtest"; fi
fi

if [ "$wanted" = all ] || [ "$wanted" = uvtest ]; then
    base=https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models
    mkdir -p "$model/uvtest"
    fetched=0
    for name in MultiUVTest VertexColorTest TextureCoordinateTest; do
        if [ ! -f "$model/uvtest/$name.glb" ]; then
            curl -fsSL -o "$model/uvtest/$name.glb" "$base/$name/glTF-Binary/$name.glb"
            fetched=1
        fi
    done
    if [ "$fetched" = 1 ]; then echo "ready: $model/uvtest"; else echo "already there: $model/uvtest"; fi
fi

if [ "$wanted" = all ] || [ "$wanted" = samples ]; then
    base=https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models
    mkdir -p "$model/samples"
    fetched=0
    for name in CommercialRefrigerator CesiumMan ScatteringSkull; do
        if [ ! -f "$model/samples/$name.glb" ]; then
            curl -fsSL -o "$model/samples/$name.glb" "$base/$name/glTF-Binary/$name.glb"
            fetched=1
        fi
    done
    # The orange is a .gltf with its buffer and pictures in files of their own: the ones it says it has.
    orange="$model/samples/MandarinOrange"
    if [ ! -f "$orange/MandarinOrange.gltf" ]; then
        mkdir -p "$orange"
        curl -fsSL -o "$orange/MandarinOrange.gltf" "$base/MandarinOrange/glTF/MandarinOrange.gltf"
        for uri in $(grep -o '"uri" *: *"[^"]*"' "$orange/MandarinOrange.gltf" | sed 's/.*"\([^"]*\)"$/\1/' | grep -v '^data:'); do
            curl -fsSL -o "$orange/$uri" "$base/MandarinOrange/glTF/$uri"
        done
        fetched=1
    fi
    if [ "$fetched" = 1 ]; then echo "ready: $model/samples"; else echo "already there: $model/samples"; fi
fi

if [ "$wanted" = all ] || [ "$wanted" = lights ]; then
    base=https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models
    mkdir -p "$model/lights"
    fetched=0
    for name in DirectionalLight LightsPunctualLamp; do
        if [ ! -f "$model/lights/$name.glb" ]; then
            curl -fsSL -o "$model/lights/$name.glb" "$base/$name/glTF-Binary/$name.glb"
            fetched=1
        fi
    done
    if [ "$fetched" = 1 ]; then echo "ready: $model/lights"; else echo "already there: $model/lights"; fi
fi


# Not part of `all`: it clones a Godot project of 1 GB and converts it, which wants cargo and
# ImageMagick (`magick`, for the DDS pictures). Pictures are cut to 1024 across (`BISTRO_MAX_TEXTURE=2048`
# or 0 for the project's own: the 2048 ones take 3 times the GPU's memory, 12 GB for the whole scene).
# The lamps and glowing signs are written as fractions of a sun of 1, which is 600 lux here, not the
# 75000 of the project's day, so that the night sky's exposure can still see them (`BISTRO_SUN_LUX`).
if [ "$wanted" = bistro ]; then
    if [ -f "$model/bistro/Bistro.gltf" ]; then
        echo "already there: $model/bistro"
    else
        command -v magick > /dev/null || { echo "ImageMagick (magick) is needed for the Bistro's DDS pictures" >&2; exit 1; }
        src="$(mktemp -d)/bistro"
        echo "cloning Bistro-Demo-Tweaked (1 GB)…"
        git clone --depth 1 -q https://github.com/Jamsers/Bistro-Demo-Tweaked.git "$src"
        mkdir -p "$model/bistro"
        (cd "$here/../.." && cargo run --release -q -p som-bistro -- "$src" "$model/bistro" --max-texture "${BISTRO_MAX_TEXTURE:-1024}" --sun-lux "${BISTRO_SUN_LUX:-600}")
        cp "$src/ATTRIBUTION" "$src/LICENSE-ASSETS" "$model/bistro/"
        rm -rf "$src"
        echo "ready: $model/bistro"
    fi
fi

case "$wanted" in
    all|sponza|sibenik|khronos|pbrtest|uvtest|samples|lights|bistro) ;;
    *) echo "no scene called $wanted: sponza, sibenik, khronos, pbrtest, uvtest, samples, lights or bistro" >&2; exit 1 ;;
esac
