//! The textures of a setting: procedural patterns, pictures, panoramas.

use super::*;

/// Mip chain (box filter) of an RGBA8 image, level 0 first, as one buffer per level.
#[cfg(test)]
pub(super) fn mip_chain(rgba: &[u8], size: usize) -> Vec<Vec<u8>> {
    mip_chain_rect(rgba, size, size).into_iter().map(|l| l.2).collect()
}

/// [`mip_chain`] for a picture that is not square: each level halves both sides, down to one texel on the longer one.
pub(super) fn mip_chain_rect(rgba: &[u8], width: usize, height: usize) -> Vec<(usize, usize, Vec<u8>)> {
    let mut levels = vec![(width, height, rgba.to_vec())];
    let (mut w, mut h) = (width, height);
    while w > 1 || h > 1 {
        let prev = &levels.last().unwrap().2;
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| prev[((((y * 2 + dy).min(h - 1)) * w) + (x * 2 + dx).min(w - 1)) * 4 + c] as u32;
                    next[(y * nw + x) * 4 + c] = ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8;
                }
            }
        }
        levels.push((nw, nh, next));
        w = nw;
        h = nh;
    }
    levels
}

pub(super) fn upload_mipped(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, rgba: &[u8], size: u32, format: wgpu::TextureFormat) -> wgpu::TextureView {
    upload_mipped_rect(device, queue, label, rgba, size, size, format)
}

pub(super) fn upload_mipped_rect(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, rgba: &[u8], width: u32, height: u32, format: wgpu::TextureFormat) -> wgpu::TextureView {
    let levels = mip_chain_rect(rgba, width as usize, height as usize);
    let data: Vec<u8> = levels.iter().flat_map(|l| l.2.iter().copied()).collect();
    let tex = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &data,
    );
    tex.create_view(&Default::default())
}

/// A picture file (PNG or JPEG) as RGBA, its longer side cut down to `tessera_stage::wall_image::MAX_SIDE`.
pub fn decode_picture(bytes: &[u8]) -> Result<tessera_stage::wall_image::Rgba, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let side = tessera_stage::wall_image::MAX_SIDE;
    let img = if img.width().max(img.height()) > side { img.resize(side, side, image::imageops::FilterType::Lanczos3) } else { img };
    let rgba = img.to_rgba8();
    Ok(tessera_stage::wall_image::Rgba { width: rgba.width(), height: rgba.height(), pixels: rgba.into_raw() })
}

/// Uploads an equirectangular panorama (`rgba`: linear light, 4 floats per texel) as half floats
/// with a mip chain (box filter): the blurry levels give the soft ambient light and the reflections.
pub(crate) fn upload_env(device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, rgba: &[f32]) -> wgpu::TextureView {
    let mut levels: Vec<(u32, u32, Vec<f32>)> = vec![(width, height, rgba.to_vec())];
    while levels.last().is_some_and(|l| l.0 > 1 || l.1 > 1) {
        let (w, h, src) = levels.last().unwrap();
        let (nw, nh) = ((*w / 2).max(1), (*h / 2).max(1));
        let mut out = vec![0.0f32; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let mut sum = 0.0;
                    for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        let sx = (x * 2 + dx).min(*w - 1);
                        let sy = (y * 2 + dy).min(*h - 1);
                        sum += src[((sy * *w + sx) * 4 + c) as usize];
                    }
                    out[((y * nw + x) * 4 + c) as usize] = sum / 4.0;
                }
            }
        }
        levels.push((nw, nh, out));
    }
    let bytes: Vec<u8> = levels
        .iter()
        .flat_map(|(_, _, px)| px.iter().flat_map(|f| half::f16::from_f32(f.min(65000.0)).to_le_bytes()))
        .collect();
    let tex = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("environment"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &bytes,
    );
    tex.create_view(&Default::default())
}
