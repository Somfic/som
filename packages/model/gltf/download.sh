#!/bin/sh
# Fetches a few Khronos sample models into a folder (default `models`), to try the reader on real
# files by hand: they aren't part of the tests, which build their own, and shouldn't be committed.
#
#   packages/model/gltf/download.sh /tmp/models
#
# Then load one, `gltf::Gltf::load("/tmp/models/DamagedHelmet.glb")?`, and print what it has. What
# it should give: Box 12 triangles, Duck 4212, DamagedHelmet 15452 (5 images of 2048 x 2048).
# LightsPunctualLamp (5 point lights) and DirectionalLight (1 directional) are for `light_instances`;
# a test (`loads_the_khronos_light_models_if_the_folder_is_there`) loads them from the folder named
# by the environment variable `GLTF_LIGHT_MODELS` (default `/tmp/gltf-lights/`) if they are there.
# Treat the files as untrusted data, as the reader does.
set -e
dir="${1:-models}"
base="https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models"
mkdir -p "$dir"
for name in Box BoxTextured BoxInterleaved Duck DamagedHelmet EmissiveStrengthTest UnlitTest LightsPunctualLamp DirectionalLight; do
    curl -fsSL "$base/$name/glTF-Binary/$name.glb" -o "$dir/$name.glb"
done
for name in SimpleSparseAccessor MeshPrimitiveModes SimpleMeshes; do
    curl -fsSL "$base/$name/glTF-Embedded/$name.gltf" -o "$dir/$name.gltf"
done
