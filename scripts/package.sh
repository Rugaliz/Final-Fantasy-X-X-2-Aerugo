#!/bin/sh
# Build Aerugo (release) into one executable you can drop into the game folder.
#
#   scripts/package.sh                 build, then copy to dist/final_fantasy_x_x-2_aerugo
#   scripts/package.sh <game folder>   build, then also copy into that folder
#
# Every run is a clean build: the release build's files are removed first, so nothing stale is linked in (it
# takes a few minutes).
#
# The game folder is the one holding data/FFX_Data.vbf. Started from there, Aerugo uses that folder as the game
# (a --game-dir or AERUGO_GAME_DIR still takes precedence). It needs SDL3 and a Vulkan driver on the system.
set -eu

name=final_fantasy_x_x-2_aerugo
repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"

echo "Cleaning the release build..."
cargo clean --release

echo "Building release..."
cargo build --release -p aerugo

mkdir -p dist
cp "target/release/$name" "dist/$name"
chmod +x "dist/$name"
echo "Built: $repo/dist/$name"

if [ $# -ge 1 ]; then
    game=$1
    if [ ! -f "$game/data/FFX_Data.vbf" ]; then
        echo "error: $game does not look like the game folder (no data/FFX_Data.vbf)" >&2
        exit 1
    fi
    cp "dist/$name" "$game/$name"
    chmod +x "$game/$name"
    echo "Installed: $game/$name (run it from there)"
fi
