//! The selected parts outlined in the editor's amber, keeping their own colours: drawn over a
//! picture already rendered, only when asked for.

use super::{linear_rgba, Renderer, Scene, DEPTH};
use crate::camera::Camera;
use wgpu::util::DeviceExt;

const MASK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const AMBER: u32 = 0xFFB300;
const RIM: u32 = 0x14151A;

/// What to outline, in one view.
pub struct Outline<'a> {
    /// Everything in the view: what is behind it gets a faint line.
    pub occluders: &'a [&'a Scene],
    pub selected: &'a Scene,
    /// The part (also in `selected`) drawn with a heavier line.
    pub primary: &'a Scene,
    pub camera: &'a Camera,
    /// x, y, width, height in pixels, as for the view; `None` = the whole target.
    pub rect: Option<[f32; 4]>,
    /// Pixels per logical point: the line has the same thickness on every screen.
    pub scale: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [f32; 16],
    rect: [f32; 4],
    color: [f32; 4],
    rim: [f32; 4],
    widths: [f32; 4],
}

struct Maps {
    size: (u32, u32),
    mask: wgpu::TextureView,
    mask_bg: wgpu::BindGroup,
    /// Depth among the selected parts, and of everything.
    own_depth: wgpu::TextureView,
    all_depth: wgpu::TextureView,
}

pub(super) struct OutlinePass {
    uniforms_bgl: wgpu::BindGroupLayout,
    mask_bgl: wgpu::BindGroupLayout,
    depth_only: wgpu::RenderPipeline,
    mask: wgpu::RenderPipeline,
    mask_primary: wgpu::RenderPipeline,
    seen: wgpu::RenderPipeline,
    line: wgpu::RenderPipeline,
    maps: Option<Maps>,
}

impl OutlinePass {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> OutlinePass {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("outline shader"), source: wgpu::ShaderSource::Wgsl(include_str!("outline.wgsl").into()) });
        let uniforms_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("outline uniforms"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let mask_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("outline mask"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }],
        });
        let geometry = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("outline geometry"), bind_group_layouts: &[Some(&uniforms_bgl)], immediate_size: 0 });
        let screen = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("outline screen"), bind_group_layouts: &[Some(&uniforms_bgl), Some(&mask_bgl)], immediate_size: 0 });
        let part_attrs = wgpu::vertex_attr_array![0 => Float32x3];
        let inst_attrs = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
        let buffers = [
            Some(wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &part_attrs }),
            Some(wgpu::VertexBufferLayout { array_stride: 64, step_mode: wgpu::VertexStepMode::Instance, attributes: &inst_attrs }),
        ];
        // `fs`: none for the depth alone. `write`: the depth is written, else only tested.
        let make = |label: &str, fs: Option<(&str, wgpu::ColorWrites)>, write: bool| {
            let targets = [Some(wgpu::ColorTargetState { format: MASK, blend: None, write_mask: fs.map_or(wgpu::ColorWrites::ALL, |f| f.1) })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&geometry),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_mask"), compilation_options: Default::default(), buffers: &buffers },
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: fs.map(|f| wgpu::FragmentState { module: &shader, entry_point: Some(f.0), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None,
                cache: None,
            })
        };
        let line = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("outline line"),
            layout: Some(&screen),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        OutlinePass {
            depth_only: make("outline depth", None, true),
            mask: make("outline mask", Some(("fs_mask", wgpu::ColorWrites::ALL)), true),
            mask_primary: make("outline primary", Some(("fs_mask_primary", wgpu::ColorWrites::ALL)), true),
            seen: make("outline seen", Some(("fs_seen", wgpu::ColorWrites::BLUE)), false),
            line,
            uniforms_bgl,
            mask_bgl,
            maps: None,
        }
    }

    fn ensure_maps(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.maps.as_ref().is_some_and(|m| m.size == size) {
            return;
        }
        let make = |label: &str, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let mask = make("outline mask", MASK, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let mask_bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("outline mask"), layout: &self.mask_bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&mask) }] });
        let own_depth = make("outline own depth", DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let all_depth = make("outline all depth", DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT);
        self.maps = Some(Maps { size, mask, mask_bg, own_depth, all_depth });
    }
}

/// The faces of a scene, positions and instances only. `solid_only`: see-through faces hide nothing.
fn draw_faces(pass: &mut wgpu::RenderPass, scene: &Scene, solid_only: bool) {
    let blend: &[_] = if solid_only { &[] } else { &scene.blend };
    for d in scene.opaque.iter().chain(blend) {
        let n = scene.counts[d.group];
        if n == 0 {
            continue;
        }
        pass.set_vertex_buffer(0, d.vbuf.slice(..));
        pass.set_vertex_buffer(1, scene.inst[d.group].slice(..));
        pass.draw(0..d.verts, 0..n);
    }
}

impl Renderer {
    /// Draws the outline of `o.selected` over `target` (of the renderer's format and of `size`),
    /// after [`Renderer::render`] drew the picture. Does nothing when nothing is selected.
    pub fn outline(&mut self, target: &wgpu::TextureView, size: (u32, u32), o: &Outline) {
        if o.selected.opaque.is_empty() && o.selected.blend.is_empty() {
            return;
        }
        let size = (size.0.max(1), size.1.max(1));
        let [x, y, w, h] = o.rect.unwrap_or([0.0, 0.0, size.0 as f32, size.1 as f32]);
        let (x, y) = (x.clamp(0.0, size.0 as f32 - 1.0), y.clamp(0.0, size.1 as f32 - 1.0));
        let rect = [x, y, w.clamp(1.0, size.0 as f32 - x), h.clamp(1.0, size.1 as f32 - y)];
        let view_proj = o.camera.view_proj_covering(rect[2] / rect[3], self.stage_reach(o.camera));
        let srgb = self.format.is_srgb();
        let color = |v: u32, a: f32| if srgb { linear_rgba(v, a) } else { [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, a] };
        let scale = o.scale.clamp(1.0, 3.0);
        let uniforms = Uniforms { view_proj: view_proj.to_cols_array(), rect, color: color(AMBER, 1.0), rim: color(RIM, 0.7), widths: [1.8 * scale, 2.6 * scale, 1.0 * scale, 0.0] };
        if self.outline.is_none() {
            self.outline = Some(OutlinePass::new(&self.device, self.format));
        }
        let Some(p) = self.outline.as_mut() else { return };
        p.ensure_maps(&self.device, size);
        let Some(maps) = &p.maps else { return };
        let buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("outline uniforms"), contents: bytemuck::bytes_of(&uniforms), usage: wgpu::BufferUsages::UNIFORM });
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("outline uniforms"), layout: &p.uniforms_bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }] });
        let mut enc = self.device.create_command_encoder(&Default::default());
        // 1: the depth of everything. 2: the selected parts among themselves. 3: which of them show.
        for step in 0..3 {
            let color = [Some(wgpu::RenderPassColorAttachment {
                view: &maps.mask,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: if step == 1 { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
            })];
            let color: &[_] = if step == 0 { &[] } else { &color };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("outline mask pass"),
                color_attachments: color,
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: if step == 1 { &maps.own_depth } else { &maps.all_depth },
                    depth_ops: Some(wgpu::Operations { load: if step == 2 { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(1.0) }, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_viewport(rect[0], rect[1], rect[2], rect[3], 0.0, 1.0);
            pass.set_scissor_rect(rect[0] as u32, rect[1] as u32, rect[2] as u32, rect[3] as u32);
            pass.set_bind_group(0, &bg, &[]);
            match step {
                0 => {
                    pass.set_pipeline(&p.depth_only);
                    for scene in o.occluders {
                        draw_faces(&mut pass, scene, true);
                    }
                }
                1 => {
                    pass.set_pipeline(&p.mask);
                    draw_faces(&mut pass, o.selected, false);
                    pass.set_pipeline(&p.mask_primary);
                    draw_faces(&mut pass, o.primary, false);
                }
                _ => {
                    pass.set_pipeline(&p.seen);
                    draw_faces(&mut pass, o.selected, false);
                }
            }
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("outline line pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_scissor_rect(rect[0] as u32, rect[1] as u32, rect[2] as u32, rect[3] as u32);
            pass.set_pipeline(&p.line);
            pass.set_bind_group(0, &bg, &[]);
            pass.set_bind_group(1, &maps.mask_bg, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
    }
}
