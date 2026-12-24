# Rendering

`tessera-render` draws `tessera-core` models with wgpu: instanced faces, edges and conditional lines, textures, physically lit materials, shadows, reflections, depth of field, stereo, selection outlines and multi-camera pictures with transitions.

## A picture off screen

```rust,no_run
use tessera_core::{build_model_from_text, parse_ldconfig, DirSource, FileResolver, GeometryBuilder};
use tessera_render::{headless_device, wgpu, Camera, Renderer, View};

let (device, queue) = headless_device()?;
let mut renderer = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);

let colors = parse_ldconfig(&std::fs::read_to_string("ldraw/LDConfig.ldr").map_err(|e| e.to_string())?);
let mut library = FileResolver::new(DirSource::new("ldraw"));
let text = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
let model = build_model_from_text(&mut library, text, Default::default())?;
let scene = renderer.build_scene(&mut GeometryBuilder::new(library, colors.clone()), &colors, &model)?;

let (lo, hi) = scene.bounds().ok_or("empty model")?;
let camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
let view = View { scene: &scene, camera: &camera, rect: None, backdrop: scene.backdrop() };
let rgba = renderer.render_to_rgba((800, 600), [0.1, 0.1, 0.12], &[view])?;
assert_eq!(rgba.len(), 800 * 600 * 4);
# Ok::<(), String>(())
```

In a window, call `render` with the surface's texture view. In a browser, where nothing may block, use `render_to_rgba_start` and `poll` the `PendingPicture`.

## What a renderer holds

| Call | Effect |
|---|---|
| `build_scene` | Uploads a model: one mesh per part and colour class, one instance per placement |
| `Scene::set_step`, `set_edges`, `set_conditional` | What of the model is shown |
| `Scene::set_transform`, `set_parts` | Moves the model, or each of its parts |
| `set_stage` | The setting (`None`: plain background) |
| `set_environment` | An HDR panorama as sky and lighting (`decode_hdr` reads the file) |
| `set_dof`, `set_stereo` | Depth of field; stereo side by side, crossed or anaglyph |
| `stats`, `gpu_memory` | Draw calls, triangles, bytes |

Several `View`s in one call share the target: split screens and multi-angle shots.

## Shaders

WGSL files next to the sources: `shader.wgsl` (bricks), `stage.wgsl` (sky, ground, props), `compose.wgsl` (compositions and transitions), `outline.wgsl`, `post_dof.wgsl`, `post_anaglyph.wgsl`. The renderer runs on WebGPU and falls back to WebGL2 in browsers.
