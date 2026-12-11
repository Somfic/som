#!/usr/bin/env bash
# Downloads what `main.som` uses of Godot's Third Person Shooter demo, https://github.com/godotengine/tps-demo (code MIT; assets
# Copyright (c) 2018 Juan Linietsky, Fernando Miguel Calabro, CC BY 3.0), into `tps-demo/` beside this script: only the folders it
# needs, not the whole 800 MB project.
#   - player/model/: the robot the player is (player.glb), with its animations.
# It does nothing if they are there already.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
demo="$here/tps-demo"
if [ -f "$demo/player/model/player.glb" ]; then
    echo "already there: $demo/player/model/player.glb"
    exit 0
fi
rm -rf "$demo"
git clone --quiet --depth 1 --filter=blob:none --sparse https://github.com/godotengine/tps-demo "$demo"
git -C "$demo" sparse-checkout set player/model
echo "ready: $demo/player/model/player.glb"
