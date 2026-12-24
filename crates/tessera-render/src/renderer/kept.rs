//! The last picture drawn, kept: a window redrawn because its panels changed shows the same 3D view, which is then
//! copied instead of drawn again.

use super::*;
use std::time::Duration;
use web_time::Instant;

const COPY: &str = "
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var smooth_: sampler;

struct Out {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0), vec2<f32>(p.x, 1.0 - p.y));
}

@fragment
fn fs(v: Out) -> @location(0) vec4<f32> {
    return textureSample(picture, smooth_, v.uv);
}
";

/// Once a view stops moving, how long before its picture is drawn in full again.
const SETTLE: Duration = Duration::from_millis(200);

/// How a window's picture is drawn. Captures, videos and the notice are always drawn in full.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PictureQuality {
    pub antialias: bool,
    /// The size of the picture drawn, as a fraction of the window's (it is stretched to fit; above 1 it is shrunk to fit: super-sampling).
    pub scale: f32,
    /// While the view moves: half the size at most, and no edge lines.
    pub lighten_in_motion: bool,
}

impl Default for PictureQuality {
    fn default() -> Self {
        PictureQuality { antialias: true, scale: 1.0, lighten_in_motion: false }
    }
}

pub(super) struct Kept {
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    size: (u32, u32),
    view: wgpu::TextureView,
    bind: wgpu::BindGroup,
    /// Everything the picture was drawn from; empty before the first one.
    of: String,
    changed_at: Option<Instant>,
    /// The picture is the light one of a moving view.
    light: bool,
}

fn picture(device: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32), pipeline: &wgpu::RenderPipeline, sampler: &wgpu::Sampler) -> (wgpu::TextureView, wgpu::BindGroup) {
    let view = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("kept picture"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("kept picture"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) }],
    });
    (view, bind)
}

impl Kept {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) -> Kept {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("kept picture"), source: wgpu::ShaderSource::Wgsl(COPY.into()) });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("kept picture"),
            layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), targets: &[Some(format.into())], compilation_options: Default::default() }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("kept picture"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let (view, bind) = picture(device, format, size, &pipeline, &sampler);
        Kept { pipeline, sampler, size, view, bind, of: String::new(), changed_at: None, light: false }
    }
}

impl Renderer {
    /// How [`Renderer::render_kept`] draws from now on.
    pub fn set_picture_quality(&mut self, quality: PictureQuality) {
        self.quality = quality;
    }

    /// Draws the faces green on their front and red on their back (the BFC check) instead of in their colour.
    pub fn set_bfc_view(&mut self, on: bool) {
        self.set_look(if on { Look::Bfc } else { Look::Color });
    }

    /// How the surfaces of the model are drawn from now on (the lines and the setting are not touched).
    pub fn set_look(&self, look: Look) {
        self.look.store(look as u32, std::sync::atomic::Ordering::Relaxed);
    }

    /// The colour of the clay look (0xRRGGBB), from now on.
    pub fn set_clay_color(&self, rgb: u32) {
        self.clay.store(rgb & 0xff_ffff, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn clay_color(&self) -> u32 {
        self.clay.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn look(&self) -> Look {
        Look::from_number(self.look.load(std::sync::atomic::Ordering::Relaxed) as f64)
    }

    /// When the picture shown is the light one of a moving view: how long before asking for it again gives the full one.
    pub fn picture_settles_in(&self) -> Option<Duration> {
        let kept = self.kept.as_ref().filter(|k| k.light)?;
        Some(kept.changed_at.map_or(Duration::ZERO, |at| SETTLE.saturating_sub(at.elapsed())))
    }

    /// [`Renderer::render_stereo`] for a window: when nothing the picture depends on has changed since the last call,
    /// the same picture is put in `target` without drawing it again. Returns whether it was drawn.
    pub fn render_kept(&mut self, target: &wgpu::TextureView, size: (u32, u32), background: [f64; 3], views: &[View], stereo: &Stereo) -> bool {
        let size = (size.0.max(1), size.1.max(1));
        let quality = self.quality;
        self.fit_ground_to(views);
        let mut kept = self.kept.take().unwrap_or_else(|| Kept::new(&self.device, self.format, size));
        let seen: Vec<_> = views.iter().map(|v| (v.scene.stamp(), v.camera, v.rect, v.backdrop)).collect();
        let of = format!("{:?}", (size, quality, background, self.look(), self.clay_color(), self.stage_revision, self.dof, &self.view_dofs, stereo, seen));
        let changed = of != kept.of;
        let settled = kept.changed_at.is_none_or(|at| at.elapsed() >= SETTLE);
        // one change on its own is drawn in full: it takes a second one soon after to be a movement
        let moving = quality.lighten_in_motion && changed && !kept.of.is_empty() && !settled;
        if changed {
            kept.changed_at = Some(Instant::now());
            kept.of = of;
        }
        let draw = changed || (kept.light && settled);
        if draw {
            let mut scale = if moving { quality.scale.min(0.5) } else { quality.scale }.clamp(0.1, 2.0);
            // above 100 % the picture is larger than the window: never larger than the device takes
            let room = self.device.limits().max_texture_dimension_2d as f32 / size.0.max(size.1) as f32;
            scale = scale.min(room.max(1.0));
            let small = (((size.0 as f32 * scale).round() as u32).max(1), ((size.1 as f32 * scale).round() as u32).max(1));
            if kept.size != small {
                let (view, bind) = picture(&self.device, self.format, small, &kept.pipeline, &kept.sampler);
                (kept.view, kept.bind, kept.size) = (view, bind, small);
            }
            let (sx, sy) = (small.0 as f32 / size.0 as f32, small.1 as f32 / size.1 as f32);
            let views: Vec<View> = views.iter().map(|v| View { scene: v.scene, camera: v.camera, rect: v.rect.map(|[x, y, w, h]| [x * sx, y * sy, w * sx, h * sy]), backdrop: v.backdrop }).collect();
            // the depth of field reads a multisampled depth: it keeps its anti-aliasing
            let plain = !quality.antialias && self.dof.is_none() && self.view_dofs.iter().all(Option::is_none);
            if plain {
                self.swap_pipes();
            }
            self.lines_off = moving;
            self.render_stereo(&kept.view, small, background, &views, stereo);
            self.lines_off = false;
            if plain {
                self.swap_pipes();
            }
            kept.light = moving;
        }
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kept picture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&kept.pipeline);
            pass.set_bind_group(0, &kept.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
        self.kept = Some(kept);
        draw
    }

    /// Exchanges the full pipelines and the ones without anti-aliasing.
    fn swap_pipes(&mut self) {
        let other = match self.spare_pipes.take() {
            Some(p) => p,
            None => Pipes::new(&self.device, &self.shader, &self.globals_bgl, &self.draw_bgl, &self.stage_shared, self.format, 1),
        };
        self.spare_pipes = Some(std::mem::replace(&mut self.pipes, other));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (160, 120);

    fn scene(r: &mut Renderer) -> Scene {
        // a brick of its own, so no library is needed
        let text = "0 FILE m.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 b.dat\n0 STEP\n1 1 60 -40 0 1 0 0 0 1 0 0 0 1 b.dat\n0 FILE b.dat\n0 BFC CERTIFY CCW\n4 16 -20 0 -20 20 0 -20 20 0 20 -20 0 20\n4 16 -20 -24 -20 -20 -24 20 20 -24 20 20 -24 -20\n4 16 -20 0 -20 -20 -24 -20 20 -24 -20 20 0 -20\n";
        let mut builder = GeometryBuilder::new(tessera_core::FileResolver::new(tessera_core::MemSource::new()), ColorTable::default());
        let model = tessera_core::build_model_from_text(builder.resolver_mut(), text, Default::default()).unwrap();
        r.build_scene(&mut builder, &ColorTable::default(), &model).unwrap()
    }

    /// What `render_kept` shows, and whether it had to draw it.
    fn shown(r: &mut Renderer, scene: &Scene, camera: &Camera) -> (Vec<u8>, bool) {
        let mut drawn = false;
        let pending = r.picture_start(SIZE, |r, target, size| {
            let views = [View { scene, camera, rect: None, backdrop: scene.backdrop() }];
            drawn = r.render_kept(target, size, [0.1; 3], &views, &Stereo::default());
        });
        (pending.wait(r.device()).unwrap(), drawn)
    }

    fn drawn_anew(r: &mut Renderer, scene: &Scene, camera: &Camera) -> Vec<u8> {
        r.render_to_rgba(SIZE, [0.1; 3], &[View { scene, camera, rect: None, backdrop: scene.backdrop() }]).unwrap()
    }

    #[test]
    fn the_picture_is_kept_until_what_it_shows_changes() {
        let Ok((device, queue)) = headless_device() else { return };
        let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut s = scene(&mut r);
        let (lo, hi) = s.bounds().unwrap();
        let mut camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        camera.pitch = 0.7;
        let check = |r: &mut Renderer, s: &Scene, camera: &Camera, changed: bool, what: &str| {
            let (picture, drawn) = shown(r, s, camera);
            assert_eq!(drawn, changed, "{what}");
            assert_eq!(picture, drawn_anew(r, s, camera), "{what}: not what drawing it gives");
        };
        check(&mut r, &s, &camera, true, "first time");
        check(&mut r, &s, &camera, false, "again");
        camera.yaw += 0.6;
        check(&mut r, &s, &camera, true, "the camera turned");
        s.set_step(Some(1));
        check(&mut r, &s, &camera, true, "a build step");
        s.set_step(Some(1));
        s.set_edges(true);
        check(&mut r, &s, &camera, false, "the same step and lines again");
        s.set_edges(false);
        check(&mut r, &s, &camera, true, "edges off");
        s.set_transform(r.queue(), glam::Mat4::from_translation(Vec3::new(30.0, 0.0, 0.0)));
        check(&mut r, &s, &camera, true, "the model moved");
        s.set_parts(r.queue(), glam::Mat4::IDENTITY, &[(0, glam::Mat4::from_translation(Vec3::new(0.0, 50.0, 0.0)))]);
        check(&mut r, &s, &camera, true, "one part moved");
        let other = scene(&mut r);
        check(&mut r, &other, &camera, true, "another scene");
    }

    /// The four looks draw four different pictures, with the setting and without, and the kept picture follows a change of look.
    #[test]
    fn each_look_draws_its_own_picture() {
        let Ok((device, queue)) = headless_device() else {
            eprintln!("no GPU: the looks are not checked");
            return;
        };
        let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let s = scene(&mut r);
        let (lo, hi) = s.bounds().unwrap();
        let mut camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        camera.pitch = 0.7;
        for staged in [false, true] {
            if staged {
                let state = tessera_stage::preset("plateau").unwrap();
                let ctx = tessera_stage::ModelContext { ground_y: lo.y as f64, center: [0.0; 3], radius: (hi - lo).length() as f64 * 0.5, ..Default::default() };
                r.set_stage(Some((&state, &ctx)));
            }
            let pictures: Vec<Vec<u8>> = Look::ALL
                .iter()
                .map(|&look| {
                    r.set_look(look);
                    let (kept, drawn) = shown(&mut r, &s, &camera);
                    assert!(drawn, "{look:?} (staged: {staged}): a change of look is drawn");
                    assert_eq!(kept, drawn_anew(&mut r, &s, &camera), "{look:?}: the kept picture is the drawn one");
                    kept
                })
                .collect();
            // TESSERA_DUMP=<folder>: the pictures, to look at
            if let Some(dir) = std::env::var_os("TESSERA_DUMP") {
                for (look, px) in Look::ALL.iter().zip(&pictures) {
                    let mut png = std::io::Cursor::new(Vec::new());
                    image::write_buffer_with_format(&mut png, px, SIZE.0, SIZE.1, image::ColorType::Rgba8, image::ImageFormat::Png).unwrap();
                    std::fs::write(std::path::Path::new(&dir).join(format!("look-{look:?}-{staged}.png")), png.into_inner()).unwrap();
                }
            }
            for i in 0..4 {
                for j in i + 1..4 {
                    assert_ne!(pictures[i], pictures[j], "{:?} and {:?} look the same (staged: {staged})", Look::ALL[i], Look::ALL[j]);
                }
            }
            // BFC: green or red, never blue, where the model is
            let bfc = &pictures[2];
            let tinted = bfc.chunks(4).filter(|p| p[1] > p[2].saturating_add(40) || p[0] > p[2].saturating_add(40)).count();
            assert!(tinted > 100, "BFC draws green and red faces (staged: {staged}): {tinted}");
        }
        r.set_look(Look::Color);
    }

    /// The sun's map is only drawn again when what casts a shadow changed: the picture must be the one a renderer
    /// that never drew anything gives.
    #[test]
    fn the_shadows_follow_what_casts_them() {
        let Ok((device, queue)) = headless_device() else { return };
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut r = Renderer::new(device.clone(), queue.clone(), format);
        let mut s = scene(&mut r);
        let (lo, hi) = s.bounds().unwrap();
        let mut camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        camera.pitch = 0.9;
        let state = tessera_stage::preset("plateau").unwrap();
        let ctx = tessera_stage::ModelContext { ground_y: lo.y as f64, center: [0.0; 3], radius: (hi - lo).length() as f64 * 0.5, ..Default::default() };
        r.set_stage(Some((&state, &ctx)));
        let first = drawn_anew(&mut r, &s, &camera);
        assert_eq!(first, drawn_anew(&mut r, &s, &camera), "the map kept");
        let move_it = glam::Mat4::from_translation(Vec3::new(40.0, 30.0, 10.0));
        for (what, change) in [("moved", 0), ("a build step", 1), ("the camera", 2)] {
            match change {
                0 => s.set_transform(r.queue(), move_it),
                1 => s.set_step(Some(1)),
                _ => camera.yaw += 0.8,
            }
            let kept = drawn_anew(&mut r, &s, &camera);
            let mut fresh = Renderer::new(device.clone(), queue.clone(), format);
            let mut again = scene(&mut fresh);
            again.set_transform(fresh.queue(), move_it);
            if change > 0 {
                again.set_step(Some(1));
            }
            fresh.set_stage(Some((&state, &ctx)));
            assert!(kept == drawn_anew(&mut fresh, &again, &camera), "{what}");
        }
    }

    fn staged(r: &mut Renderer, scene: &Scene) -> Camera {
        let (lo, hi) = scene.bounds().unwrap();
        let state = tessera_stage::preset("plateau").unwrap();
        let ctx = tessera_stage::ModelContext { ground_y: lo.y as f64, center: [0.0; 3], radius: (hi - lo).length() as f64 * 0.5, ..Default::default() };
        r.set_stage(Some((&state, &ctx)));
        let mut camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        camera.pitch = 0.7;
        camera
    }

    #[test]
    fn a_lighter_picture_never_reaches_the_captures() {
        let Ok((device, queue)) = headless_device() else { return };
        let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let s = scene(&mut r);
        let camera = staged(&mut r, &s);
        let full = drawn_anew(&mut r, &s, &camera);
        let differs = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a != b).count();
        for quality in [PictureQuality { antialias: false, ..Default::default() }, PictureQuality { scale: 0.5, ..Default::default() }, PictureQuality { antialias: false, scale: 0.75, lighten_in_motion: true }] {
            r.set_picture_quality(quality);
            let (picture, drawn) = shown(&mut r, &s, &camera);
            assert!(drawn, "a new quality is drawn: {quality:?}");
            let changed = differs(&picture, &full);
            assert!(changed > 0 && changed < full.len() / 3, "{quality:?}: lighter but the same view ({changed} bytes of {})", full.len());
            assert!(drawn_anew(&mut r, &s, &camera) == full, "{quality:?}: a capture is drawn in full");
        }
        r.set_picture_quality(PictureQuality::default());
        assert!(shown(&mut r, &s, &camera).0 == full, "back to full");
    }

    #[test]
    fn a_moving_view_is_light_then_sharp_once_it_stops() {
        let Ok((device, queue)) = headless_device() else { return };
        let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let s = scene(&mut r);
        let mut camera = staged(&mut r, &s);
        r.set_picture_quality(PictureQuality { lighten_in_motion: true, ..Default::default() });
        shown(&mut r, &s, &camera);
        assert!(r.picture_settles_in().is_none(), "the first picture is full");
        camera.yaw += 0.1;
        let (light, _) = shown(&mut r, &s, &camera);
        assert!(r.picture_settles_in().is_some(), "a change right after another is a movement");
        std::thread::sleep(SETTLE);
        let (sharp, drawn) = shown(&mut r, &s, &camera);
        assert!(drawn && r.picture_settles_in().is_none());
        assert!(sharp != light && sharp == drawn_anew(&mut r, &s, &camera));
        std::thread::sleep(SETTLE);
        camera.yaw += 0.1;
        shown(&mut r, &s, &camera);
        assert!(r.picture_settles_in().is_none(), "one change on its own is drawn in full");
    }
}
