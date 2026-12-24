//! Multi-camera pictures. Each camera is drawn into a texture of its own at the size of the picture, then the layers of a
//! composition (outlines, soft edges, borders, grey-level masks) and the transition between two pictures are drawn from
//! those textures. A [`PicturePlan`] says what to draw at one instant; whoever has the scenes draws the cameras.

use crate::renderer::Renderer;
use wgpu::util::DeviceExt;

/// A grey-level mask.
#[derive(Debug, Clone, PartialEq)]
pub struct MaskPlane {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayerShape {
    #[default]
    Quad,
    Rect,
    Ellipse,
    Image,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlanLayer {
    /// Index in [`PicturePlan::cameras`].
    pub camera: usize,
    /// Top-left, top-right, bottom-right, bottom-left, as fractions of the picture.
    pub corners: [[f32; 2]; 4],
    pub shape: LayerShape,
    /// The camera's picture is moved to the layer's middle and shrunk to cover it, instead of being cut out where it is.
    pub fill: bool,
    pub opacity: f32,
    /// In pixels of a 1080-pixel-high picture.
    pub border: f32,
    pub border_color: u32,
    /// In pixels of a 1080-pixel-high picture.
    pub feather: f32,
    pub mask: Option<MaskPlane>,
    pub progress: f32,
    pub mask_soft: f32,
    pub invert: bool,
}

/// One picture: a camera alone, or layers over a colour.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanSide {
    Camera(usize),
    Layers { background: u32, layers: Vec<PlanLayer> },
}

/// How one picture gives way to another.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanTransition {
    /// 0 fade, 1 wipe, 2 iris, 3 push, 4 bands, 5 clock, 6 image.
    pub kind: u32,
    pub progress: f32,
    /// Degrees, clockwise from "up".
    pub angle: f32,
    pub softness: f32,
    pub edge: f32,
    pub edge_color: u32,
    pub mask: Option<MaskPlane>,
    pub invert: bool,
}

/// What to draw at one instant.
#[derive(Debug, Clone, PartialEq)]
pub struct PicturePlan {
    /// The ids of the cameras it uses (empty = the view camera), each drawn once.
    pub cameras: Vec<String>,
    pub to: PlanSide,
    /// The picture that is giving way, and how.
    pub from: Option<(PlanSide, PlanTransition)>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    frame: [f32; 4],
    c01: [f32; 4],
    c23: [f32; 4],
    color: [f32; 4],
    shape: [f32; 4],
    mask: [f32; 4],
    fit: [f32; 4],
}

pub(crate) struct Compositor {
    layout: wgpu::BindGroupLayout,
    layer: wgpu::RenderPipeline,
    mix: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    blank: wgpu::TextureView,
    size: (u32, u32),
    /// One per camera of the plan, then the two sides of a transition.
    cameras: Vec<wgpu::TextureView>,
    sides: Vec<wgpu::TextureView>,
}

fn make_texture(device: &wgpu::Device, size: (u32, u32), format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("compose"),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

impl Compositor {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Compositor {
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("compose"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Uniform>() as u64) },
                    count: None,
                },
                texture(1),
                texture(2),
                texture(3),
                wgpu::BindGroupLayoutEntry { binding: 4, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("compose"), source: wgpu::ShaderSource::Wgsl(include_str!("compose.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("compose"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = |entry: &str, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("compose"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(entry), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let layer = pipeline("fs_layer", Some(wgpu::BlendState::ALPHA_BLENDING));
        let mix = pipeline("fs_mix", None);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("compose"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let blank = make_texture(device, (1, 1), wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::TEXTURE_BINDING).create_view(&Default::default());
        Compositor { layout, layer, mix, sampler, blank, size: (0, 0), cameras: Vec::new(), sides: Vec::new() }
    }

    fn prepare(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32), cameras: usize, sides: usize) {
        if self.size != size {
            self.size = size;
            self.cameras.clear();
            self.sides.clear();
        }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        while self.cameras.len() < cameras {
            self.cameras.push(make_texture(device, size, format, usage).create_view(&Default::default()));
        }
        while self.sides.len() < sides {
            self.sides.push(make_texture(device, size, format, usage).create_view(&Default::default()));
        }
    }

    fn mask_view(&self, device: &wgpu::Device, queue: &wgpu::Queue, mask: Option<&MaskPlane>) -> wgpu::TextureView {
        let Some(m) = mask.filter(|m| m.width > 0 && m.height > 0 && m.pixels.len() == (m.width * m.height) as usize) else { return self.blank.clone() };
        device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("mask"),
                    size: wgpu::Extent3d { width: m.width, height: m.height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::R8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &m.pixels,
            )
            .create_view(&Default::default())
    }

    fn draw(&self, device: &wgpu::Device, pass: &mut wgpu::RenderPass, mix: bool, u: Uniform, a: &wgpu::TextureView, b: &wgpu::TextureView, mask: &wgpu::TextureView) {
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("compose"), contents: bytemuck::bytes_of(&u), usage: wgpu::BufferUsages::UNIFORM });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("compose"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(a) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(b) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(mask) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        pass.set_pipeline(if mix { &self.mix } else { &self.layer });
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn pass<'e>(enc: &'e mut wgpu::CommandEncoder, target: &wgpu::TextureView, clear: Option<[f64; 3]>, frame: [f32; 4]) -> wgpu::RenderPass<'e> {
    let load = match clear {
        Some(c) => wgpu::LoadOp::Clear(wgpu::Color { r: c[0], g: c[1], b: c[2], a: 1.0 }),
        None => wgpu::LoadOp::Load,
    };
    let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("compose"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    p.set_viewport(frame[0], frame[1], frame[2], frame[3], 0.0, 1.0);
    p.set_scissor_rect(frame[0] as u32, frame[1] as u32, frame[2] as u32, frame[3] as u32);
    p
}

fn rgb(color: u32, linear: bool) -> [f32; 4] {
    let ch = |s: u32| {
        let c = ((color >> s) & 0xff) as f32 / 255.0;
        if linear { crate::renderer::srgb_to_linear(c) } else { c }
    };
    [ch(16), ch(8), ch(0), 1.0]
}

fn layer_uniform(l: &PlanLayer, frame: [f32; 4], linear: bool) -> Uniform {
    let (w, h) = (frame[2], frame[3]);
    let mut c = l.corners.map(|p| [p[0] * w, p[1] * h]);
    let lo = [0, 1].map(|k| c.iter().map(|p| p[k]).fold(f32::MAX, f32::min));
    let hi = [0, 1].map(|k| c.iter().map(|p| p[k]).fold(f32::MIN, f32::max));
    if l.shape != LayerShape::Quad {
        c = [[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]];
    }
    // how much the camera's picture shrinks to just cover the layer
    let scale = ((hi[0] - lo[0]) / w).max((hi[1] - lo[1]) / h).clamp(0.01, 1.0);
    let px = h / 1080.0;
    let shape = match l.shape {
        LayerShape::Quad => 0.0,
        LayerShape::Rect => 1.0,
        LayerShape::Ellipse => 2.0,
        LayerShape::Image => 3.0,
    };
    Uniform {
        frame,
        c01: [c[0][0], c[0][1], c[1][0], c[1][1]],
        c23: [c[2][0], c[2][1], c[3][0], c[3][1]],
        color: rgb(l.border_color, linear),
        shape: [l.opacity.clamp(0.0, 1.0), l.border.max(0.0) * px, l.feather.max(0.0) * px, shape],
        mask: [l.progress.clamp(0.0, 1.0), l.mask_soft.clamp(0.0, 1.0), f32::from(l.invert), 0.0],
        fit: [scale, f32::from(l.fill), f32::from(l.fill && scale < 0.7), 0.0],
    }
}

impl Renderer {
    /// Draws `plan` into the `frame` rectangle (x, y, w, h in pixels) of `target`. `draw` renders camera `i` of the plan
    /// into a texture of the frame's size. `clear` paints the whole target first (what lies round the frame).
    pub fn render_picture(
        &mut self,
        target: &wgpu::TextureView,
        frame: [f32; 4],
        plan: &PicturePlan,
        clear: Option<[f64; 3]>,
        draw: &mut dyn FnMut(&mut Renderer, usize, &wgpu::TextureView, (u32, u32)),
    ) {
        let frame = [frame[0].max(0.0).floor(), frame[1].max(0.0).floor(), frame[2].max(1.0).floor(), frame[3].max(1.0).floor()];
        let size = (frame[2] as u32, frame[3] as u32);
        let (device, queue, format) = (self.device().clone(), self.queue().clone(), self.format());
        let mut comp = self.compositor.take().unwrap_or_else(|| Compositor::new(&device, format));
        comp.prepare(&device, format, size, plan.cameras.len(), if plan.from.is_some() { 2 } else { 0 });
        for (i, view) in comp.cameras.iter().enumerate().take(plan.cameras.len()) {
            draw(self, i, view, size);
        }
        let linear = format.is_srgb();
        let whole = [0.0, 0.0, frame[2], frame[3]];
        let mut enc = device.create_command_encoder(&Default::default());
        if let Some(c) = clear {
            drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("compose clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: c[0], g: c[1], b: c[2], a: 1.0 }), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            }));
        }
        // One side, into `into` over the rectangle `at`.
        let side = |enc: &mut wgpu::CommandEncoder, side: &PlanSide, into: &wgpu::TextureView, at: [f32; 4]| {
            let mut p = pass(enc, into, None, at);
            let solid = |color: u32| {
                let mut u = Uniform::zeroed_at(at);
                u.color = rgb(color, linear);
                u.mask = [0.0, 0.0, 0.0, 1.0];
                u
            };
            let full = |camera: usize| PlanLayer { camera, corners: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], shape: LayerShape::Quad, fill: false, opacity: 1.0, border: 0.0, border_color: 0, feather: 0.0, mask: None, progress: 1.0, mask_soft: 0.0, invert: false };
            let alone;
            let layers: &[PlanLayer] = match side {
                PlanSide::Camera(i) => {
                    alone = [full(*i)];
                    &alone
                }
                PlanSide::Layers { background, layers } => {
                    comp.draw(&device, &mut p, false, solid(*background), &comp.blank, &comp.blank, &comp.blank);
                    layers
                }
            };
            for l in layers {
                let Some(tex) = comp.cameras.get(l.camera) else { continue };
                let mask = comp.mask_view(&device, &queue, l.mask.as_ref());
                comp.draw(&device, &mut p, false, layer_uniform(l, at, linear), tex, tex, &mask);
            }
        };
        match &plan.from {
            None => side(&mut enc, &plan.to, target, frame),
            Some((from, tr)) => {
                // a side that is one camera is its texture; one made of layers is composed first
                let mut views = Vec::new();
                for (k, s) in [from, &plan.to].into_iter().enumerate() {
                    views.push(match s {
                        PlanSide::Camera(i) => comp.cameras.get(*i).cloned().unwrap_or_else(|| comp.sides[k].clone()),
                        PlanSide::Layers { .. } => {
                            side(&mut enc, s, &comp.sides[k], whole);
                            comp.sides[k].clone()
                        }
                    });
                }
                let mask = comp.mask_view(&device, &queue, tr.mask.as_ref());
                let mut u = Uniform::zeroed_at(frame);
                u.color = rgb(tr.edge_color, linear);
                u.shape = [tr.progress.clamp(0.0, 1.0), tr.angle.to_radians(), tr.softness.clamp(0.0, 1.0), tr.kind as f32];
                u.fit = [tr.edge.max(0.0) * frame[3] / 1080.0, 0.0, f32::from(tr.invert), 0.0];
                let mut p = pass(&mut enc, target, None, frame);
                comp.draw(&device, &mut p, true, u, &views[0], &views[1], &mask);
            }
        }
        queue.submit([enc.finish()]);
        self.compositor = Some(comp);
    }
}

impl Uniform {
    fn zeroed_at(frame: [f32; 4]) -> Uniform {
        Uniform { frame, ..bytemuck::Zeroable::zeroed() }
    }
}
