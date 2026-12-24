//! What happens after the brick pass: depth of field, and the pictures of stereoscopy.
//!
//! Both cost nothing while off: the extra textures, pipelines and passes only exist once used.

use crate::camera::Camera;

/// Depth of field: what is not at the focus distance is blurred.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dof {
    /// The distance in focus, as a fraction of each view camera's distance to its target (1 = what
    /// the camera orbits is sharp).
    pub focus: f32,
    /// The blur radius, in pixels of a 1080-pixel-high view, of a point twice as far as the focus
    /// (a larger value is a wider aperture).
    pub aperture: f32,
}

impl Default for Dof {
    fn default() -> Self {
        Dof { focus: 1.0, aperture: 18.0 }
    }
}

/// How the two eyes' pictures are put on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StereoMode {
    #[default]
    Off,
    /// Left eye on the left half, right eye on the right half (3D screens, VR viewers for a phone).
    SideBySide,
    /// The halves swapped, for cross-eyed viewing without any device.
    Crossed,
    /// Red / cyan glasses.
    Anaglyph,
}

impl StereoMode {
    pub const ALL: [StereoMode; 4] = [StereoMode::Off, StereoMode::SideBySide, StereoMode::Crossed, StereoMode::Anaglyph];
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stereo {
    pub mode: StereoMode,
    /// The distance between the eyes, as a fraction of the camera's distance to its target. The
    /// eyes converge on the target.
    pub separation: f32,
}

impl Default for Stereo {
    fn default() -> Self {
        Stereo { mode: StereoMode::Off, separation: 0.035 }
    }
}

/// The eye cameras of a view camera: (left, right).
pub fn eyes(camera: &Camera, separation: f32) -> (Camera, Camera) {
    (camera.eye_camera(-1.0, separation), camera.eye_camera(1.0, separation))
}

/// The rectangles of the two halves of `rect` (x, y, w, h): (left half, right half).
pub fn halves(rect: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    let w = (rect[2] / 2.0).floor();
    ([rect[0], rect[1], w, rect[3]], [rect[0] + w, rect[1], w, rect[3]])
}

/// What one DOF draw needs for one view.
pub(crate) struct DofItem {
    pub rect: [f32; 4],
    pub near: f32,
    pub far: f32,
    pub focus: f32,
    pub aperture: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct DofUniform {
    rect: [f32; 4],
    near: f32,
    far: f32,
    focus: f32,
    aperture: f32,
    max_radius: f32,
    _pad: [f32; 3],
}

pub(crate) struct Post {
    format: wgpu::TextureFormat,
    dof_bgl: wgpu::BindGroupLayout,
    dof_pipe: wgpu::RenderPipeline,
    ana_bgl: wgpu::BindGroupLayout,
    ana_pipe: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    stride: u32,
    size: (u32, u32),
    /// The brick pass's picture, when it is to be blurred.
    pub scene: Option<wgpu::TextureView>,
    /// The two eyes of an anaglyph.
    pub eyes: Option<(wgpu::TextureView, wgpu::TextureView)>,
}

const MAX_ITEMS: u64 = 16;

fn pipeline(device: &wgpu::Device, label: &str, source: &str, fs: &str, bgl: &wgpu::BindGroupLayout, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(source.into()) });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &[Some(bgl)], immediate_size: 0 });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn texture_entry(binding: u32, multisampled_depth: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: if multisampled_depth { wgpu::TextureSampleType::Depth } else { wgpu::TextureSampleType::Float { filterable: false } },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: multisampled_depth,
        },
        count: None,
    }
}

impl Post {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Post {
        let dof_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("dof"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<DofUniform>() as u64),
                    },
                    count: None,
                },
                texture_entry(1, false),
                texture_entry(2, true),
            ],
        });
        let ana_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("anaglyph"), entries: &[texture_entry(0, false), texture_entry(1, false)] });
        let dof_pipe = pipeline(device, "dof", include_str!("post_dof.wgsl"), "fs_dof", &dof_bgl, format);
        let ana_pipe = pipeline(device, "anaglyph", include_str!("post_anaglyph.wgsl"), "fs_anaglyph", &ana_bgl, format);
        let align = device.limits().min_uniform_buffer_offset_alignment;
        let stride = (std::mem::size_of::<DofUniform>() as u32).div_ceil(align) * align;
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("dof params"), size: stride as u64 * MAX_ITEMS, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Post { format, dof_bgl, dof_pipe, ana_bgl, ana_pipe, ubuf, stride, size: (0, 0), scene: None, eyes: None }
    }

    fn make(&self, device: &wgpu::Device, size: (u32, u32), label: &str) -> wgpu::TextureView {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
    }

    fn resize(&mut self, size: (u32, u32)) {
        if self.size != size {
            self.size = size;
            self.scene = None;
            self.eyes = None;
        }
    }

    /// The picture the brick pass resolves into when it is to be blurred.
    pub fn scene_view(&mut self, device: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
        self.resize(size);
        if self.scene.is_none() {
            self.scene = Some(self.make(device, size, "dof scene"));
        }
        self.scene.clone().unwrap()
    }

    /// The two pictures of an anaglyph: (left, right).
    pub fn eye_views(&mut self, device: &wgpu::Device, size: (u32, u32)) -> (wgpu::TextureView, wgpu::TextureView) {
        self.resize(size);
        if self.eyes.is_none() {
            self.eyes = Some((self.make(device, size, "left eye"), self.make(device, size, "right eye")));
        }
        self.eyes.clone().unwrap()
    }

    /// Blurs the scene picture into `target`, one rectangle per view; `depth` is the brick pass's
    /// multisampled depth (its first sample is read). What lies outside the rectangles is the background.
    pub fn dof_pass(&self, device: &wgpu::Device, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, depth: &wgpu::TextureView, background: [f64; 3], size: (u32, u32), items: &[DofItem]) {
        let Some(scene) = &self.scene else { return };
        let items = &items[..items.len().min(MAX_ITEMS as usize)];
        let mut bytes = vec![0u8; self.stride as usize * items.len().max(1)];
        for (k, it) in items.iter().enumerate() {
            // The radius scales with the view's height so a capture looks like the screen; no disc
            // wider than a fraction of the view, to keep the gather cheap.
            let scale = it.rect[3] / 1080.0;
            let u = DofUniform { rect: it.rect, near: it.near, far: it.far, focus: it.focus, aperture: it.aperture * scale, max_radius: (28.0 * scale).max(4.0), _pad: [0.0; 3] };
            let at = k * self.stride as usize;
            bytes[at..at + std::mem::size_of::<DofUniform>()].copy_from_slice(bytemuck::bytes_of(&u));
        }
        queue.write_buffer(&self.ubuf, 0, &bytes);
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("dof"),
            layout: &self.dof_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.ubuf, offset: 0, size: wgpu::BufferSize::new(std::mem::size_of::<DofUniform>() as u64) }) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(scene) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(depth) },
            ],
        });
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("depth of field"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: background[0], g: background[1], b: background[2], a: 1.0 }), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.dof_pipe);
        for (k, it) in items.iter().enumerate() {
            let r = it.rect;
            let (x, y) = (r[0].clamp(0.0, size.0 as f32 - 1.0), r[1].clamp(0.0, size.1 as f32 - 1.0));
            let (w, h) = (r[2].clamp(1.0, size.0 as f32 - x), r[3].clamp(1.0, size.1 as f32 - y));
            pass.set_viewport(x, y, w, h, 0.0, 1.0);
            pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
            pass.set_bind_group(0, &bg, &[(k as u32) * self.stride]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Puts the two eye pictures into `target` as a red / cyan anaglyph.
    pub fn anaglyph_pass(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        let Some((left, right)) = &self.eyes else { return };
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("anaglyph"),
            layout: &self.ana_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(left) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(right) }],
        });
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("anaglyph"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.ana_pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn the_halves_tile_the_rectangle() {
        let (l, r) = halves([10.0, 20.0, 801.0, 400.0]);
        assert_eq!(l, [10.0, 20.0, 400.0, 400.0]);
        assert_eq!(r, [410.0, 20.0, 400.0, 400.0]);
    }

    #[test]
    fn the_eyes_straddle_the_camera_and_the_target_plane_has_no_parallax() {
        let c = Camera::fit(Vec3::new(1.0, 2.0, 3.0), 100.0);
        let (l, r) = eyes(&c, 0.05);
        assert!(((l.eye() - r.eye()).length() - 0.05 * c.distance).abs() < 1e-3 * c.distance);
        assert!(((l.eye() + r.eye()) * 0.5 - c.eye()).length() < 1e-3 * c.distance, "the camera is between the eyes");
        assert!((r.eye() - l.eye()).dot(c.right()) > 0.0, "the right eye is on the right");
        // the target lands on the same screen position for both eyes, a nearer point does not
        let at = |cam: &Camera, p: Vec3| {
            let v = cam.view_proj(1.5) * p.extend(1.0);
            (v.x / v.w, v.y / v.w)
        };
        let (a, b) = (at(&l, c.target), at(&r, c.target));
        assert!((a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4, "{a:?} {b:?}");
        let near = c.target + (c.eye() - c.target) * 0.3;
        assert!((at(&l, near).0 - at(&r, near).0).abs() > 1e-3, "a point in front of the target has parallax");
    }

    #[test]
    fn looking_straight_down_the_eyes_stay_side_by_side() {
        let mut c = Camera::fit(Vec3::ZERO, 100.0);
        c.pitch = 89f32.to_radians();
        let (l, r) = eyes(&c, 0.05);
        let m = l.view_proj(1.0).to_cols_array().iter().chain(r.view_proj(1.0).to_cols_array().iter()).all(|x| x.is_finite());
        assert!(m, "no NaN from the poles");
        // the eyes differ along the camera's right and nothing else
        let d = r.eye() - l.eye();
        assert!(d.y.abs() < 1e-3 && (d.normalize() - c.right()).length() < 1e-4, "{d:?}");
        // the picture of the target is the same up and down: no vertical parallax
        let at = |cam: &Camera| {
            let v = cam.view_proj(1.0) * (Vec3::new(5.0, 3.0, 5.0)).extend(1.0);
            v.y / v.w
        };
        assert!((at(&l) - at(&r)).abs() < 1e-4, "no vertical parallax");
    }
}
