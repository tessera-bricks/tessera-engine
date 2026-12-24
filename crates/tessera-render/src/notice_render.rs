//! Pictures for building instructions: the faded/added colouring of a step and the arrows drawn on
//! top of a rendered image. The GPU work is the ordinary [`crate::Renderer`]; this only prepares
//! the model (one model, so one scene) and decorates the pixels afterwards (CPU, so it also runs
//! in the browser).

use glam::{Mat4, Vec3};
use tessera_core::colors::{resolve_color, ColorDef, ColorTable, ResolvedColor};
use tessera_core::model::{group_instances, ModelData, PartInstance};

/// LDraw direct colour code for an RGB value.
pub fn direct_code(rgb: u32) -> i32 {
    (0x200_0000 | (rgb & 0xFF_FFFF)) as i32
}

/// A previous-step colour: grey-ed and pulled towards the paper by `1 - fade`.
/// `fade` = 0.3 keeps 30 % of the part and 70 % of the paper.
pub fn fade_rgb(rgb: u32, paper: [f32; 3], fade: f32) -> u32 {
    let fade = fade.clamp(0.0, 1.0);
    let c = [(rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255].map(|v| v as f32 / 255.0);
    let grey = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let out = [0, 1, 2].map(|k| ((paper[k] + (grey - paper[k]) * fade).clamp(0.0, 1.0) * 255.0).round() as u32);
    (out[0] << 16) | (out[1] << 8) | out[2]
}

fn rgb_of(colors: &ColorTable, code: i32) -> u32 {
    let parent = ResolvedColor { value: 0x808080, edge: 0x333333, alpha: 1.0, finish: None };
    resolve_color(colors, code, parent).value & 0xFF_FFFF
}

/// The model as drawn for build step `step`: parts of earlier steps faded to grey, parts added by
/// the step in their colour (those in `highlight` repainted with `highlight_rgb`), later steps
/// dropped, and, when `keep` is given, every part it refuses (the rest of the model, for a picture of a block). Part ids and the sub-model tree are kept.
pub fn step_picture_model(
    model: &ModelData,
    colors: &ColorTable,
    step: u32,
    fade: f32,
    paper: [f32; 3],
    highlight: &[u32],
    highlight_rgb: u32,
    keep: Option<&dyn Fn(&PartInstance) -> bool>,
) -> ModelData {
    let instances: Vec<PartInstance> = model
        .instances
        .iter()
        .filter(|i| i.step <= step && keep.is_none_or(|k| k(i)))
        .map(|i| {
            let color = if i.step < step {
                direct_code(fade_rgb(rgb_of(colors, i.color), paper, fade))
            } else if highlight.contains(&i.id) {
                direct_code(highlight_rgb)
            } else {
                i.color
            };
            PartInstance { color, ..i.clone() }
        })
        .collect();
    ModelData { groups: group_instances(&instances), instances, ..model.clone() }
}

/// The colour of the parts that are only there for the outline: almost clear, with a pale edge. Add it to the
/// colour table with [`ghost_colors`].
pub const GHOST_CODE: i32 = 0x7F00_0001;

/// The colour table with the ghost colour in it.
pub fn ghost_colors(colors: &ColorTable) -> ColorTable {
    let mut out = colors.clone();
    out.insert(GHOST_CODE, ColorDef { code: GHOST_CODE, name: "Ghost".into(), value: 0xC8CCD2, edge: 0x7C828C, alpha: 0.07, luminance: None, finish: None });
    out
}

/// The whole model for a chapter's opening page, as a wireframe: the parts `keep` accepts keep their colour, every
/// other part is the see-through ghost colour (so only its edge lines and a faint tint show). All steps are there.
pub fn overview_model(model: &ModelData, keep: &dyn Fn(&PartInstance) -> bool) -> ModelData {
    let instances: Vec<PartInstance> = model
        .instances
        .iter()
        .map(|i| PartInstance { color: if keep(i) { i.color } else { GHOST_CODE }, ..i.clone() })
        .collect();
    ModelData { groups: group_instances(&instances), instances, ..model.clone() }
}

/// Projects a scene-space point to pixel coordinates (`None` behind the camera).
pub fn project(view_proj: &Mat4, p: Vec3, size: (u32, u32)) -> Option<(f32, f32)> {
    let c = *view_proj * p.extend(1.0);
    if c.w <= 1e-6 {
        return None;
    }
    Some(((c.x / c.w * 0.5 + 0.5) * size.0 as f32, (1.0 - (c.y / c.w * 0.5 + 0.5)) * size.1 as f32))
}

fn put(px: &mut [u8], size: (u32, u32), x: i32, y: i32, rgba: [u8; 4]) {
    if x < 0 || y < 0 || x >= size.0 as i32 || y >= size.1 as i32 {
        return;
    }
    let i = ((y as u32 * size.0 + x as u32) * 4) as usize;
    px[i..i + 4].copy_from_slice(&rgba);
}

fn disc(px: &mut [u8], size: (u32, u32), cx: f32, cy: f32, r: f32, rgba: [u8; 4]) {
    let (x0, x1, y0, y1) = ((cx - r).floor() as i32, (cx + r).ceil() as i32, (cy - r).floor() as i32, (cy + r).ceil() as i32);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if dx * dx + dy * dy <= r * r {
                put(px, size, x, y, rgba);
            }
        }
    }
}

/// Draws a line of `width` px; `dash` = (on, off) lengths in px for a dotted guide.
pub fn draw_line(px: &mut [u8], size: (u32, u32), a: (f32, f32), b: (f32, f32), width: f32, rgba: [u8; 4], dash: Option<(f32, f32)>) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        return;
    }
    let step = (width * 0.25).max(0.5);
    let n = (len / step).ceil() as usize;
    for k in 0..=n {
        let d = (k as f32 * step).min(len);
        if let Some((on, off)) = dash {
            if d % (on + off) >= on {
                continue;
            }
        }
        let t = d / len;
        disc(px, size, a.0 + dx * t, a.1 + dy * t, width * 0.5, rgba);
    }
}

/// Draws an arrow from `from` to `to` (pixels) with a filled head at `to`.
pub fn draw_arrow(px: &mut [u8], size: (u32, u32), from: (f32, f32), to: (f32, f32), width: f32, rgba: [u8; 4]) {
    draw_arrow_dashed(px, size, from, to, width, rgba, None);
}

/// An arrow whose shaft may be dotted (`dash` = on, off lengths in px): the head is always solid.
/// That is the look of the helper arrows of a 3D gizmo.
pub fn draw_arrow_dashed(px: &mut [u8], size: (u32, u32), from: (f32, f32), to: (f32, f32), width: f32, rgba: [u8; 4], dash: Option<(f32, f32)>) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        return;
    }
    let (ux, uy) = (dx / len, dy / len);
    let head = (width * 4.0).min(len * 0.6);
    let base = (to.0 - ux * head, to.1 - uy * head);
    draw_line(px, size, from, base, width, rgba, dash);
    // head: a triangle, filled by scanning its bounding box
    let half = head * 0.45;
    let (lx, ly) = (base.0 - uy * half, base.1 + ux * half);
    let (rx, ry) = (base.0 + uy * half, base.1 - ux * half);
    let sign = |p: (f32, f32), a: (f32, f32), b: (f32, f32)| (p.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (p.1 - b.1);
    let (x0, x1) = (lx.min(rx).min(to.0).floor() as i32, lx.max(rx).max(to.0).ceil() as i32);
    let (y0, y1) = (ly.min(ry).min(to.1).floor() as i32, ly.max(ry).max(to.1).ceil() as i32);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let (d1, d2, d3) = (sign(p, (lx, ly), (rx, ry)), sign(p, (rx, ry), to), sign(p, to, (lx, ly)));
            let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
            let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
            if !(neg && pos) {
                put(px, size, x, y, rgba);
            }
        }
    }
}

/// One arrow of a notice, in scene space (Y up, the space the camera looks at).
pub struct SceneArrow {
    pub from: Vec3,
    pub to: Vec3,
    pub dashed: bool,
}

/// A turn of the view drawn in the picture itself: an arrow on a ring round the model.
pub struct WrapArrow {
    /// The middle of the model's foot (scene space, Y up): the ring of a turn about the vertical goes there.
    pub centre: Vec3,
    /// The middle of the model: the rings of a tilt, or of a turn and a tilt at once, go there.
    pub middle: Vec3,
    /// The ring's radius.
    pub radius: f32,
    /// How far the model turned about the vertical, degrees; positive goes to the left in front of the model.
    pub degrees: f32,
    /// How far the view tilted, degrees; positive (the view comes up) goes down in front of the model.
    pub pitch: f32,
    /// The camera's right, horizontal (unit): the tilt's ring is turned a little from it so it is not seen edge-on.
    pub right: Vec3,
}

/// A turn or a tilt smaller than this (degrees) draws nothing.
pub const WRAP_MIN: f32 = 5.0;

impl WrapArrow {
    /// Whether there is anything to draw.
    pub fn is_visible(&self) -> bool {
        self.degrees.abs() >= WRAP_MIN || self.pitch.abs() >= WRAP_MIN
    }
}

/// Draws a [`WrapArrow`]: an arc of a ring seen in perspective, centred on the part of the ring nearest to the
/// reader, swelling towards a solid head, over the whole ring faint and dotted. A turn about the vertical is a
/// flat ring at the model's foot; a tilt is an upright ring at its middle, turned 40 degrees from the picture's
/// plane; both at once are one ring about the axis that averages the two, as long as the two angles together.
pub fn draw_wrap_arrow(px: &mut [u8], size: (u32, u32), view_proj: &Mat4, a: &WrapArrow, rgba: [u8; 4]) {
    let (yaw_on, pitch_on) = (a.degrees.abs() >= WRAP_MIN, a.pitch.abs() >= WRAP_MIN);
    if !yaw_on && !pitch_on {
        return;
    }
    // the tilt's axis: the camera's right, brought round towards the depth
    let toward = Vec3::Y.cross(a.right);
    let tilt_axis = (a.right * 40f32.to_radians().cos() + toward * 40f32.to_radians().sin()).normalize_or_zero();
    let (yaw, pitch) = (if yaw_on { a.degrees } else { 0.0 }, if pitch_on { a.pitch } else { 0.0 });
    let (axis, centre, degrees) = match (yaw_on, pitch_on) {
        (true, false) => (Vec3::Y, a.centre, yaw),
        (false, true) => (tilt_axis, a.middle, pitch),
        _ => ((Vec3::Y * yaw.to_radians() + tilt_axis * pitch.to_radians()).normalize_or_zero(), a.middle, yaw.hypot(pitch)),
    };
    if axis == Vec3::ZERO {
        return;
    }
    // where the head goes on the picture: to the left for a positive turn, down for a positive tilt
    let want = (-yaw, pitch);
    let e1 = axis.cross(if axis.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).normalize();
    let e2 = axis.cross(e1);
    let span = degrees.min(300.0).to_radians();
    let n = ((span.to_degrees() / 2.0) as usize).max(6);
    // the ring is made smaller until the whole arc, head included, is inside the picture
    let margin = size.0.min(size.1) as f32 * 0.08;
    let inside = |p: &(f32, f32)| p.0 >= margin && p.1 >= margin && p.0 <= size.0 as f32 - margin && p.1 <= size.1 as f32 - margin;
    let depth = |p: Vec3| (*view_proj * p.extend(1.0)).w;
    let mut radius = a.radius;
    let mut pts: Vec<(f32, f32)> = vec![];
    for _ in 0..12 {
        let at = |phi: f32| centre + radius * (e1 * phi.cos() + e2 * phi.sin());
        // the nearest point of the ring: the lowest on the picture for a flat ring, else the closest to the eye
        let front = (0..120)
            .map(|k| k as f32 * std::f32::consts::TAU / 120.0)
            .filter_map(|phi| project(view_proj, at(phi), size).map(|p| (phi, if axis == Vec3::Y { -p.1 } else { depth(at(phi)) })))
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(phi, _)| phi);
        let Some(front) = front else { return };
        pts = (0..=n).filter_map(|k| project(view_proj, at(front - span / 2.0 + span * k as f32 / n as f32), size)).collect();
        if pts.len() > n && pts.iter().all(inside) {
            break;
        }
        radius *= 0.88;
    }
    if pts.len() < 4 || !pts.iter().all(inside) {
        return;
    }
    // the whole ring, faint and dotted, so the arrow reads as wound round the model
    let ring: Vec<(f32, f32)> = (0..=96)
        .filter_map(|k| {
            let phi = k as f32 * std::f32::consts::TAU / 96.0;
            project(view_proj, centre + radius * (e1 * phi.cos() + e2 * phi.sin()), size)
        })
        .collect();
    let thin = (size.0.min(size.1) as f32 / 400.0).max(1.5);
    for w in ring.windows(2) {
        draw_line(px, size, w[0], w[1], thin, [245, 170, 168, 255], Some((thin * 3.0, thin * 3.0)));
    }
    // the head goes the way the view moved
    let (first, last_pt) = (pts[0], pts[pts.len() - 1]);
    if (last_pt.0 - first.0) * want.0 + (last_pt.1 - first.1) * want.1 < 0.0 {
        pts.reverse();
    }
    let base = (size.0.min(size.1) as f32 / 110.0).max(3.0);
    let last = pts.len() - 1;
    for k in 0..last {
        let f = k as f32 / last as f32;
        draw_line(px, size, pts[k], pts[k + 1], base * (0.5 + 1.1 * f), rgba, None);
    }
    // a solid head along the way the arc was going
    let (p, q) = (pts[last.saturating_sub(3)], pts[last]);
    let len = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt().max(1e-3);
    let (ux, uy) = ((q.0 - p.0) / len, (q.1 - p.1) / len);
    let w = base * 1.9;
    draw_arrow(px, size, (q.0 - ux * 1.0, q.1 - uy * 1.0), (q.0 + ux * w * 5.0, q.1 + uy * w * 5.0), w, rgba);
}

/// The colour the parts to outline are painted in a mask picture (see [`mask_of`]).
pub const MASK_RGB: u32 = 0xFF00FF;

/// Whether a pixel of a mask picture belongs to the parts painted with [`MASK_RGB`] (shading and the blend with the
/// paper at the borders move the colour, so it is the magenta hue that counts).
fn in_mask(p: &[u8]) -> bool {
    p[0] as i32 > p[1] as i32 + 25 && p[2] as i32 > p[1] as i32 + 25
}

/// Draws a contour round the parts painted in magenta in `mask` (same size as `px`): `width` px of `rgba`
/// outside their silhouette, and a thin darker line outside that. The parts themselves keep their colours.
pub fn draw_outline(px: &mut [u8], mask: &[u8], size: (u32, u32), width: f32, rgba: [u8; 4], edge: [u8; 4]) {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let inside: Vec<bool> = mask.chunks_exact(4).map(in_mask).collect();
    let at = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && inside[(y * w + x) as usize];
    let reach = width + 1.0;
    let r = reach.ceil() as i32;
    // 0: nothing, 1: the dark line, 2: the contour
    let mut ring = vec![0u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            if !at(x, y) || (at(x - 1, y) && at(x + 1, y) && at(x, y - 1) && at(x, y + 1)) {
                continue;
            }
            // a pixel on the silhouette's border: everything within reach of it is the contour
            for dy in -r..=r {
                for dx in -r..=r {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx < 0 || yy < 0 || xx >= w || yy >= h || at(xx, yy) {
                        continue;
                    }
                    let d = ((dx * dx + dy * dy) as f32).sqrt();
                    let level = if d <= width { 2 } else if d <= reach { 1 } else { 0 };
                    let cell = &mut ring[(yy * w + xx) as usize];
                    *cell = (*cell).max(level);
                }
            }
        }
    }
    for (i, level) in ring.iter().enumerate() {
        match level {
            2 => px[i * 4..i * 4 + 4].copy_from_slice(&rgba),
            1 => px[i * 4..i * 4 + 4].copy_from_slice(&edge),
            _ => {}
        }
    }
}

/// Draws the arrows of a step onto an RGBA image rendered with `view_proj`.
pub fn draw_arrows(px: &mut [u8], size: (u32, u32), view_proj: &Mat4, arrows: &[SceneArrow], rgba: [u8; 4]) {
    let width = (size.1.min(size.0) as f32 / 150.0).max(2.0);
    for a in arrows {
        if let (Some(f), Some(t)) = (project(view_proj, a.from, size), project(view_proj, a.to, size)) {
            if a.dashed {
                // a dotted shaft and a solid head
                draw_arrow_dashed(px, size, f, t, width * 0.8, rgba, Some((width * 2.2, width * 1.6)));
            } else {
                draw_arrow(px, size, f, t, width, rgba);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Camera;
    use tessera_core::colors::ColorDef;
    use tessera_core::model::SubmodelNode;

    fn inst(id: u32, color: i32, step: u32) -> PartInstance {
        PartInstance { id, part: "3001.dat".into(), color, matrix: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.], step, mirrored: false, node: 0 }
    }

    #[test]
    fn fade_pulls_towards_the_paper() {
        let paper = [1.0, 1.0, 1.0];
        assert_eq!(fade_rgb(0xFF0000, paper, 0.0), 0xFFFFFF);
        let full = fade_rgb(0xFF0000, paper, 1.0);
        // fully visible = the grey of the colour (no hue)
        assert_eq!((full >> 16) & 255, (full >> 8) & 255);
        let f = fade_rgb(0x000000, paper, 0.3);
        assert!(((f & 255) as i32 - 178).abs() <= 1, "{f:x}"); // 70 % paper
    }

    #[test]
    fn step_picture_keeps_added_colour_and_fades_the_rest() {
        let mut colors = ColorTable::new();
        colors.insert(4, ColorDef { code: 4, name: "Red".into(), value: 0xC91A09, edge: 0, alpha: 1.0, luminance: None, finish: None });
        let instances = vec![inst(0, 4, 1), inst(1, 4, 2), inst(2, 4, 2), inst(3, 4, 3)];
        let nodes = vec![SubmodelNode { id: 0, name: "main".into(), parent: None, parts: 4 }];
        let m = ModelData { name: "m".into(), groups: group_instances(&instances), instances, nodes, step_count: 3, missing: vec![], primitives: Default::default() };
        let p = step_picture_model(&m, &colors, 2, 0.3, [1.0; 3], &[2], 0xFFD400, None);
        // a picture of one block leaves the other parts out
        let only_odd = |i: &PartInstance| i.id % 2 == 1;
        let q = step_picture_model(&m, &colors, 2, 0.3, [1.0; 3], &[], 0xFFD400, Some(&only_odd));
        assert_eq!(q.instances.iter().map(|i| i.id).collect::<Vec<_>>(), vec![1]);
        assert_eq!(p.instances.len(), 3); // step 3 dropped
        assert!(p.instances[0].color >= 0x200_0000); // faded: direct colour
        assert_eq!(p.instances[1].color, 4); // added: untouched
        assert_eq!(p.instances[2].color, direct_code(0xFFD400)); // highlighted
        assert_eq!(p.instances[2].id, 2);
    }

    #[test]
    fn wrap_arrow_draws_for_a_turn_a_tilt_and_both_but_not_for_a_few_degrees() {
        let cam = Camera::fit(Vec3::ZERO, 10.0);
        let size = (200u32, 200u32);
        let drawn = |yaw: f32, pitch: f32| {
            let mut px = vec![255u8; (size.0 * size.1 * 4) as usize];
            let a = WrapArrow { centre: Vec3::new(0.0, -2.0, 0.0), middle: Vec3::ZERO, radius: 3.0, degrees: yaw, pitch, right: cam.right() };
            draw_wrap_arrow(&mut px, size, &cam.view_proj(1.0), &a, [229, 57, 53, 255]);
            px.chunks(4).any(|p| p[..3] != [255, 255, 255])
        };
        assert!(drawn(90.0, 0.0));
        assert!(drawn(0.0, 40.0));
        assert!(drawn(60.0, -30.0));
        assert!(!drawn(3.0, 2.0));
    }

    #[test]
    fn outline_goes_round_the_mask_and_leaves_the_inside_alone() {
        let size = (20u32, 20u32);
        let mut mask = vec![255u8; 20 * 20 * 4];
        let mut px = vec![200u8; 20 * 20 * 4];
        for y in 8..12 {
            for x in 8..12 {
                let i = (y * 20 + x) * 4;
                mask[i..i + 4].copy_from_slice(&[255, 0, 255, 255]);
                px[i..i + 4].copy_from_slice(&[10, 20, 30, 255]);
            }
        }
        draw_outline(&mut px, &mask, size, 2.0, [255, 200, 0, 255], [150, 100, 0, 255]);
        let at = |x: usize, y: usize| px[(y * 20 + x) * 4..(y * 20 + x) * 4 + 4].to_vec();
        assert_eq!(at(9, 9), vec![10, 20, 30, 255], "the part keeps its colour");
        assert_eq!(at(7, 9), vec![255, 200, 0, 255], "the contour is just outside");
        assert_eq!(at(1, 1), vec![200, 200, 200, 200], "far away nothing changes");
    }

    #[test]
    fn projection_puts_the_target_in_the_middle() {
        let cam = Camera::fit(Vec3::new(10.0, 20.0, 30.0), 50.0);
        let (x, y) = project(&cam.view_proj(1.0), cam.target, (200, 100)).unwrap();
        assert!((x - 100.0).abs() < 0.5 && (y - 50.0).abs() < 0.5);
        let behind = cam.eye() + (cam.eye() - cam.target);
        assert!(project(&cam.view_proj(1.0), behind, (200, 100)).is_none());
    }

    #[test]
    fn arrows_paint_pixels_and_dashes_leave_gaps() {
        let size = (100u32, 40u32);
        let mut solid = vec![0u8; (size.0 * size.1 * 4) as usize];
        draw_arrow(&mut solid, size, (5.0, 20.0), (95.0, 20.0), 3.0, [255, 0, 0, 255]);
        let painted = |px: &[u8]| px.chunks_exact(4).filter(|p| p[3] != 0).count();
        assert!(painted(&solid) > 200);
        assert_eq!(solid[((20 * size.0 + 50) * 4 + 3) as usize], 255);
        let mut dashed = vec![0u8; (size.0 * size.1 * 4) as usize];
        draw_line(&mut dashed, size, (5.0, 20.0), (95.0, 20.0), 3.0, [0, 0, 0, 255], Some((6.0, 6.0)));
        let row: Vec<bool> = (5..95).map(|x| dashed[((20 * size.0 + x) * 4 + 3) as usize] != 0).collect();
        assert!(row.iter().any(|&b| b) && row.iter().any(|&b| !b));
        // off-screen drawing is clipped, not a panic
        draw_arrow(&mut solid, size, (-50.0, -50.0), (500.0, 500.0), 3.0, [0, 0, 0, 255]);
    }
}
