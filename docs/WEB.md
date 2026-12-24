# Web viewer

`tessera-web` is the viewer compiled to WebAssembly, using WebGPU or else WebGL2. It ships on its own, without egui or winit.

## Build

```sh
rustup target add wasm32-unknown-unknown
web/build.sh      # builds web/dist (sources: web/src)
```

`wasm-bindgen-cli` must have the same version as the crate (`=0.2.130`). `wasm-opt`, if installed, shrinks the file.

## Serving

The viewer needs, over HTTP: the files of `web/dist/`, the model, and an LDraw library (`LDConfig.ldr`, `parts/`, `p/`). A manifest avoids requests for files that do not exist:

```sh
web/src/ldraw-manifest.sh /path/to/ldraw > ldraw-files.txt
```

Local demo, for whoever works on the viewer: `web/dev.sh` (builds `web/dist`, the wasm only when it is missing or with `--build`, links the library, serves it), then open <http://127.0.0.1:8000/demo/>. It has the acceptance scripts, a page of the stages (the ones compiled into the viewer and the folders of `scenes/` that are not), a page with two viewers and a page that drives an iframe by `postMessage`. Models are read from `web/src/demo/models/`.

## npm package

`web/package.json` is the package `@tessera/viewer`, packed from `web/dist`: the element, its types (`tessera-viewer.d.ts`), the wasm in `pkg/`, the loader and the iframe bridge. It does not hold the LDraw library: give the `ldraw` attribute the address of a server that serves it.

```js
import '@tessera/viewer';          // defines <tessera-viewer>
```

A `viewer-vX.Y.Z` tag (equal to the version of `web/package.json`) makes the workflow `viewer-package` build, test, publish to npm and attach the tarball to a GitHub release.

## Element

```html
<script type="module" src="tessera-viewer.js"></script>
<tessera-viewer src="/models/car.mpd" ldraw="/ldraw" manifest="/ldraw-files.txt"
                stage="plateau" timeline="/car.timeline.json" autoplay></tessera-viewer>
```

| Attribute | Meaning |
|---|---|
| `src` | A model (`.ldr`, `.mpd`, `.dat`) or a `.tsra` archive; changing it loads another one |
| `ldraw`, `manifest` | Where the library is served from, and the list of its files |
| `stage` | A ready-made setting |
| `scene` | A scene file: setting, cameras, animation |
| `timeline`, `autoplay` | An animation, and whether it starts |
| `environment` | An HDR panorama (`.hdr`) |
| `edges`, `conditional` | Outlines; left out, they follow the setting |
| `interactive="false"` | No mouse |
| `loader`, `backend` | Loading animation; `gl` for WebGL2, `webgpu` for WebGPU. Left out: WebGPU, except on WebKit (Safari, iPhone), which gets WebGL2 |
| `quality` | `quality` (default), `balanced` or `eco` (see below) |
| `look` | How the model is drawn: `color` (default), `clay`, `bfc` (green front, red back) or `facets` |
| `perf` | `true`: a readout of the frame rate and drawing time over the canvas |
| `pick` | `true`: a click on the model fires `tessera-pick` |
| `clay-color` | The colour of the clay look, `#rrggbb` (default `#d9d5cc`) |

| Event | Detail |
|---|---|
| `tessera-progress` | `{ phase, files?, requested? }` |
| `tessera-ready` | `{ backend, parts, steps, ms }`, for every model loaded |
| `tessera-error` | `{ message }` |
| `tessera-time` | `{ time, duration }` while playing |
| `tessera-pick` | `{ part, x, y }` on a click with the `pick` attribute: `part` is `{ id, part, color, step, distance, point }` or `null` |

Methods wait for the viewer to be ready:

| Group | Methods |
|---|---|
| Animation | `play`, `pause`, `seek`, `setLoop`, `loadTimeline` |
| Scene | `setStage`, `stagePresets`, `loadScene`, `loadArchive`, `setEnvironment`, `setSky`, `setQuality` |
| Model | `setStep`, `setEdges`, `setConditional`, `setLook`, `getLook`, `setClayColor`, `getClayColor` |
| Reading | `getPerf`, `setPerf`, `getState`, `getTimeline`, `getStage`, `getParts`, `explodeFromGround` |
| Picking | `pick(clientX, clientY)` |
| Shooting cameras (edit) | `getShotCamera`, `updateShotCamera(i, fields)`, `aimShotCamera(i)` |
| Capture | `capture({ camera?, type?, quality? })`: a `Blob` of what the canvas shows, or of a shooting camera's view |
| Cameras | `getCamera`, `setCamera`, `reframe`, `addShotCamera`, `shotCameras`, `deleteShotCamera`, `lookThrough`, `setSplit`, `compositions`, `lookComposition` |
| Life | `whenReady`, `destroy` |

Hooks for plug-ins: `overlay` (a layer over the canvas that lets the mouse through) and `onFrame(fn)` (called after every frame drawn, returns a function that stops it).

## Debug panel (optional file)

`tessera-viewer-debug.js` is not loaded with the viewer. It draws, on a 2D canvas over it, the times of the last 120 frames as bars, the rate, the average and worst time of the last second, and what the viewer holds (backend, canvas size, quality, parts, step, look, camera, animation, shooting camera, JS memory where the browser gives it):

```js
import { attachDebug } from './tessera-viewer-debug.js';
const panel = attachDebug(document.querySelector('tessera-viewer'), { corner: 'top-left' }); // 'bottom-right'...
panel.toggle(); panel.destroy();
```

The times are those of preparing and submitting the frames, not the GPU's. The test page shows it with `?debug=1`.

Taken off the page the element stops drawing and resumes when put back; `destroy()` frees the viewer and its GPU resources for good.

## Quality

For phones and batteries, `quality="balanced"` or `quality="eco"` (or `setQuality(name)`):

| | `quality` | `balanced` | `eco` |
|---|---|---|---|
| Anti-aliasing | on | on | off |
| 3D picture | full size | full size | 75 % |
| While the view moves | as still | half size, no edges | half size, no edges |
| Frames per second | display | 60 | 30 |
| Pixel density followed | all | at most 2 | at most 2 |

A picture saved from the canvas is as it is drawn: go back to `quality` before saving one. Without the element, call `set_quality(name)`, keep your loop under `frame_rate()` (0: no limit) and keep rendering while `needs_frame()`.

## Iframe

`embed.html?src=…` (in `web/dist`) takes the attributes as URL parameters and is driven by `postMessage`:

```js
frame.contentWindow.postMessage({ tessera: 1, id: 1, cmd: 'seek', args: [2.5] }, 'https://viewer.example');
// reply: { tessera: 1, id: 1, ok: true, result }
```

Add `?origin=https://host.example` so only that page can send commands and receive events. Without it any page embedding the viewer can drive it.

## Without the element

`Viewer` (in `web/dist/pkg`) is the Rust API. The page feeds it library files:

```js
import init, { Viewer } from './pkg/tessera_web.js';
import { loadColors, loadModel } from './ldraw-loader.js';

await init();
const viewer = await Viewer.create(canvas);
await loadColors(viewer, '/ldraw');
await loadModel(viewer, text, { ldraw: '/ldraw' });  // calls load_model until nothing is missing
viewer.resize(canvas.width, canvas.height);
const draw = () => { viewer.render(); requestAnimationFrame(draw); };
draw();
```

A timeline can animate the assembly of the model (`model/assembly/*`). `viewer.explode_from_ground()`, called after `load_model`, makes the radial explosion start from the floor so that no part goes under it. The element does not wrap it: call it on `element.viewer`, again for each model.

## Tests

`node --test web/test/viewer.test.mjs` checks the loading logic of the element with a stand-in for the wasm module.
