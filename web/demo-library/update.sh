#!/bin/sh
# Rebuilds demo-library/ldraw/: the part of the official LDraw library the demo model (the Defender) needs, so that the
# published demo works from GitHub Pages alone, with no library to host.
#
#   web/demo-library/update.sh [/path/to/ldraw]    default: $LDRAWDIR, then the library Tessera downloaded
#
# files.txt lists the files (folder/name, one per line). To make it again after changing the demo model: serve web/dist with the
# full library, load the model in the viewer and keep the paths it asks for under demo/ldraw/ (the viewer asks for exactly the
# files it needs). The licence files are copied too: the library is (c) its contributors, CC BY 2.0.
set -e
here=$(cd "$(dirname "$0")" && pwd)
lib=${1:-${LDRAWDIR:-$HOME/Library/Application Support/Tessera/ldraw}}
[ -f "$lib/LDConfig.ldr" ] || { echo "no LDraw library at $lib" >&2; exit 1; }
rm -rf "$here/ldraw"
mkdir -p "$here/ldraw"
missing=0
while IFS= read -r f; do
  [ -n "$f" ] || continue
  if [ -f "$lib/$f" ]; then mkdir -p "$here/ldraw/$(dirname "$f")"; cp "$lib/$f" "$here/ldraw/$f"
  elif [ -f "$lib/parts/$f" ]; then mkdir -p "$here/ldraw/parts/$(dirname "$f")"; cp "$lib/parts/$f" "$here/ldraw/parts/$f"
  else echo "missing: $f" >&2; missing=1; fi
done < "$here/files.txt"
for f in CAlicense.txt CAreadme.txt; do [ -f "$lib/$f" ] && cp "$lib/$f" "$here/ldraw/$f"; done
sh "$here/../src/ldraw-manifest.sh" "$here/ldraw" > "$here/ldraw-files.txt"
echo "$(wc -l < "$here/ldraw-files.txt" | tr -d ' ') files, $(du -sh "$here/ldraw" | cut -f1)"
exit $missing
