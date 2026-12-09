#!/bin/sh
# Собирает пакер для браузера (wasm32-wasip1-threads): deploy/build-wasm.sh <каталог>
# кладёт <каталог>/packer.wasm. Его же вызывает Dockerfile.frontend; локально для vite:
#   deploy/build-wasm.sh frontend/public/wasm
# Флаги — из спайка (docs/superpowers/specs/2026-11-18-browser-compute-design.md):
# память до 4 GiB (общая память объявляет максимум заранее), стек главного потока 8 MiB
# (стек WASM-потока живёт в линейной памяти без защитной страницы: штатного не хватало,
# переполнение молча портило память), SIMD128 (-10..15 % времени).
set -eu
out=${1:?usage: deploy/build-wasm.sh <out-dir>}
cd "$(dirname "$0")/.."
rustup target add wasm32-wasip1-threads >/dev/null 2>&1 || true
RUSTFLAGS="-C target-feature=+simd128 -C link-arg=--max-memory=4294967296 -C link-arg=-zstack-size=8388608" \
  cargo build --locked --release --target wasm32-wasip1-threads -p goat-cli --bin colored_3mf_packer
mkdir -p "$out"
cp "${CARGO_TARGET_DIR:-target}"/wasm32-wasip1-threads/release/colored_3mf_packer.wasm "$out/packer.wasm"
