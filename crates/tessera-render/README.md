# tessera-render

wgpu rendering of `tessera-core` models and of the settings of `tessera-stage`, on screen or off screen, natively and in the browser. Also composes building-instruction pages and writes them as PNG or PDF.

```rust,no_run
let (device, queue) = tessera_render::headless_device()?;
let renderer = tessera_render::Renderer::new(device, queue, tessera_render::wgpu::TextureFormat::Rgba8UnormSrgb);
# Ok::<(), String>(())
```

| Part | Contents |
|---|---|
| `renderer/` | Scenes, setting, passes, off-screen pictures |
| `stage_gpu/` | Textures, meshes and pipelines of a setting |
| `compose.rs`, `outline.rs`, `post.rs` | Multi-camera pictures, selection outline, depth of field and stereo |
| `notice_build/`, `notice_page/` | Instruction pages |
| `*.wgsl` | Shaders |

Guides: [Rendering](../../docs/RENDERING.md), [Instructions](../../docs/NOTICE.md).
