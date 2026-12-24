//! What is being drawn by the GPU, a few pictures at a time.

use super::*;

/// Pictures drawn at the same time: enough to keep the GPU busy, few enough to hold little memory.
pub(super) const MAX_IN_FLIGHT: usize = 8;

/// A picture to draw before the pages can be composed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Job {
    /// The assembly picture of the step at this index.
    Step(usize),
    /// The thumbnail of a part in a colour (shared by every page that shows it).
    Thumb(String, i32),
    /// The finished model, in colour, for the cover.
    Cover,
    /// The whole model in outline with the block of this chapter in colour, for the chapter's opening page.
    Overview(usize),
    /// The sub-assembly of this chapter put on the model.
    Mount(usize),
}

/// A picture on its way back from the GPU, and the mask of the parts to outline when there are some: the two
/// come back at their own pace, and the picture is given with its contour once both are there.
pub struct Layered {
    pub(super) main: PendingPicture,
    pub(super) mask: Option<PendingPicture>,
    pub(super) size: (u32, u32),
    pub(super) got: std::sync::Mutex<(Option<Vec<u8>>, Option<Vec<u8>>)>,
}

impl Layered {
    pub(super) fn new(main: PendingPicture, mask: Option<PendingPicture>, size: (u32, u32)) -> Layered {
        Layered { main, mask, size, got: std::sync::Mutex::new((None, None)) }
    }

    /// `None` until everything is back, then the pixels with the contour drawn.
    pub(super) fn poll(&self, device: &wgpu::Device) -> Option<Result<Vec<u8>, String>> {
        let mut got = self.got.lock().ok()?;
        if got.0.is_none() {
            match self.main.poll(device) {
                Some(Ok(px)) => got.0 = Some(px),
                Some(Err(e)) => return Some(Err(e)),
                None => {}
            }
        }
        if got.1.is_none() {
            if let Some(mask) = &self.mask {
                match mask.poll(device) {
                    Some(Ok(px)) => got.1 = Some(px),
                    Some(Err(e)) => return Some(Err(e)),
                    None => {}
                }
            }
        }
        if got.0.is_none() || (self.mask.is_some() && got.1.is_none()) {
            return None;
        }
        let mut px = got.0.take()?;
        if let Some(mask) = got.1.take() {
            let width = (self.size.0.min(self.size.1) as f32 / 260.0).max(2.0);
            draw_outline(&mut px, &mask, self.size, width, OUTLINE, OUTLINE_EDGE);
        }
        Some(Ok(px))
    }
}

/// A picture on its way back from the GPU, and what is needed to finish it.
#[allow(clippy::large_enum_variant)] // one or two alive at a time
pub(super) enum InFlight {
    Step { index: usize, cam: Camera, arrows: Vec<SceneArrow>, wrap: Option<WrapArrow>, pending: Layered, size: (u32, u32) },
    Thumb { key: (String, i32), pending: PendingPicture, size: Vec3 },
    /// The side picture of a long thin part, to be cropped when it is back.
    Gauge { part: String, pending: PendingPicture },
    Mount { chapter: usize, cam: Camera, marks: MountMarks, pending: PendingPicture, size: (u32, u32) },
    Cover { pending: PendingPicture, size: (u32, u32) },
    Overview { chapter: usize, pending: PendingPicture, size: (u32, u32), leader: Option<(f32, f32)> },
}

impl InFlight {
    pub(super) fn poll(&self, device: &wgpu::Device) -> Option<Result<Vec<u8>, String>> {
        match self {
            InFlight::Step { pending, .. } => pending.poll(device),
            InFlight::Thumb { pending, .. } | InFlight::Gauge { pending, .. } | InFlight::Cover { pending, .. } | InFlight::Overview { pending, .. } | InFlight::Mount { pending, .. } => pending.poll(device),
        }
    }
}
