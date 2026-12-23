#!/bin/sh
# Builds the page into site/. See README.md.
set -e
cd "$(dirname "$0")"
cargo build --release --locked --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir site/pkg "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/ebraille_web.wasm"
