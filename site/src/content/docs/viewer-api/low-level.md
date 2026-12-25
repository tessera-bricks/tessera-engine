---
title: "JavaScript API: low-level API"
description: "The WebAssembly Viewer and the library loader, without the element."
sidebar:
  label: "Low-level API"
  order: 8
---

The element is a thin shell around the Rust `Viewer`, compiled to WebAssembly (`web/dist/pkg`). Use it directly when you need your own render loop or your own page structure. The element's `viewer` property gives the same object (`null` until ready).

## Starting

```js
import init, { Viewer } from './pkg/tessera_web.js';
import { loadColors, loadModel } from './ldraw-loader.js';

await init();
const viewer = await Viewer.create(canvas);       // WebGPU, or WebGL2 where there is no WebGPU
await loadColors(viewer, '/ldraw');               // LDConfig.ldr
await loadModel(viewer, text, { ldraw: '/ldraw' });
viewer.resize(canvas.width, canvas.height);
const draw = () => { viewer.render(); requestAnimationFrame(draw); };
draw();
```

You must call `resize` whenever the canvas size in device pixels changes, and keep your loop under `frame_rate()` (0: no limit). Draw while `playing()` or `needs_frame()`.

## The library loader

`ldraw-loader.js` fetches the library files the viewer asks for.

| Function | Meaning |
|---|---|
| `loadManifest(url, signal?)` | Reads a manifest (lines `folder/name`) into a `Map(name → folder)` |
| `loadColors(viewer, ldraw, signal?)` | Fetches `LDConfig.ldr` and calls `viewer.load_ldconfig` |
| `loadModel(viewer, modelText, { ldraw, manifest?, onProgress?, signal? })` | Calls `viewer.load_model(text)` and fetches the files it reports missing, in batches of 64, until nothing is missing. Files absent from the library are declared with `mark_absent`. `onProgress({ files, requested, passes })`. Returns `{ files, passes, ms }`. Aborting `signal` stops it and rejects |

The viewer asks, the loader answers with `add_file(path, text)`. Without a manifest each file is looked for in `parts/`, then `p/`, then `models/`.

## Viewer methods

`Viewer` exposes snake_case methods. Those of the element are wrappers; the rest below is only here.

| Group | Methods |
|---|---|
| Life | `Viewer.create(canvas)`, `free()`, `resize(width, height)`, `render()`, `backend()` |
| Loading | `load_ldconfig(text)`, `load_model(text)` (returns the missing file names), `add_file(path, text)`, `mark_absent(name)`, `load_stage(name, json)`, `set_environment(hdrBytes)` |
| Archive | `open_archive(bytes)` (returns the model text, if any), `apply_archive()` |
| Model | `parts()`, `parts_json()`, `step()`, `step_count()`, `set_step(n)`, `set_edges(on)`, `set_conditional(on)`, `look()`, `set_look(name)`, `clay_color()`, `set_clay_color(rgb)`, `explode_from_ground()` |
| Setting | `set_stage(name)`, `stage_presets()`, `stage_json()`, `set_stage_param(id, value)`, `set_sky(on)`, `load_scene(json)` |
| Animation | `play()`, `pause()`, `playing()`, `seek(s)`, `time()`, `duration()`, `set_loop(on)`, `load_timeline(json)`, `timeline_json()` |
| View camera | `camera()` (returns `[x, y, z, distance, yaw, pitch, fov]`), `set_camera(x, y, z, distance, yaw, pitch, fov)`, `orbit(dyaw, dpitch)`, `pan(dx, dy)`, `zoom(factor)`, `reset_view()` |
| Shooting cameras | `shot_cameras()`, `add_shot_camera()`, `update_shot_camera(i, patchJson)`, `aim_shot_camera(i)`, `delete_shot_camera(i)`, `look_through(i)`, `looking()` (-1: view camera), `set_split(on)`, `compositions()`, `look_composition(id)` |
| Picking | `pick(x, y)` (canvas pixels from the top left, JSON) |
| Display | `set_quality(name)`, `frame_rate()`, `needs_frame()`, `set_stereo(mode, separation)` |

`orbit` takes radians; `camera()` returns degrees. `set_look`, `set_stage` and `set_quality` return `false` for an unknown name.

The complete, typed list is `web/dist/pkg/tessera_web.d.ts`.
