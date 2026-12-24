//! The pictures of parts: how to look at them, and trimming what the GPU drew.

use super::*;

pub(super) fn linear(c: [f32; 3]) -> [f64; 3] {
    // The renderer clears in linear space (the surface is sRGB): same convention as `shot`.
    c.map(|v| (v as f64) * (v as f64))
}

pub(super) fn picture(px: Vec<u8>, w: u32, h: u32) -> Picture {
    Picture { w, h, px }
}

/// The length in studs of a part that is long and thin (3 studs or more, and three times as long as
/// it is wide): the parts a real-size gauge is for. `None` for the others. Half studs are kept.
pub(super) fn slender(size: Vec3) -> Option<f32> {
    let mut d = [size.x, size.y, size.z];
    d.sort_by(|a, b| b.total_cmp(a));
    (d[0] >= 60.0 && d[0] >= 3.0 * d[1].max(1.0)).then(|| (d[0] / 20.0 * 2.0).round() / 2.0)
}

/// The axes to look along to see a long part from the side: the two that are not its length. When one
/// of them is clearly thinner (a thin beam) it is the only one (its flat side); when they are alike (a
/// thick beam, a square section) both are tried and [`hole_share`] tells which shows the holes.
pub(super) fn sights(size: Vec3) -> Vec<usize> {
    let d = [size.x, size.y, size.z];
    let long = (0..3).max_by(|&a, &b| d[a].total_cmp(&d[b])).unwrap_or(0);
    let mut short: Vec<usize> = (0..3).filter(|&k| k != long).collect();
    short.sort_by(|&a, &b| d[a].total_cmp(&d[b]));
    if d[short[0]] < 0.7 * d[short[1]] { vec![short[0]] } else { short }
}

/// (yaw, pitch), radians, of a camera looking along `axis` (0 = X, 1 = Y, 2 = Z).
pub(super) fn view_along(axis: usize) -> (f32, f32) {
    match axis {
        0 => (std::f32::consts::FRAC_PI_2, 0.0),
        1 => (0.0, 89f32.to_radians()), // from above, a hair short of the pole
        _ => (0.0, 0.0),
    }
}

/// How much of a part's picture is paper: seen through its holes, a beam shows the paper behind it, seen
/// from the edge it shows none. The larger, the more the picture shows of the part's holes.
pub(super) fn hole_share(p: &Picture) -> f32 {
    let white = p.px.chunks_exact(4).filter(|c| c[0] >= 250 && c[1] >= 250 && c[2] >= 250).count();
    white as f32 / (p.w * p.h).max(1) as f32
}

/// The part out of a picture drawn on `paper`: the box of every pixel that is not paper, turned a
/// quarter when it is taller than wide, so the part lies horizontally. `None` when nothing is drawn.
pub(super) fn crop_part(px: &[u8], w: u32, h: u32, paper: [u8; 3]) -> Option<Picture> {
    let inked = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        (0..3).any(|k| (px[i + k] as i32 - paper[k] as i32).abs() > 10)
    };
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if inked(x, y) {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    if x1 < x0 {
        return None;
    }
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let at = |x: u32, y: u32| (((y0 + y) * w + x0 + x) * 4) as usize;
    if ch <= cw {
        let mut out = Vec::with_capacity((cw * ch * 4) as usize);
        for y in 0..ch {
            out.extend_from_slice(&px[at(0, y)..at(cw, y)]);
        }
        Some(Picture { w: cw, h: ch, px: out })
    } else {
        // a quarter turn, clockwise: the new row y is the old column y, read from the bottom up
        let mut out = Vec::with_capacity((cw * ch * 4) as usize);
        for y in 0..cw {
            for x in 0..ch {
                let i = at(y, ch - 1 - x);
                out.extend_from_slice(&px[i..i + 4]);
            }
        }
        Some(Picture { w: ch, h: cw, px: out })
    }
}

pub(super) fn paper_rgb(paper: [f32; 3]) -> [u8; 3] {
    paper.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// What a thumbnail job starts: the thumbnail, the part's own size, and for a long thin part its picture
/// from the side (the gauge).
pub(super) struct ThumbJob {
    pub(super) pending: PendingPicture,
    pub(super) size: Vec3,
    /// The side pictures to try, one per way of looking (see [`sights`]).
    pub(super) gauge: Vec<PendingPicture>,
}

/// A thumbnail being drawn: the scene is built and the picture started; the pixels come later. With
/// `stud_px` (pixels a stud is on the page) a long thin part also gets its side picture, drawn big
/// enough to be shrunk to the page's real size without losing its holes.
pub(super) fn start_thumb<S: Source>(r: &mut Renderer, b: &mut GeometryBuilder<S>, colors: &ColorTable, model: &ModelData, part: &str, color: i32, o: &BuildOptions, stud_px: Option<f32>) -> Option<ThumbJob> {
    let inst = model.instances.iter().find(|i| i.part == part && i.color == color)?;
    let mut one = inst.clone();
    one.step = 1;
    one.node = 0;
    let instances = vec![one];
    let m = ModelData { groups: group_instances(&instances), instances, nodes: model.nodes.iter().take(1).cloned().collect(), step_count: 1, ..model.clone() };
    let scene = r.build_scene(b, colors, &m).ok()?;
    let (lo, hi) = scene.bounds()?;
    let mut cam = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
    cam.yaw = o.yaw;
    cam.pitch = o.pitch;
    cam.fit_to_points(scene.fit_points(), 1.0);
    let pending = r.render_to_rgba_start(THUMB_SIZE, linear(o.paper), &[View { scene: &scene, camera: &cam, rect: None, backdrop: None }]);
    // The part's own size, not the size it has where it is placed (a turned part would measure wrong):
    // the same part with no rotation.
    let mut upright = inst.clone();
    upright.matrix = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    upright.step = 1;
    upright.node = 0;
    let instances = vec![upright];
    let m = ModelData { groups: group_instances(&instances), instances, nodes: model.nodes.iter().take(1).cloned().collect(), step_count: 1, ..model.clone() };
    let upright_scene = r.build_scene(b, colors, &m).ok();
    let size = upright_scene.as_ref().and_then(|s| s.bounds()).map(|(lo, hi)| hi - lo).unwrap_or(Vec3::ZERO);
    let mut gauge = vec![];
    if let (Some(stud_px), Some(scene), Some(studs)) = (stud_px, upright_scene.as_ref(), slender(size)) {
        if let Some((lo, hi)) = scene.bounds() {
            let side = ((studs * stud_px * 2.4).round() as u32).clamp(160, 2048);
            for axis in sights(size) {
                // seen through a very narrow lens: nearly flat, so its length is its real length
                let mut cam = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
                (cam.yaw, cam.pitch) = view_along(axis);
                cam.fov = 1.5f32.to_radians();
                cam.fit_to_points(scene.fit_points(), 1.0);
                gauge.push(r.render_to_rgba_start((side, side), linear(o.paper), &[View { scene, camera: &cam, rect: None, backdrop: None }]));
            }
        }
    }
    Some(ThumbJob { pending, size, gauge })
}

pub(super) const THUMB_SIZE: (u32, u32) = (160, 160);
