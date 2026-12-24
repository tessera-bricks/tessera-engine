#!/bin/sh
# Lists the files of an LDraw library as `folder/name`, one per line, for the web viewer: with it the
# viewer knows which folder (parts/, p/, models/) holds each file and never probes the others (no
# stream of 404s). Serve the result next to the library and pass it as `manifest="..."`.
#
#   web/ldraw-manifest.sh /path/to/ldraw > web/ldraw-files.txt
set -e
dir="${1:?usage: ldraw-manifest.sh <ldraw-dir>}"
cd "$dir"
find parts p models -type f \( -iname '*.dat' -o -iname '*.ldr' -o -iname '*.mpd' \) 2>/dev/null | LC_ALL=C sort
