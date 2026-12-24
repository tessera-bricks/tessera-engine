![Tessera Engine](docs/banner.jpg)

# tessera-engine

What the **Tessera** suite shows: a brick model in a setting, animated, rendered with wgpu, in a desktop application or in a web page.

- **Stage** the model: sky, terrain, lights, water, vegetation, backdrops, twelve ready-made settings.
- **Animate** any number of the scene with keyframes, camera cuts, transitions, links and formulas.
- **Render** instanced models, shadows, reflections, depth of field, stereo and multi-camera pictures.
- **Print** building instructions as PNG pages or PDF.
- **Share** a composition as one `.tsra` file, and **embed** it with a web component.

## Crates

| Crate | Role | GPU |
|---|---|---|
| [`tessera-stage`](crates/tessera-stage/README.md) | Setting, lights, shooting cameras, compositions, notice settings, as plain data | no |
| [`tessera-timeline`](crates/tessera-timeline/README.md) | Keyframes on named properties, cuts, links, formulas | no |
| [`tessera-render`](crates/tessera-render/README.md) | wgpu rendering and instruction pages | yes |
| [`tessera-player`](crates/tessera-player/README.md) | The live scene every viewer shares; scene files and archives | yes |
| [`tessera-web`](crates/tessera-web/README.md) | The browser viewer and its JavaScript API (wasm only) | yes |
| `tessera-serve` | Local static server to try web pages (`web/dev.sh`, and the studio's `make serve-web`); no dependency, `publish = false` | no |

## Quick start

A setting, a camera and a three-second animation, with no GPU:

```rust
use tessera_stage::{preset, ShotCamera};
use tessera_timeline::{Easing, Extras, SceneProps, Timeline};

let mut stage = preset("plateau").unwrap();
let mut cameras = vec![ShotCamera::new("cam1", "Front")];
let mut extras = Extras::default();

let mut timeline = Timeline::default();
timeline.set_key("cameras/cam1/fov", 0.0, 20.0, Easing::Smooth);
timeline.set_key("cameras/cam1/fov", 3.0, 50.0, Easing::Smooth);
timeline.set_key("stage/exposure", 3.0, 1.4, Easing::Linear);

timeline.apply(3.0, &mut SceneProps { stage: &mut stage, cameras: &mut cameras, extras: &mut extras });
assert_eq!((cameras[0].fov, stage.exposure), (50.0, 1.4));
```

To draw it, see [Rendering](docs/RENDERING.md); to put it in a web page:

```html
<script type="module" src="tessera-viewer.js"></script>
<tessera-viewer src="/models/car.mpd" ldraw="/ldraw" stage="plateau"></tessera-viewer>
```

## Documentation

The same pages are published, with the rest of the documentation, at <https://tessera-bricks.github.io/docs/developer/engine/>.

| Guide | Contents |
|---|---|
| [Architecture](docs/ARCHITECTURE.md) | Crates, data flow, design rules |
| [Staging](docs/STAGING.md) | Settings, lights, cameras, compositions |
| [Animation](docs/ANIMATION.md) | Property paths, keys, cuts, formulas |
| [Rendering](docs/RENDERING.md) | The renderer, pictures off screen |
| [Player](docs/PLAYER.md) | The live scene, a frame, captures |
| [Instructions](docs/NOTICE.md) | Building-instruction pages and PDF |
| [Files](docs/ARCHIVE.md) | Scene files, `.tsra` archives, the part stock |
| [Web viewer](docs/WEB.md) | Build, element, iframe, JavaScript API |

API reference: `cargo doc --no-deps --open`.

## Development

```sh
cargo test --workspace                       # includes the examples of this file and of docs/
cargo clippy --all-targets
cargo check -p tessera-web --target wasm32-unknown-unknown
node --test web/test/viewer.test.mjs         # loading logic of <tessera-viewer>
```

The viewer's web build is `web/build.sh` (sources in `web/src`, output in `web/dist`: the embeddable component `tessera-viewer.js`, published as the npm package `@tessera/viewer`, and the local demo `demo/`, started by `web/dev.sh`); see [Web viewer](docs/WEB.md). The scene files of the extra settings (`scene.json` and their pictures) are in `scenes/`.

The tests that draw are skipped on a machine without a graphics adapter. `crates/tessera-stage/tests/reference*.json` pin the numbers of the procedural generators, so that saved scenes keep looking the same.

## Place in the suite

```text
tessera-core  ←  tessera-engine  ←  tessera-studio
```

It depends on `tessera-core` through a relative path, and on nothing of `tessera-studio`. `scripts/check-all.sh`, at the root of the working folder, checks all three.

## License

Copyright 2026 Tessera. Licensed under the [Apache License 2.0](LICENSE). Any redistribution, of all or part of the code, must keep the copyright and the [NOTICE](NOTICE) file.

## Trademarks

LEGO® is a trademark of the LEGO Group, which does not sponsor, authorise or endorse this project. LDraw™ is a trademark owned and licensed by the Jessiman Estate. The LDraw parts library is not part of this repository.
