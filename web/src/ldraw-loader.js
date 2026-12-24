// Fetching what a model needs from an LDraw library served over HTTP, for the WebAssembly viewer.
//
// The viewer asks (`load_model`) for the library files it still needs; this fetches them, hands
// them over (`add_file`) and asks again until nothing is missing. Without a manifest each file is
// looked for in `parts/`, then `p/`, then `models/` (a 404 per miss). With a manifest (see
// ldraw-manifest.sh) the folder of every file is known: one request per file, no 404, and a file
// the library does not have is declared absent without asking the server.

const FOLDERS = ['parts', 'p', 'models'];
const BATCH = 64;

/** `folder/name` lines -> Map(name -> folder), first folder in FOLDERS order winning. */
export async function loadManifest(url, signal) {
  const r = await fetch(url, { signal });
  if (!r.ok) throw new Error(`manifest ${url}: ${r.status}`);
  const map = new Map();
  for (const line of (await r.text()).split('\n')) {
    const at = line.indexOf('/');
    if (at < 1) continue;
    const folder = line.slice(0, at), name = line.slice(at + 1).trim().toLowerCase();
    if (!name || !FOLDERS.includes(folder)) continue;
    const have = map.get(name);
    if (have === undefined || FOLDERS.indexOf(folder) < FOLDERS.indexOf(have)) map.set(name, folder);
  }
  return map;
}

/** Colours: LDConfig.ldr of the library. */
export async function loadColors(viewer, ldraw, signal) {
  const r = await fetch(`${ldraw}/LDConfig.ldr`, { signal });
  if (!r.ok) throw new Error(`LDConfig.ldr: ${r.status}`);
  const text = await r.text();
  signal?.throwIfAborted();
  viewer.load_ldconfig(text);
}

/**
 * Loads `modelText` into `viewer`, fetching library files as it asks for them.
 * `onProgress({ files, requested, passes })` is called as it goes. Returns { files, passes, ms }.
 * Once `signal` is aborted the viewer is not touched any more, and the promise rejects.
 */
export async function loadModel(viewer, modelText, { ldraw, manifest = null, onProgress = () => {}, signal } = {}) {
  const t0 = performance.now();
  let passes = 0, files = 0;
  const fetchOne = async (name) => {
    const dirs = manifest ? (manifest.has(name) ? [manifest.get(name)] : []) : FOLDERS;
    for (const dir of dirs) {
      const r = await fetch(`${ldraw}/${dir}/${name}`, { signal });
      if (r.ok) {
        const text = await r.text();
        signal?.throwIfAborted();
        viewer.add_file(`${dir}/${name}`, text); files++; return;
      }
    }
    signal?.throwIfAborted();
    viewer.mark_absent(name);
  };
  for (;;) {
    passes++;
    signal?.throwIfAborted();
    const need = viewer.load_model(modelText);
    if (need.length === 0) break;
    onProgress({ files, requested: need.length, passes });
    for (let i = 0; i < need.length; i += BATCH) await Promise.all(need.slice(i, i + BATCH).map(fetchOne));
  }
  return { files, passes, ms: Math.round(performance.now() - t0) };
}
