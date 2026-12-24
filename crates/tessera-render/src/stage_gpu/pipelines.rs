//! The pipelines that draw a setting and its shadows.

use super::*;

/// Depth-only pipelines of the shadow pass (no colour target, one sample).
pub(super) fn shadow_pipelines(device: &wgpu::Device, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let part_attrs = wgpu::vertex_attr_array![0 => Float32x3];
    let inst_attrs = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
    let bufs = [
        Some(wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &part_attrs }),
        Some(wgpu::VertexBufferLayout { array_stride: 64, step_mode: wgpu::VertexStepMode::Instance, attributes: &inst_attrs }),
    ];
    let make = |label: &str, vs: &str| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState { module: shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: &bufs },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        })
    };
    (make("shadow parts", "vs_shadow_part"), make("shadow stones", "vs_shadow_rock"))
}

pub(crate) fn pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    surface_layout: &wgpu::PipelineLayout,
    shadow_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    samples: u32,
    depth: wgpu::TextureFormat,
) -> StagePipelines {
    let (shadow_part, shadow_rock) = shadow_pipelines(device, shader, shadow_layout);
    let part_attrs = wgpu::vertex_attr_array![0 => Float32x3];
    let inst_attrs = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
    let surface_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2, 4 => Float32x2];
    let part = wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &part_attrs };
    let inst = wgpu::VertexBufferLayout { array_stride: 64, step_mode: wgpu::VertexStepMode::Instance, attributes: &inst_attrs };
    let surface_layout_buf = wgpu::VertexBufferLayout { array_stride: 52, step_mode: wgpu::VertexStepMode::Vertex, attributes: &surface_attrs };
    let normal_attrs = wgpu::vertex_attr_array![5 => Float32x3];
    let normals = wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &normal_attrs };
    let make = |label: &str, layout: &wgpu::PipelineLayout, vs: &str, fs: &str, bufs: &[Option<wgpu::VertexBufferLayout>], blend: Option<wgpu::BlendState>, depth_write: bool, compare: wgpu::CompareFunction, bias: i32| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState { module: shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: bufs },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(compare),
                stencil: Default::default(),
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
    let less = wgpu::CompareFunction::Less;
    StagePipelines {
        // Behind everything: never writes depth.
        sky: make("stage sky", layout, "vs_sky", "fs_sky_stage", &[Some(crate::renderer::sky_dummy_layout())], None, false, wgpu::CompareFunction::Always, 0),
        surface: make("surfaces", surface_layout, "vs_surface", "fs_surface", &[Some(surface_layout_buf)], Some(wgpu::BlendState::ALPHA_BLENDING), true, less, 0),
        rocks: make("stones", layout, "vs_rock", "fs_rock", &[Some(part.clone()), Some(inst.clone())], None, true, less, 0),
        face: make("lit faces", layout, "vs_lit", "fs_face_lit", &[Some(part.clone()), Some(inst.clone()), Some(normals.clone())], None, true, less, 2),
        face_blend: make("lit faces blended", layout, "vs_lit", "fs_face_lit", &[Some(part), Some(inst), Some(normals)], Some(wgpu::BlendState::ALPHA_BLENDING), false, less, 2),
        shadow_part,
        shadow_rock,
    }
}
