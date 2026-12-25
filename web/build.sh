#!/bin/sh
# Builds the viewer into web/dist: the folder to serve, and the root of the npm package @tessera/viewer.
#   web/build.sh [--no-wasm] [--no-ldraw] [--ldraw-url URL | --ldraw-demo]
#   dist/pkg      the wasm viewer (wasm-bindgen), optimised for size
#   dist/*        src/ as it is: the element, its loader, the iframe bridge, and demo/
#   dist/demo/ldraw, ldraw-files.txt   the LDraw library (a link) and the list of its files, for the demo
#   dist/demo/scenes   a link to the engine's scenes/ (the stages page)
# Needs: rustup target add wasm32-unknown-unknown, and wasm-bindgen-cli at the same version as the wasm-bindgen
# crate (see Cargo.lock). If `wasm-opt` (binaryen) is installed it shrinks the file further.
# --no-wasm: keep the wasm already in dist/pkg (only the pages and links are made again).
# --no-ldraw: no library link and no file list (CI; the library: LDRAWDIR, else the one Tessera downloaded).
# --ldraw-url URL: a build to publish on a static host. It implies --no-ldraw, makes URL (and URL/ldraw-files.txt) the demo's
#   library, copies the models and the scenes' scene.json instead of linking them, and writes the index.json lists a static host
#   cannot give as folder listings.
# --ldraw-demo: the same published build, but the library is the small part of it the demo model needs (web/demo-library, 655
#   files, 0.4 MB compressed), copied next to the pages: nothing else to host, it works from GitHub Pages as it is.
set -e
wasm=1; ldraw_wanted=1; ldraw_url=; ldraw_demo=0
while [ $# -gt 0 ]; do
  case $1 in
    --no-wasm) wasm=0 ;;
    --no-ldraw) ldraw_wanted=0 ;;
    --ldraw-url) ldraw_wanted=0; ldraw_url=${2:?--ldraw-url needs an address}; shift ;;
    --ldraw-demo) ldraw_wanted=0; ldraw_demo=1 ;;
    *) echo "usage: web/build.sh [--no-wasm] [--no-ldraw] [--ldraw-url URL | --ldraw-demo]" >&2; exit 2 ;;
  esac
  shift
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
if [ -n "$ldraw_url" ] || [ "$ldraw_demo" = 1 ]; then
  # published build: copies and index.json lists
  # the stage editor shows every setting, validated or not: it stays out of a published demo (it is served locally)
  rm -f "$dist/demo/stage-editor.html"
  rm -rf "$dist/demo/models"
  cp -R web/src/demo/models "$dist/demo/models"
  (cd "$dist/demo/models" && ls | python3 -c 'import json,sys; print(json.dumps(sorted(l.strip() for l in sys.stdin if l.strip() and l.strip() != "index.json")))' > index.json)
  mkdir -p "$dist/demo/scenes"
  : > "$dist/demo/scenes/.list"
  for d in scenes/*/; do
    n=$(basename "$d")
    case $n in _*|tools) continue ;; esac
    [ -f "$d/scene.json" ] || continue
    mkdir -p "$dist/demo/scenes/$n"
    cp "$d/scene.json" "$dist/demo/scenes/$n/scene.json"
    echo "$n" >> "$dist/demo/scenes/.list"
  done
  python3 -c 'import json,sys; print(json.dumps([l.strip() for l in open(sys.argv[1]) if l.strip()]))' "$dist/demo/scenes/.list" > "$dist/demo/scenes/index.json"
  rm "$dist/demo/scenes/.list"
  if [ "$ldraw_demo" = 1 ]; then
    [ -f web/demo-library/ldraw-files.txt ] || { echo "web/demo-library is missing (web/demo-library/update.sh)" >&2; exit 1; }
    cp -R web/demo-library/ldraw "$dist/demo/ldraw"
    cp web/demo-library/ldraw-files.txt "$dist/demo/ldraw-files.txt"
    printf "export default { ldraw: 'ldraw', manifest: 'ldraw-files.txt', lists: true };\n" > "$dist/demo/js/config.js"
  else
    printf "export default { ldraw: '%s', manifest: '%s/ldraw-files.txt', lists: true };\n" "$ldraw_url" "$ldraw_url" > "$dist/demo/js/config.js"
  fi
else
  # The demo models stay a link to the sources: a file dropped in web/src/demo/models/ is served without a rebuild.
  rm -rf "$dist/demo/models"
  ln -sfn ../../src/demo/models "$dist/demo/models"
  # The scenes of the engine (settings not compiled into the viewer): the stages page lists them and loads them as scene files.
  ln -sfn ../../../scenes "$dist/demo/scenes"
fi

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
