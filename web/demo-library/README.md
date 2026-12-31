# Demo library

The part of the official [LDraw](https://www.ldraw.org) parts library that the demo models (the 42110 Defender and finishes.ldr) need: 659 files,
1.8 MB (0.4 MB compressed). `web/build.sh --ldraw-demo` publishes it next to the demo pages, so the online demo and the
runnable examples of the documentation work from GitHub Pages alone, and anyone can copy the demo to their own server as it is.

- `files.txt`: the files, `folder/name` per line.
- `update.sh [ldraw-dir]`: copies them from a full library into `ldraw/` and writes `ldraw-files.txt` (the viewer's manifest).
- Another model needs other files: serve `web/dist` with the full library, load the model, and keep the paths the viewer asks
  for under `demo/ldraw/`.

The library is © its contributors, licensed under [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/) (`ldraw/CAlicense.txt`,
`ldraw/CAreadme.txt`). For a real use, point the viewer at a complete library (see the web viewer page of the documentation).
