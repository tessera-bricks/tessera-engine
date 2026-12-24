//! Pictures off screen, read back from the GPU.

use super::*;

/// A picture on its way back from the GPU (see [`Renderer::render_to_rgba_start`]).
pub struct PendingPicture {
    pub(super) buffer: wgpu::Buffer,
    pub(super) row: u32,
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) bgra: bool,
    pub(super) ready: Arc<Mutex<Option<Result<(), String>>>>,
}

impl PendingPicture {
    /// `None` while the GPU is still working, then the RGBA pixels (once: ask again and it is gone).
    /// `device` is the renderer's, polled here on the desktop; the browser's own event loop delivers
    /// the answer between two calls.
    pub fn poll(&self, device: &wgpu::Device) -> Option<Result<Vec<u8>, String>> {
        #[cfg(not(target_arch = "wasm32"))]
        let _ = device.poll(wgpu::PollType::Poll);
        #[cfg(target_arch = "wasm32")]
        let _ = device;
        let state = self.ready.lock().ok()?.take()?;
        Some(state.and_then(|()| self.read()))
    }

    /// Waits for the picture (desktop only: the browser cannot block).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(self, device: &wgpu::Device) -> Result<Vec<u8>, String> {
        loop {
            device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("{e:?}"))?;
            if let Some(result) = self.poll(device) {
                return result;
            }
        }
    }

    pub(super) fn read(&self) -> Result<Vec<u8>, String> {
        let data = self.buffer.slice(..).get_mapped_range().map_err(|e| format!("{e:?}"))?;
        let mut pixels = Vec::with_capacity((self.w * self.h * 4) as usize);
        for y in 0..self.h as usize {
            pixels.extend_from_slice(&data[y * self.row as usize..y * self.row as usize + (self.w * 4) as usize]);
        }
        // A window's surface is often BGRA: hand back RGBA whatever the renderer's format.
        if self.bgra {
            for px in pixels.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
        }
        Ok(pixels)
    }
}

/// A device without any window, for offscreen rendering (tests, screenshots, thumbnails).
#[cfg(not(target_arch = "wasm32"))]
pub fn headless_device() -> Result<(wgpu::Device, wgpu::Queue), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .map_err(|e| format!("no GPU adapter: {e}"))?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .map_err(|e| format!("device: {e}"))
}

impl Renderer {
    /// Renders offscreen and returns tightly packed RGBA8 pixels (sRGB-encoded when the
    /// renderer's format is an sRGB one), whatever the format (a BGRA one is swapped).
    pub fn render_to_rgba(&mut self, size: (u32, u32), background: [f64; 3], views: &[View]) -> Result<Vec<u8>, String> {
        self.render_to_rgba_with(size, background, views, |_, _, _| {})
    }

    /// Like [`Self::render_to_rgba`], with a hook that draws on top of the scene (e.g. a UI)
    /// before the pixels are read back. Blocks until the GPU is done: not available in the browser,
    /// whose main thread cannot wait for the GPU (use [`Self::render_to_rgba_start`] there).
    pub fn render_to_rgba_with(
        &mut self,
        size: (u32, u32),
        background: [f64; 3],
        views: &[View],
        overlay: impl FnOnce(&wgpu::Device, &wgpu::Queue, &wgpu::TextureView),
    ) -> Result<Vec<u8>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (size, background, views, overlay);
            Err("the browser cannot wait for the GPU: start the picture with render_to_rgba_start and poll it".to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let pending = self.start_with(size, background, views, overlay);
            pending.wait(&self.device)
        }
    }

    /// Renders offscreen like [`Self::render_to_rgba`] but does not wait: the picture is copied back
    /// in the background and [`PendingPicture::poll`] gives it when it is ready. The way to take a
    /// picture in the browser, and to take many without stalling a window.
    pub fn render_to_rgba_start(&mut self, size: (u32, u32), background: [f64; 3], views: &[View]) -> PendingPicture {
        self.start_with(size, background, views, |_, _, _| {})
    }

    pub(super) fn start_with(
        &mut self,
        size: (u32, u32),
        background: [f64; 3],
        views: &[View],
        overlay: impl FnOnce(&wgpu::Device, &wgpu::Queue, &wgpu::TextureView),
    ) -> PendingPicture {
        self.picture_start(size, |r, view, size| {
            let stereo = r.capture_stereo;
            r.render_stereo(view, size, background, views, &stereo);
            overlay(&r.device, &r.queue, view);
        })
    }

    /// An offscreen picture of whatever `draw` puts in the target it is given (desktop callers `wait` for it).
    pub fn picture_start(&mut self, size: (u32, u32), draw: impl FnOnce(&mut Renderer, &wgpu::TextureView, (u32, u32))) -> PendingPicture {
        let (w, h) = (size.0.max(1), size.1.max(1));
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        draw(self, &view, (w, h));

        let row = (w * 4).div_ceil(256) * 256;
        let out = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &out,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);

        let ready = Arc::new(Mutex::new(None));
        let slot = ready.clone();
        out.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            if let Ok(mut s) = slot.lock() {
                *s = Some(r.map_err(|e| format!("{e:?}")));
            }
        });
        PendingPicture { buffer: out, row, w, h, bgra: matches!(self.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb), ready }
    }
}
