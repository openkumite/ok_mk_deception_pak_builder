#!/bin/sh
# Also run from build.rs. Use a separate target directory to avoid the parent Cargo process's lock.
set -eu
cd "$(dirname "$0")"
rustup target add wasm32-wasip1 >/dev/null 2>&1 || true
export CARGO_TARGET_DIR="$PWD/target/logic"
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~" cargo build --locked --profile dist --target wasm32-wasip1 -p mk_deception_pak
built="$CARGO_TARGET_DIR/wasm32-wasip1/dist/mk_deception_pak.wasm"
mkdir -p logic
cmp -s "$built" logic/mk_deception.wasm || cp "$built" logic/mk_deception.wasm
