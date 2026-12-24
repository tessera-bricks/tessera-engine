# tessera-web

The browser build of the viewer (WebGPU, falling back to WebGL2) with a JavaScript API. Compiled for `wasm32` only: on other targets the crate is empty, so `cargo test --workspace` works.

```sh
web/build.sh      # from the root of the repository: builds web/pkg
```

```html
<script type="module" src="tessera-viewer.js"></script>
<tessera-viewer src="/models/car.mpd" ldraw="/ldraw"></tessera-viewer>
```

It must never depend on egui, winit or egui-wgpu; `scripts/check-all.sh`, at the root of the working folder, checks it.

Guide: [Web viewer](../../docs/WEB.md).
