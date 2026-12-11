#!/usr/bin/env bash
# Builds the browser version into engine/web/pkg: cargo (wasm32) -> wasm-bindgen (web target) -> wasm-opt.
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-bindgen-cli --version 0.2.130; binaryen.
set -euo pipefail
cd "$(dirname "$0")/.."
# the `web` profile is release plus whole-program optimisation (LTO, one codegen unit): 7% less to download
cargo build -p bt_game --lib --profile web --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir web/pkg target/wasm32-unknown-unknown/web/bt_game.wasm
# binaryen 116+ only: older wasm-opt breaks wasm-bindgen's externref table ("WebAssembly.Table.set(): Argument 1 is
# invalid for table" at startup)
ver=$(wasm-opt --version 2>/dev/null | grep -oE '[0-9]+' | head -1 || true)
if [ -n "${ver:-}" ] && [ "$ver" -ge 116 ]; then
  wasm-opt -O3 --enable-reference-types --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
    --enable-mutable-globals --enable-multivalue web/pkg/bt_game_bg.wasm -o web/pkg/bt_game_bg.wasm
else
  echo "wasm-opt missing or older than 116: skipping the size pass"
fi
ls -la web/pkg
