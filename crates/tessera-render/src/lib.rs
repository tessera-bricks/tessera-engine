//! wgpu renderer for `tessera-core` models: instanced faces and edges, offscreen capture.
// Drawing code passes many values and nested arrays around.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::chunks_exact_to_as_chunks)]
// In the browser the GPU types are not `Send`, and need not be: there is one thread.
#![cfg_attr(target_arch = "wasm32", allow(clippy::arc_with_non_send_sync))]

mod camera;
mod compose;
mod notice_build;
mod post;
mod notice_page;
mod notice_render;
mod renderer;
mod stage_gpu;
mod textured;

/// Reads a Radiance `.hdr` panorama: (width, height, linear RGBA floats). Refuses pictures over 16 million texels.
pub fn decode_hdr(bytes: &[u8]) -> Result<(u32, u32, Vec<f32>), String> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Hdr).map_err(|e| format!("unreadable HDR: {e}"))?;
    let (w, h) = (img.width(), img.height());
    if u64::from(w) * u64::from(h) > 16_000_000 {
        return Err(format!("HDR too large: {w}x{h}"));
    }
    Ok((w, h, img.to_rgba32f().into_raw()))
}

pub use camera::Camera;
pub use wgpu;
pub use compose::{LayerShape, MaskPlane, PicturePlan, PlanLayer, PlanSide, PlanTransition};
pub use post::{Dof, Stereo, StereoMode};
pub use stage_gpu::{Relief, decode_picture, run_job, GroundBuilder, StageGpu};
#[cfg(not(target_arch = "wasm32"))]
pub use stage_gpu::ThreadBuilder;
pub use renderer::{conditional_visible, DEFAULT_CLAY, Look, expand_conditional, Backdrop, Placement, Clip, FrameStats, GpuMemory, Outline, PendingPicture, PictureQuality, Renderer, Scene, View};
#[cfg(not(target_arch = "wasm32"))]
pub use renderer::headless_device;
pub use notice_render::{direct_code, draw_arrow, draw_arrows, draw_line, fade_rgb, ghost_colors, project, GHOST_CODE, step_picture_model, SceneArrow};
pub use notice_page::{compose_parts_table, parts_grid, TableRow, cover_model_box, cover_picture_box, chapter_picture_box, compose_chapter_page, compose_cover_page, gauges_height, header_height, Banner, ChapterInfo, CoverInfo, Gauge, Header, PageTexts, Turn, compose_parts_page, compose_step_page, encode_pdf, encode_png, step_layout, Canvas, PartCell, PdfWriter, Picture, StepLayout, StepPage};
#[cfg(not(target_arch = "wasm32"))]
pub use notice_build::build_notice_pages;
pub use notice_build::{auto_arrows, default_arrow, pages_around, plan, BuildOptions, CoverText, NoticeBuild, PreviewJob, Progress, HIGHLIGHT_RGB};

// The examples of the README and of docs/ are compiled and run with the tests.
#[cfg(doctest)]
mod guides {
    #[doc = include_str!("../README.md")]
    pub struct Readme;
    #[doc = include_str!("../../../docs/RENDERING.md")]
    pub struct Rendering;
    #[doc = include_str!("../../../docs/NOTICE.md")]
    pub struct Instructions;
}
