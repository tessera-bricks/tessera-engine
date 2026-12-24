#!/bin/sh
# Builds the viewer into web/dist: the folder to serve, and the root of the npm package @tessera/viewer.
#   web/build.sh [--no-wasm] [--no-ldraw]
#   dist/pkg      the wasm viewer (wasm-bindgen), optimised for size
#   dist/*        src/ as it is: the element, its loader, the iframe bridge, and demo/
#   dist/demo/ldraw, ldraw-files.txt   the LDraw library (a link) and the list of its files, for the demo
#   dist/demo/scenes   a link to the engine's scenes/ (the stages page)
# Needs: rustup target add wasm32-unknown-unknown, and wasm-bindgen-cli at the same version as the wasm-bindgen
# crate (see Cargo.lock). If `wasm-opt` (binaryen) is installed it shrinks the file further.
# --no-wasm: keep the wasm already in dist/pkg (only the pages and links are made again).
# --no-ldraw: no library link and no file list (CI; the library: LDRAWDIR, else the one Tessera downloaded).
set -e
wasm=1; ldraw_wanted=1
for arg in "$@"; do
  case $arg in
    --no-wasm) wasm=0 ;;
    --no-ldraw) ldraw_wanted=0 ;;
    *) echo "usage: web/build.sh [--no-wasm] [--no-ldraw]" >&2; exit 2 ;;
  esac
done
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
dist=web/dist
mkdir -p "$dist"
# a clean folder, except the wasm when it is kept: no page of an earlier build stays
[ "$wasm" = 1 ] && rm -rf "$dist/pkg"
find "$dist" -mindepth 1 -maxdepth 1 ! -name pkg -exec rm -rf {} +
cp -R web/src/. "$dist/"
cp web/package.json "$dist/"
# The demo models stay a link to the sources: a file dropped in web/src/demo/models/ is served without a rebuild.
rm -rf "$dist/demo/models"
ln -sfn ../../src/demo/models "$dist/demo/models"
# The scenes of the engine (settings not compiled into the viewer): the stages page lists them and loads them as scene files.
ln -sfn ../../../scenes "$dist/demo/scenes"

if [ "$ldraw_wanted" = 1 ]; then
  lib=${LDRAWDIR:-$HOME/Library/Application Support/Tessera/ldraw}
  [ -f "$lib/LDConfig.ldr" ] || { echo "no LDraw library at $lib (set LDRAWDIR, or use --no-ldraw)" >&2; exit 1; }
  ln -sfn "$lib" "$dist/demo/ldraw"
  sh web/src/ldraw-manifest.sh "$lib" > "$dist/demo/ldraw-files.txt"
fi

if [ "$wasm" = 1 ]; then
  cargo build -p tessera-web --target wasm32-unknown-unknown --profile web
  wasm-bindgen --target web --out-dir "$dist/pkg" target/wasm32-unknown-unknown/web/tessera_web.wasm
  file=$dist/pkg/tessera_web_bg.wasm
  if command -v wasm-opt >/dev/null 2>&1; then
    wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals -o "$file.opt" "$file" && mv "$file.opt" "$file"
  fi
  echo "$dist/pkg built: $(wc -c < "$file") bytes ($(gzip -9 -c "$file" | wc -c) gzipped)"
fi
echo "$dist ready"
