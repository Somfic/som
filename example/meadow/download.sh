#!/usr/bin/env bash
# Downloads the assets the meadow's valley is dressed with, from Poly Haven (https://polyhaven.com, all of them CC0: no credit needed, no limits on use), into `assets/` beside this file:
#   the models of its "Verdant Trail" collection: boulders, rocks, shrubs, small trees (glTF, the pictures at 2k), in a folder each, and
#   the ground's textures: dirt, forest ground, sand, pebbles (colour, normal and the "arm" picture, which has occlusion, roughness and metal in its red, green and blue, and the displacement picture for parallax occlusion mapping).
# Needs curl and jq. It skips a file that is already there.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
res=2k
models="boulder_01 rock_07 rock_09 stone_01 rock_face_01 rock_face_02 coast_rocks_05 sand_rocks_small_01 shrub_01 shrub_02 shrub_03 shrub_04 tree_small_02 island_tree_01 grass_medium_02 mountainside coastal_cliff_04 dead_tree_trunk_02 dry_branches_medium_01 fern_02 dandelion_01 celandine_01 island_tree_02 island_tree_03"
textures="dirt_floor forest_ground_04 coast_sand_01 rocks_ground_01 lichen_rock ganges_river_pebbles aerial_grass_rock forest_leaves_04"

fetch() { # url, path
    if [ -f "$2" ]; then return; fi
    mkdir -p "$(dirname "$2")"
    curl -fsSL -o "$2" "$1"
}

for id in $models; do
    dir="$here/assets/$id"
    files="$(curl -fsSL "https://api.polyhaven.com/files/$id")"
    fetch "$(jq -r ".gltf[\"$res\"].gltf.url" <<<"$files")" "$dir/$id.gltf"
    jq -r ".gltf[\"$res\"].gltf.include | to_entries[] | \"\(.key) \(.value.url)\"" <<<"$files" | while read -r path url; do
        fetch "$url" "$dir/$path"
    done
    echo "ready: $dir"
done
for id in $textures; do
    dir="$here/assets/textures/$id"
    files="$(curl -fsSL "https://api.polyhaven.com/files/$id")"
    for map in Diffuse nor_gl arm Displacement; do
        url="$(jq -r ".$map[\"$res\"].jpg.url" <<<"$files")"
        fetch "$url" "$dir/$map.jpg"
    done
    echo "ready: $dir"
done
