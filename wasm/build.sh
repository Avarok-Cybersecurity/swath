#!/usr/bin/env bash
# Build swath for the browser into wasm/pkg/: an ES module plus its .wasm, for a module worker.
# Usage: wasm/build.sh simd|baseline
#   simd      wasm SIMD (simd128), in every current browser; what a page should serve.
#   baseline  no SIMD; kept so bench/browser/ can show what SIMD is worth.
# Needs the wasm32-unknown-unknown target (never WASI), wasm-bindgen-cli 0.2.129 (the crate pins
# the same version) and, if installed, binaryen's wasm-opt.
set -euo pipefail
cd "$(dirname "$0")"
case "${1:-}" in
  simd) rustflags="-C target-feature=+simd128"; opt_simd="--enable-simd" ;;
  baseline) rustflags=""; opt_simd="" ;;
  *) echo "usage: wasm/build.sh simd|baseline" >&2; exit 2 ;;
esac
: "${CARGO_TARGET_DIR:=$PWD/target}"
export CARGO_TARGET_DIR
RUSTFLAGS="$rustflags" cargo build --release --target wasm32-unknown-unknown
rm -rf pkg
wasm-bindgen --target web --no-typescript --out-dir pkg \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/swath_wasm.wasm"
if command -v wasm-opt >/dev/null; then
  # shellcheck disable=SC2086
  wasm-opt -O3 $opt_simd --enable-bulk-memory --enable-nontrapping-float-to-int \
    --enable-sign-ext --enable-mutable-globals \
    -o pkg/swath_wasm_bg.wasm pkg/swath_wasm_bg.wasm
  opt="wasm-opt -O3"
else
  echo "wasm-opt not found: pkg/ is not size-optimised" >&2
  opt="none"
fi
printf '{"build":"%s","rustflags":"%s","wasmOpt":"%s"}\n' "$1" "$rustflags" "$opt" > pkg/build.json
wasm=pkg/swath_wasm_bg.wasm
printf '%s: %d bytes, %d gzip -9\n' "$wasm" "$(wc -c < "$wasm")" "$(gzip -9c "$wasm" | wc -c)"
