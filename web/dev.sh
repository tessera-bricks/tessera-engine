#!/bin/sh
# Local development of the viewer: builds web/dist (the wasm only when it is missing, or with --build), then serves it
# (crates/tessera-serve: no-cache, so a browser never keeps an earlier wasm) on http://127.0.0.1:8000/demo/ . The pages and links are made again at every start, so a change in web/src/ is seen
# after a restart; the models of web/src/demo/models/ are served without one.
#   web/dev.sh [--build] [port]
# The library: $LDRAWDIR, else the one Tessera downloaded.
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
build=--no-wasm
[ "$1" = "--build" ] && { build=; shift; }
port=${1:-8000}
[ -f dist/pkg/tessera_web_bg.wasm ] || build=
sh build.sh $build
echo "demo: http://127.0.0.1:$port/demo/   (Ctrl-C to stop)"
cd .. && exec cargo run --release -q -p tessera-serve -- web/dist --port "$port"
