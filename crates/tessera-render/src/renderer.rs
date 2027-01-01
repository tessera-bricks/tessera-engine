use crate::camera::Camera;
use crate::post::{self, DofItem, Dof, Post, Stereo, StereoMode};
use crate::stage_gpu::{self, StageGpu, StagePipelines, StageShared, StageUniforms};
use crate::textured::{TexGpu, TexPipelines};
use tessera_stage::{ModelContext, StageState};
use tessera_core::colors::DEFAULT_COLOR;
use tessera_core::math::apply;
use tessera_core::{resolve_color, ColorTable, GeometryBuilder, GeometryGroup, ModelData, PartGeometry, ResolvedColor, Source, Surface};
use glam::Vec3;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use wgpu::util::DeviceExt;

#[path = "outline.rs"]
mod outline;
pub use outline::Outline;

mod scene;
#[cfg(test)]
use scene::placed_matrix;
mod staging;
mod draw;
mod kept;
pub use kept::PictureQuality;
mod capture;
pub use capture::PendingPicture;
#[cfg(not(target_arch = "wasm32"))]
pub use capture::headless_device;
mod lines;
pub use lines::{expand_conditional, Clip, conditional_visible};

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The sky is one triangle made from `vertex_index`: it reads no vertex data. A browser on desktop
/// OpenGL (WebGL2 on a Mac) still wants attribute 0 enabled to draw, and warns about the emulation
/// otherwise, so the sky pipelines declare one unused attribute at location 0 and the draw binds
/// [`SKY_DUMMY_BYTES`] bytes of nothing to it.
const SKY_DUMMY_ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];
const SKY_DUMMY_BYTES: u64 = 3 * 12;

pub(crate) fn sky_dummy_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &SKY_DUMMY_ATTRS }
}

/// The colour of the clay look unless another is chosen (0xRRGGBB): a light warm grey.
pub const DEFAULT_CLAY: u32 = 0xD9D5CC;

/// How the surfaces of a model are drawn. The number is what the shaders read (`clip.w`) and what the animation keys
/// (`model/look`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum Look {
    /// Each part in its colour.
    #[default]
    Color = 0,
    /// Every part in one light grey, as a clay model.
    Clay = 1,
    /// Green where a face shows its front, red where it shows its back (the winding, BFC).
    Bfc = 2,
    /// Flat faces, a tone of their own for each: the facets of round parts show.
    Facets = 3,
}

impl Look {
    pub const ALL: [Look; 4] = [Look::Color, Look::Clay, Look::Bfc, Look::Facets];

    /// The look an animated number stands for (rounded; anything out of range is the colour).
    pub fn from_number(n: f64) -> Look {
        match n.round() as i64 {
            1 => Look::Clay,
            2 => Look::Bfc,
            3 => Look::Facets,
            _ => Look::Color,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [f32; 16],
    inv_view_proj: [f32; 16],
    eye: [f32; 4],
    light: [f32; 4],
    ground: [f32; 4],
    /// x = 1 in the mirrored pass, y = height of the mirror plane.
    clip: [f32; 4],
    /// The view's rectangle in the target (pixels): x, y, width, height.
    rect: [f32; 4],
    /// The editor's floor ([`Placement`]): a point of its plane, its three axes (x, up, z), the footprint, the region of the grid
    /// (x min, z min, x max, z max in the plane's own coordinates) and: x = 1 for the editor's floor, y = draw the grid,
    /// z = tint the footprint.
    floor_origin: [f32; 4],
    floor_x: [f32; 4],
    floor_up: [f32; 4],
    floor_z: [f32; 4],
    floor_footprint: [f32; 4],
    floor_region: [f32; 4],
    floor_flags: [f32; 4],
    /// The colour of the clay look, linear.
    clay: [f32; 4],
}

/// Sky, ground and a soft shadow drawn behind a view's scene.
///
/// Everything is in the renderer's Y-up space (LDraw's Y is flipped on the way in).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Backdrop {
    /// Height of the ground plane.
    pub ground_y: f32,
    /// Where the shadow is centred (x, z).
    pub centre: [f32; 2],
    /// Size of the model: scales the shadow, the grid and the fog.
    pub radius: f32,
    /// The editor's floor instead of the sky and the ground: a plain background with a placement grid.
    pub placement: Option<Placement>,
}

/// The floor of the model editor: no sky, no landscape; a plain background, a grid of one line per stud (stronger every four)
/// on a plane, and a footprint tinted. The plane is the one the editor counts positions from (the world, the group being
/// edited, the reference part, the part itself), so it can be turned and tilted. Everything is in the renderer's space (LDU).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// A point of the plane, and its three axes: x, up (the plane's normal), z.
    pub origin: [f32; 3],
    pub x: [f32; 3],
    pub up: [f32; 3],
    pub z: [f32; 3],
    /// The footprint tinted, in the plane's own coordinates: x min, z min, x max, z max.
    pub footprint: [f32; 4],
    /// What the grid covers, in the same coordinates (rounded outwards to whole studs).
    pub region: [f32; 4],
    /// Draw the grid.
    pub grid: bool,
    /// Tint the footprint.
    pub tint: bool,
}

/// What the last [`Renderer::render`] call drew.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameStats {
    /// `draw` calls (the sky counts as one per view).
    pub draw_calls: u32,
    /// Triangles of the faces drawn, all instances counted.
    pub triangles: u64,
    /// Line segments drawn (edges and conditional lines, whether or not a conditional one ends up
    /// visible: the GPU decides that).
    pub segments: u64,
    /// Instances drawn, summed over the draws.
    pub instances: u64,
}

/// Vertex, instance and colour buffer bytes held on the GPU by this renderer (the render targets
/// and the driver's own overhead are not included).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuMemory {
    /// Flattened parts shared by every scene (never freed while the renderer lives).
    pub parts: u64,
    /// The scenes currently alive.
    pub scenes: u64,
}

/// GPU buffers of one flattened part: one vertex buffer per colour group.
struct PartGpu {
    faces: Vec<(i32, Arc<wgpu::Buffer>, u32)>,
    /// Smooth normals of each face group (same order, same layout as the positions).
    normals: Vec<Arc<wgpu::Buffer>>,
    /// The image of each face group that has one (same order).
    textures: Vec<Option<Arc<TexGpu>>>,
    edges: Vec<(i32, Arc<wgpu::Buffer>, u32)>,
    /// Conditional lines, expanded to two vertices per segment (see `expand_conditional`).
    cond: Vec<(i32, Arc<wgpu::Buffer>, u32)>,
    /// Local bounding box (LDraw space), for fitting the camera.
    min: [f64; 3],
    max: [f64; 3],
    /// Bytes of its buffers.
    bytes: u64,
}

/// `Draw` of the shaders.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct DrawUniform {
    color: [f32; 4],
    surface: [f32; 4],
}

impl DrawUniform {
    fn of(c: &ResolvedColor) -> DrawUniform {
        let s = Surface::of(c.finish);
        DrawUniform { color: linear_rgba(c.value, c.alpha), surface: [s.metalness, s.roughness, s.specular, 0.0] }
    }
}

struct Draw {
    vbuf: Arc<wgpu::Buffer>,
    /// Smooth normals, for the face draws.
    nbuf: Option<Arc<wgpu::Buffer>>,
    /// For textured faces: drawn with the textured pipelines.
    tex: Option<Arc<TexGpu>>,
    verts: u32,
    group: usize,
    /// Byte offset of this draw's `DrawUniform` in the uniform buffer.
    offset: u32,
}

/// One uploaded model: its instances, colours and display options. Cheap to keep many of them;
/// parts shared between scenes are uploaded once by the [`Renderer`].
pub struct Scene {
    /// Which scene, and how many times what it shows changed (see [`Scene::stamp`]).
    id: u64,
    changes: AtomicU64,
    inst: Vec<wgpu::Buffer>,
    /// The instance matrices as built (column-major, LDraw space), to put the model through a transform.
    base: Vec<Vec<f32>>,
    /// The world transform the instance buffers hold now (identity = as built).
    transform: std::sync::Mutex<[f32; 16]>,
    /// `PartInstance.id` of every instance, per group, to move parts one by one.
    ids: Vec<Vec<u32>>,
    /// What the instance buffers hold when parts have their own transform: a hash of those transforms (0 = none).
    parts_state: std::sync::Mutex<u64>,
    steps: Vec<Vec<u32>>,
    counts: Vec<u32>,
    opaque: Vec<Draw>,
    edges: Vec<Draw>,
    cond: Vec<Draw>,
    blend: Vec<Draw>,
    colors: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    bounds: Option<(Vec3, Vec3)>,
    /// Corners of every instance's local box (Y-up), for fitting the camera.
    corners: Vec<Vec3>,
    step: Option<u32>,
    show_edges: bool,
    show_cond: bool,
    /// The surfaces (triangles and quads); off leaves only the lines, for a wireframe look.
    show_faces: bool,
    /// Bytes of this scene's buffers, also counted in the renderer's shared tally.
    bytes: u64,
    tally: Arc<AtomicU64>,
}

/// One scene drawn with one camera into a rectangle of the target.
pub struct View<'a> {
    pub scene: &'a Scene,
    pub camera: &'a Camera,
    /// x, y, width, height in pixels; `None` = the whole target.
    pub rect: Option<[f32; 4]>,
    /// Sky and ground behind the scene; `None` = the flat background colour.
    pub backdrop: Option<Backdrop>,
}

/// Where the mirrored scene is drawn: multisampled colour and depth, and the single-sample result
/// the floor reads.
/// Most views that get their own mirror picture in one frame.
const MAX_MIRRORS: usize = 4;

struct ReflectionTarget {
    size: (u32, u32),
    samples: u32,
    /// The multisampled picture resolved into `resolve`; none with one sample.
    msaa: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    resolve: wgpu::TextureView,
}

struct Targets {
    size: (u32, u32),
    samples: u32,
    msaa: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    globals_bgl: wgpu::BindGroupLayout,
    /// One `Globals` per view, at `globals_stride` byte steps (dynamic offsets).
    globals: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    globals_cap: usize,
    globals_stride: u32,
    draw_bgl: wgpu::BindGroupLayout,
    shader: wgpu::ShaderModule,
    pipes: Pipes,
    /// The other set (one sample per pixel), made the first time a window asks for no anti-aliasing.
    spare_pipes: Option<Pipes>,
    /// How the windows' picture is drawn (see [`Renderer::set_picture_quality`]); captures ignore it.
    quality: PictureQuality,
    /// Set while a picture is drawn without its lines.
    lines_off: bool,
    /// How the model's surfaces are drawn: see [`Look`]. Atomic so that the animation can set it while the scenes are placed.
    look: std::sync::atomic::AtomicU32,
    /// The colour of the clay look, 0xRRGGBB.
    clay: std::sync::atomic::AtomicU32,
    targets: Option<Targets>,
    parts: HashMap<String, Arc<PartGpu>>,
    uniform_align: u32,
    stats: FrameStats,
    parts_bytes: u64,
    scene_bytes: Arc<AtomicU64>,
    stage_shared: StageShared,
    /// Bumped when the picture files of the backdrops change: the staging is built again.
    pictures_epoch: u64,
    /// A colour for the draws that have none of their own (sky, terrain, stones).
    dummy_draw: wgpu::BindGroup,
    /// Bound to the sky's unused attribute (see [`SKY_DUMMY_ATTRS`]).
    sky_dummy: wgpu::Buffer,
    stage: Option<StageGpu>,
    /// The model the staging was last drawn round: its scene and the corners of its parts' boxes.
    stage_model: (u64, Vec<[f32; 3]>),
    /// Counts the changes of the staging and its pictures.
    stage_revision: u64,
    /// The last height of the relief asked for: (stage revision, x, z) and the answer.
    relief_cache: std::sync::Mutex<Option<(u64, u32, u32, Option<f32>)>>,
    /// See [`Renderer::set_stage_draft`].
    stage_draft: bool,
    /// Where the ground is worked out when it is not done in line (see [`GroundBuilder`]).
    ground: crate::stage_gpu::GroundWork,
    /// The scenes (see [`Scene::stamp`]) the sun's map was drawn from.
    shadow_of: Vec<(u64, u64)>,
    kept: Option<kept::Kept>,
    /// The scene seen in the floor's mirror (half size), made when the ground reflects.
    reflections: Vec<ReflectionTarget>,
    /// The stage's bind group with each of those as the reflection the surfaces read.
    reflection_bgs: Vec<wgpu::BindGroup>,
    /// Depth of field for the next frames (`None`: off, and free).
    dof: Option<Dof>,
    /// Depth of field per view of the next frames (by index in the `views` slice), for a split
    /// screen whose cells have their own; replaces `dof` when not empty.
    view_dofs: Vec<Option<Dof>>,
    /// How the offscreen captures ([`Self::render_to_rgba`]) show the eyes; the windows use [`Self::render_stereo`].
    capture_stereo: Stereo,
    /// Depth of field and anaglyph passes, made the first time they are used.
    post: Option<Post>,
    /// The selection outline, made the first time one is drawn.
    outline: Option<outline::OutlinePass>,
    /// Multi-camera pictures (see `compose`), made the first time one is drawn.
    pub(crate) compositor: Option<crate::compose::Compositor>,
}

fn make_globals(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, stride: u32, views: usize) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("globals"),
        size: stride as u64 * views as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("globals"),
        layout: bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buf,
                offset: 0,
                size: wgpu::BufferSize::new(std::mem::size_of::<Globals>() as u64),
            }),
        }],
    });
    (buf, bg)
}

pub(crate) fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_rgba(value: u32, alpha: f32) -> [f32; 4] {
    let ch = |s: u32| srgb_to_linear(((value >> s) & 0xff) as f32 / 255.0);
    [ch(16), ch(8), ch(0), alpha]
}

/// Every pipeline that draws a view, for one number of samples per pixel.
struct Pipes {
    samples: u32,
    textured: TexPipelines,
    face_opaque: wgpu::RenderPipeline,
    face_blend: wgpu::RenderPipeline,
    edge: wgpu::RenderPipeline,
    cond: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    stage: StagePipelines,
}

impl Pipes {
    fn new(device: &wgpu::Device, shader: &wgpu::ShaderModule, globals_bgl: &wgpu::BindGroupLayout, draw_bgl: &wgpu::BindGroupLayout, shared: &StageShared, format: wgpu::TextureFormat, samples: u32) -> Pipes {
        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky layout"),
            bind_group_layouts: &[Some(globals_bgl)],
            immediate_size: 0,
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("brick layout"),
            bind_group_layouts: &[Some(globals_bgl), Some(draw_bgl)],
            immediate_size: 0,
        });

        let part_attrs = wgpu::vertex_attr_array![0 => Float32x3];
        let inst_attrs = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: 12,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &part_attrs,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: 64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &inst_attrs,
            }),
        ];

        let make = |label: &str, vs: &str, bufs: &[Option<wgpu::VertexBufferLayout>], fs: &str, topology: wgpu::PrimitiveTopology, blend: Option<wgpu::BlendState>, depth_write: bool, bias: i32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: bufs,
                },
                primitive: wgpu::PrimitiveState { topology, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    // Faces sit slightly behind their own edge lines.
                    bias: wgpu::DepthBiasState { constant: bias, slope_scale: if bias != 0 { 1.0 } else { 0.0 }, clamp: 0.0 },
                }),
                multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let face_opaque = make("faces", "vs_main", &buffers, "fs_face", wgpu::PrimitiveTopology::TriangleList, None, true, 2);
        let face_blend = make(
            "faces blended",
            "vs_main",
            &buffers,
            "fs_face",
            wgpu::PrimitiveTopology::TriangleList,
            Some(wgpu::BlendState::ALPHA_BLENDING),
            false,
            2,
        );
        let edge = make("edges", "vs_main", &buffers, "fs_edge", wgpu::PrimitiveTopology::LineList, None, true, 0);
        let cond_attrs = wgpu::vertex_attr_array![0 => Float32x3, 5 => Float32x3, 6 => Float32x3, 7 => Float32x3];
        let cond_buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: 48,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &cond_attrs,
            }),
            buffers[1].clone(),
        ];
        let cond = make("conditional lines", "vs_cond", &cond_buffers, "fs_edge", wgpu::PrimitiveTopology::LineList, None, true, 0);

        let sky = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState { module: shader, entry_point: Some("vs_sky"), compilation_options: Default::default(), buffers: &[Some(sky_dummy_layout())] },
            primitive: Default::default(),
            // Behind everything: never writes depth, so the scene always draws over it.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_sky"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let stage_bgl = &shared.stage_bgl;
        let stage_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage layout"),
            bind_group_layouts: &[Some(globals_bgl), Some(draw_bgl), Some(stage_bgl)],
            immediate_size: 0,
        });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow layout"),
            bind_group_layouts: &[None, None, Some(stage_bgl)],
            immediate_size: 0,
        });
        let surface_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("surface layout"),
            bind_group_layouts: &[Some(globals_bgl), Some(draw_bgl), Some(stage_bgl), Some(&shared.surface_bgl)],
            immediate_size: 0,
        });
        let stage_pipes = stage_gpu::pipelines(device, shader, &stage_layout, &surface_layout, &shadow_layout, format, samples, DEPTH);
        let textured = TexPipelines::new(device, shader, globals_bgl, draw_bgl, stage_bgl, format, samples, DEPTH);
        Pipes { samples, textured, face_opaque, face_blend, edge, cond, sky, stage: stage_pipes }
    }
}

impl Renderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Renderer {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("brick shader"),
            source: wgpu::ShaderSource::Wgsl(format!("{}\n{}\n{}\n{}\n{}", include_str!("shader.wgsl"), include_str!("stage.wgsl"), include_str!("sky_planets.wgsl"), include_str!("sky_aerial.wgsl"), include_str!("sky_space.wgsl")).into()),
        });

        let uniform = |binding_size: u64, dynamic: bool| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: wgpu::BufferSize::new(binding_size),
            },
            count: None,
        };
        let globals_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[uniform(std::mem::size_of::<Globals>() as u64, true)],
        });
        let draw_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("draw"),
            entries: &[uniform(std::mem::size_of::<DrawUniform>() as u64, true)],
        });
        let uniform_align = device.limits().min_uniform_buffer_offset_alignment;
        let globals_stride = (std::mem::size_of::<Globals>() as u32).div_ceil(uniform_align) * uniform_align;
        let (globals, globals_bg) = make_globals(&device, &globals_bgl, globals_stride, 1);
        let stage_shared = StageShared::new(&device, &queue);
        let pipes = Pipes::new(&device, &shader, &globals_bgl, &draw_bgl, &stage_shared, format, SAMPLES);
        let dummy_colour = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("dummy draw colour"),
            contents: bytemuck::bytes_of(&DrawUniform { color: [1.0; 4], surface: [0.0; 4] }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let sky_dummy = device.create_buffer(&wgpu::BufferDescriptor { label: Some("sky dummy"), size: SKY_DUMMY_BYTES, usage: wgpu::BufferUsages::VERTEX, mapped_at_creation: false });
        let dummy_draw = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("dummy draw"),
            layout: &draw_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &dummy_colour, offset: 0, size: wgpu::BufferSize::new(std::mem::size_of::<DrawUniform>() as u64) }),
            }],
        });
        Renderer {
            device,
            queue,
            format,
            globals_bgl,
            globals,
            globals_bg,
            globals_cap: 1,
            globals_stride,
            draw_bgl,
            shader,
            pipes,
            spare_pipes: None,
            quality: PictureQuality::default(),
            lines_off: false,
            look: std::sync::atomic::AtomicU32::new(0),
            clay: std::sync::atomic::AtomicU32::new(DEFAULT_CLAY),
            targets: None,
            parts: HashMap::new(),
            uniform_align,
            stats: FrameStats::default(),
            parts_bytes: 0,
            scene_bytes: Arc::new(AtomicU64::new(0)),
            stage_shared,
            pictures_epoch: 0,
            dummy_draw,
            sky_dummy,
            stage: None,
            stage_model: Default::default(),
            stage_revision: 0,
            relief_cache: std::sync::Mutex::new(None),
            stage_draft: false,
            ground: Default::default(),
            shadow_of: Vec::new(),
            kept: None,
            reflections: Vec::new(),
            reflection_bgs: Vec::new(),
            dof: None,
            view_dofs: Vec::new(),
            capture_stereo: Stereo::default(),
            post: None,
            outline: None,
            compositor: None,
        }
    }

    /// Turns depth of field on or off for the frames that follow. Off it costs nothing; on it adds a
    /// blur pass and keeps the depth buffer (not in the browser, where it is ignored).
    pub fn set_dof(&mut self, dof: Option<Dof>) {
        self.dof = dof;
        self.view_dofs.clear();
    }

    /// Depth of field per view (index in the `views` slice of the next frames): a view with `None`
    /// is sharp. Replaces [`Self::set_dof`].
    pub fn set_view_dofs(&mut self, dofs: Vec<Option<Dof>>) {
        self.dof = None;
        self.view_dofs = dofs;
    }

    /// Stereoscopy for the offscreen captures.
    pub fn set_stereo(&mut self, stereo: Stereo) {
        self.capture_stereo = stereo;
    }

    pub fn dof(&self) -> Option<Dof> {
        self.dof
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// What the last `render` call drew.
    pub fn stats(&self) -> FrameStats {
        self.stats
    }

    /// Drops the uploaded geometry of a part that will not be asked for again under this name (an
    /// editor rebuilds its part under a new name at each change). Scenes made with it must be gone.
    pub fn forget_part(&mut self, name: &str) {
        if let Some(part) = self.parts.remove(name) {
            self.parts_bytes -= part.bytes;
        }
    }

    /// Buffer bytes currently held on the GPU.
    pub fn gpu_memory(&self) -> GpuMemory {
        GpuMemory { parts: self.parts_bytes, scenes: self.scene_bytes.load(Ordering::Relaxed) }
    }

}

#[cfg(test)]
mod tests {
    /// A ground worked out on a thread replaces the one in place, and only the last of several asks is kept.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_ground_worked_out_aside_replaces_the_one_in_place() {
        use super::*;
        let Ok((device, queue)) = headless_device() else { return };
        let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut state = tessera_stage::preset("desert").unwrap();
        let ctx = tessera_stage::ModelContext { radius: 300.0, ..Default::default() };
        // the first ground is built in line, so that there is never none to show
        r.set_ground_builder(Box::new(crate::ThreadBuilder::new()));
        r.set_stage(Some((&state, &ctx)));
        assert!(!r.ground_pending());
        let first = r.stage.as_ref().unwrap().surfaces.len();
        assert!(first > 0);
        // then three changes in a row: the ground in place stays until the last one is back
        for seed in [11, 12, 13] {
            state.ground.as_mut().unwrap().seed = seed;
            r.set_stage(Some((&state, &ctx)));
        }
        assert!(r.ground_pending());
        assert_eq!(r.stage.as_ref().unwrap().surfaces.len(), first);
        let start = std::time::Instant::now();
        while r.ground_pending() && start.elapsed().as_secs() < 30 {
            r.poll_ground();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!r.ground_pending(), "the ground never came back");
        let s = r.stage.as_ref().unwrap();
        assert_eq!(s.state.ground.as_ref().unwrap().seed, 13);
        assert!(!s.surfaces.is_empty());
    }

    /// An HDRI as the sky: the background shows the panorama (red above, blue below) once the
    /// setting's sky is the environment. Needs a GPU adapter; skipped without one.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_environment_panorama_is_the_sky() {
        use super::*;
        let Ok((device, queue)) = headless_device() else { return };
        let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let (w, h) = (64u32, 32u32);
        let px: Vec<f32> = (0..w * h).flat_map(|i| if i / w < h / 2 { [3.0, 0.1, 0.1, 1.0] } else { [0.1, 0.1, 3.0, 1.0] }).collect();
        r.set_environment(w, h, &px);
        let mut state = tessera_stage::preset("plateau").unwrap();
        state.sky = tessera_stage::SkySpec::Environment;
        // the ground is far below the model, not at the world origin
        state.placement.anchor = tessera_stage::StageAnchor::Model;
        let ctx = tessera_stage::ModelContext { ground_y: -3000.0, ..Default::default() };
        r.set_stage(Some((&state, &ctx)));
        let scene = Scene::empty(Arc::new(AtomicU64::new(0)));
        let cam = Camera { target: Vec3::ZERO, distance: 400.0, yaw: 0.0, pitch: 0.3, fov: 0.8, eye_offset: 0.0, window: None };
        let view = View { scene: &scene, camera: &cam, rect: None, backdrop: Some(Backdrop { ground_y: -3000.0, centre: [0.0, 0.0], radius: 200.0, placement: None }) };
        let img = r.render_to_rgba((64, 64), [0.0; 3], &[view]).unwrap();
        // The top row looks at the sky: red dominates.
        let top = &img[(32 * 4)..(32 * 4 + 4)];
        // Red above the horizon (the panorama's top half), blue below it.
        let low = &img[((24 * 64 + 32) * 4)..((24 * 64 + 32) * 4 + 4)];
        assert!(u32::from(low[2]) > u32::from(low[0]), "bas attendu bleu, pixel {low:?}");
        assert!(u32::from(top[0]) > u32::from(top[2]), "ciel attendu rouge, pixel {top:?}");
    }

    #[test]
    fn a_world_transform_moves_instances_the_way_the_view_sees_them() {
        use glam::{Mat4, Vec3, Vec4};
        let ident = Mat4::IDENTITY.to_cols_array();
        // Nothing to do: the matrix is unchanged.
        assert_eq!(super::placed_matrix(&Mat4::IDENTITY, &ident), ident);
        // Lifting the model by 10 in the Y-up world is -10 in LDraw's Y-down space.
        let up = super::placed_matrix(&Mat4::from_translation(Vec3::new(0.0, 10.0, 0.0)), &ident);
        assert_eq!(&up[12..15], &[0.0, -10.0, 0.0]);
        // A part at LDraw (5, -20, 0) (20 above the ground) turned a quarter about the Y-up axis
        // through the origin goes round: seen in Y-up (y and z negated) it is at (5, 20, 0) -> (0, 20, -5).
        let m = Mat4::from_translation(Vec3::new(5.0, -20.0, 0.0)).to_cols_array();
        let turned = super::placed_matrix(&Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2), &m);
        let ldraw = Mat4::from_cols_array(&turned).transform_point3(Vec3::ZERO);
        let yup = Vec4::new(ldraw.x, -ldraw.y, -ldraw.z, 1.0);
        assert!((yup - Vec4::new(0.0, 20.0, -5.0, 1.0)).length() < 1e-4, "{yup:?}");
        // Scaling about the origin scales the offsets, not just the geometry.
        let big = super::placed_matrix(&Mat4::from_scale(Vec3::splat(2.0)), &m);
        assert_eq!(&big[12..15], &[10.0, -40.0, 0.0]);
    }

    use super::*;

    #[test]
    fn same_side_is_drawn_opposite_sides_are_hidden() {
        let (a, b) = ([0., 0., 0., 1.], [1., 0., 0., 1.]);
        assert!(conditional_visible(a, b, [0., 1., 0., 1.], [1., 2., 0., 1.]));
        assert!(conditional_visible(a, b, [0., -1., 0., 1.], [1., -2., 0., 1.]));
        assert!(!conditional_visible(a, b, [0., 1., 0., 1.], [1., -1., 0., 1.]));
    }

    #[test]
    fn control_point_on_the_line_hides_it() {
        let (a, b) = ([0., 0., 0., 1.], [1., 0., 0., 1.]);
        assert!(!conditional_visible(a, b, [0.5, 0., 0., 1.], [0., 1., 0., 1.]));
    }

    #[test]
    fn a_point_behind_the_camera_hides_the_line() {
        let (a, b) = ([0., 0., 0., 1.], [1., 0., 0., 1.]);
        assert!(!conditional_visible(a, b, [0., 1., 0., -1.], [1., 2., 0., 1.]));
    }

    #[test]
    fn perspective_divide_is_applied() {
        // Same screen points as the first test, scaled by w = 2: the verdict must not change.
        let (a, b) = ([0., 0., 0., 2.], [2., 0., 0., 2.]);
        assert!(conditional_visible(a, b, [0., 2., 0., 2.], [2., 4., 0., 2.]));
        assert!(!conditional_visible(a, b, [0., 2., 0., 2.], [2., -2., 0., 2.]));
    }

    #[test]
    fn expands_each_segment_into_two_vertices_sharing_the_controls() {
        let seg: Vec<f32> = (1..=12).map(|v| v as f32).collect();
        let v = expand_conditional(&seg);
        assert_eq!(v.len(), 24);
        assert_eq!(v[..6], [1., 2., 3., 4., 5., 6.]);
        assert_eq!(v[12..18], [4., 5., 6., 1., 2., 3.]);
        assert_eq!(v[6..12], v[18..24]);
    }
}
