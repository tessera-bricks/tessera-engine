//! `!TEXMAP` faces (stickers, printed parts): the image bound as group 3, image coordinates in a
//! vertex buffer of their own, and the face pipelines that draw it over the colour.

use tessera_core::GeometryGroup;
use wgpu::util::DeviceExt;

/// What a textured face group adds to a plain one.
pub(crate) struct TexGpu {
    /// 2 floats per vertex, in the order of the positions.
    pub uvs: wgpu::Buffer,
    pub image: wgpu::BindGroup,
    pub bytes: u64,
}

pub(crate) struct TexPipelines {
    pub layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pub face: wgpu::RenderPipeline,
    pub face_blend: wgpu::RenderPipeline,
    pub lit: wgpu::RenderPipeline,
    pub lit_blend: wgpu::RenderPipeline,
}

impl TexPipelines {
    pub fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        globals: &wgpu::BindGroupLayout,
        draw: &wgpu::BindGroupLayout,
        stage: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        samples: u32,
        depth: wgpu::TextureFormat,
    ) -> TexPipelines {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("face image"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 5, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("face image"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let pipeline_layout = |label, stage: Option<&wgpu::BindGroupLayout>| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &[Some(globals), Some(draw), stage, Some(&layout)], immediate_size: 0 })
        };
        let (plain, staged) = (pipeline_layout("textured layout", None), pipeline_layout("textured stage layout", Some(stage)));

        let pos = wgpu::vertex_attr_array![0 => Float32x3];
        let inst = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
        let normal = wgpu::vertex_attr_array![5 => Float32x3];
        let uv = wgpu::vertex_attr_array![8 => Float32x2];
        let buffer = |array_stride, step_mode, attributes| Some(wgpu::VertexBufferLayout { array_stride, step_mode, attributes });
        use wgpu::VertexStepMode::{Instance, Vertex};
        let plain_buffers = [buffer(12, Vertex, &pos), buffer(64, Instance, &inst), buffer(8, Vertex, &uv)];
        let lit_buffers = [buffer(12, Vertex, &pos), buffer(64, Instance, &inst), buffer(12, Vertex, &normal), buffer(8, Vertex, &uv)];

        let make = |label: &str, layout: &wgpu::PipelineLayout, vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout>], blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState { module: shader, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth,
                    depth_write_enabled: Some(blend.is_none()),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    // as the plain faces
                    bias: wgpu::DepthBiasState { constant: 2, slope_scale: 1.0, clamp: 0.0 },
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
        let alpha = Some(wgpu::BlendState::ALPHA_BLENDING);
        let face = make("textured faces", &plain, "vs_tex", "fs_tex", &plain_buffers, None);
        let face_blend = make("textured faces blended", &plain, "vs_tex", "fs_tex", &plain_buffers, alpha);
        let lit = make("textured lit faces", &staged, "vs_lit_tex", "fs_lit_tex", &lit_buffers, None);
        let lit_blend = make("textured lit faces blended", &staged, "vs_lit_tex", "fs_lit_tex", &lit_buffers, alpha);
        TexPipelines { layout, sampler, face, face_blend, lit, lit_blend }
    }

    /// Uploads the image and coordinates of a face group. `None` for a plain group, or when the
    /// picture cannot be read: the faces are then drawn in their colour.
    pub fn upload(&self, device: &wgpu::Device, queue: &wgpu::Queue, group: &GeometryGroup) -> Option<TexGpu> {
        let texture = group.texture.as_ref()?;
        let mut picture = decode(&texture.bytes)?;
        let limit = device.limits().max_texture_dimension_2d;
        if picture.width() > limit || picture.height() > limit {
            picture = image::DynamicImage::ImageRgba8(picture).resize(limit, limit, image::imageops::FilterType::Triangle).to_rgba8();
        }
        let (width, height) = picture.dimensions();
        let levels = width.max(height).ilog2() + 1;
        let gpu = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&texture.name),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut bytes = (group.uvs.len() * 4) as u64;
        for level in 0..levels {
            let (w, h) = ((width >> level).max(1), (height >> level).max(1));
            if level > 0 {
                picture = image::imageops::resize(&picture, w, h, image::imageops::FilterType::Triangle);
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &gpu, mip_level: level, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &picture,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(h) },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            bytes += u64::from(w * h * 4);
        }
        let view = gpu.create_view(&Default::default());
        let image = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&texture.name),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let uvs = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(&texture.name), contents: bytemuck::cast_slice(&group.uvs), usage: wgpu::BufferUsages::VERTEX });
        Some(TexGpu { uvs, image, bytes })
    }
}

/// PNG or JPEG bytes as RGBA. Pictures over 16 million texels are refused.
fn decode(bytes: &[u8]) -> Option<image::RgbaImage> {
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16_000_000 {
        return None;
    }
    Some(image::load_from_memory(bytes).ok()?.to_rgba8())
}
