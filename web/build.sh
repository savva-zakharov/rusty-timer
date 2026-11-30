#!/usr/bin/env bash
# Build the web version into dist/:
#   dist/index.html, gl.js, audio.js, settings.js, rusty-timer.wasm,
#   dist/assets/icon.png, dist/assets/sounds/*.wav
# Serve dist/ with any static file server, e.g.:
#   npx --yes serve@14 dist --listen tcp://0.0.0.0:8080
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --target wasm32-unknown-unknown

rm -rf dist
mkdir -p dist/assets/sounds
cp web/index.html web/gl.js web/audio.js web/settings.js dist/
cp target/wasm32-unknown-unknown/release/rusty-timer.wasm dist/
cp assets/icon.png dist/assets/
cp assets/sounds/*.wav dist/assets/sounds/

echo "built dist/ ($(du -sh dist | cut -f1))"
