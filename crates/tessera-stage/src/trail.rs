//! A trail across the ground: a winding path that starts narrow on one side, runs through the model's centre and goes on to the
//! other side. It is painted on the ground itself, coloured like trodden earth (ruts in the middle, darker and greener
//! edges), and the vegetation of `scatter` keeps off it. It follows whatever relief the ground has, so it also works on dunes.

use crate::noise::{fbm2, smoothstep};
use crate::state::ModelContext;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TrailSpec {
    /// Shown or not.
    pub enabled: bool,
    /// The direction it runs in through the centre: degrees, 0 = toward +Z (the camera's side), turning toward +X. It starts
    /// on the opposite side, narrow, and widens.
    pub angle: f64,
    /// Whole length, in model radii (half on each side of the centre).
    pub length: f64,
    /// Only the half that goes toward `angle`: the path starts at the model and goes out, instead of crossing the scene.
    pub from_model: bool,
    /// Width, in model radii.
    pub width: f64,
    /// How far it winds sideways, and the length of one winding, in model radii.
    pub meander: f64,
    pub wave: f64,
    /// Earth colour (`0xRRGGBB`), tinted by the ground texture; given dark, lighting brightens it.
    pub color: u32,
    /// Distance kept free of vegetation beyond its edge, in model radii.
    pub clear: f64,
    /// How ragged its edges are (0 = a clean ribbon, 1 = bitten and uneven, with a slight raised lip).
    pub rough: f64,
    /// How much it levels the ground under it (0 = it follows every bump, 1 = a smooth, nearly straight slope along its length).
    pub level: f64,
    /// Width of the banks, beyond its edges, over which the ground blends back from the levelled path to the natural relief, in model radii.
    pub shoulder: f64,
    /// How green the banks are (0 = the earth only gets darker toward the edges, 1 = mossy edges, the default; for sand or snow).
    pub moss: f64,
    pub seed: i32,
}

impl Default for TrailSpec {
    fn default() -> Self {
        TrailSpec { enabled: true, angle: 0.0, length: 44.0, from_model: false, width: 1.5, meander: 4.5, wave: 15.0, color: 0x5a4630, clear: 0.6, rough: 0.6, level: 0.9, shoulder: 1.6, moss: 1.0, seed: 5 }
    }
}

/// Spacing of the points along the path, in model radii.
const STEP: f64 = 0.15;

/// A point of the path: where it is (model radii from the centre), how wide it is there, and its direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailPoint {
    pub x: f64,
    pub z: f64,
    /// The mean half width, and how far each edge actually goes (they differ: ragged edges). `neg` is on the
    /// side of `-perp` (perp = (-dir.z, dir.x)), `pos` on the other.
    pub half_width: f64,
    pub neg: f64,
    pub pos: f64,
    pub dir: (f64, f64),
}

fn lateral(spec: &TrailSpec, s: f64) -> f64 {
    let seed = spec.seed as f64;
    let wave = spec.wave.max(1.0);
    let tau = std::f64::consts::TAU;
    spec.meander * (0.6 * (tau * s / wave + seed * 0.9).sin() + 0.3 * (tau * s / (wave * 0.41) + seed * 1.7).sin() + 0.5 * (fbm2(s / (wave * 0.8) + seed, 3.0, spec.seed + 5, 2) - 0.5) * 2.0)
}

/// The points of the path from its start (opposite `angle`) to its end, through the centre exactly.
pub fn trail_points(spec: &TrailSpec) -> Vec<TrailPoint> {
    if !spec.enabled || spec.length <= 0.0 || spec.width <= 0.0 {
        return Vec::new();
    }
    let a = spec.angle.to_radians();
    let (dx, dz) = (a.sin(), a.cos());
    let (px, pz) = (-dz, dx);
    let origin = lateral(spec, 0.0);
    let n = ((if spec.from_model { 0.5 * spec.length } else { spec.length }) / STEP).ceil() as usize;
    let at = |s: f64| {
        let l = lateral(spec, s) - origin;
        (dx * s + px * l, dz * s + pz * l)
    };
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            // across: from -length/2 to +length/2; from the model: from the centre to +length/2 (the far half)
            let s = if spec.from_model { t * 0.5 * spec.length } else { (t - 0.5) * spec.length };
            let (x, z) = at(s);
            let (x2, z2) = at(s + 0.05);
            let l = (x2 - x).hypot(z2 - z).max(1e-9);
            // It starts narrow and widens, a little ragged, and thins again at its far end.
            let taper = if spec.from_model { 0.6 + 0.4 * smoothstep(0.0, 0.12, t) } else { 0.1 + 0.9 * smoothstep(0.0, 0.2, t) };
            let tail = 1.0 - 0.45 * smoothstep(0.88, 1.0, t);
            let ragged = 0.85 + 0.3 * fbm2(s * 1.1 + spec.seed as f64, 11.0, spec.seed + 3, 2);
            let hw = 0.5 * spec.width * taper * tail * ragged;
            // Ragged edges, each side on its own: a slow unevenness and a fine bite, so the edge never runs straight.
            let edge = |salt: f64| {
                let slow = fbm2(s * 3.2 + spec.seed as f64, salt, spec.seed + 23, 2) - 0.5;
                let fine = fbm2(s * 6.5 + salt, spec.seed as f64, spec.seed + 29, 2) - 0.5;
                (hw * (1.0 + spec.rough * (2.6 * slow + 1.0 * fine))).max(hw * 0.25)
            };
            let (neg, pos) = (edge(21.0), edge(37.0));
            TrailPoint { x, z, half_width: 0.5 * (neg + pos), neg, pos, dir: ((x2 - x) / l, (z2 - z) / l) }
        })
        .collect()
}

/// Is `(x, z)` on the path or within `clear` radii of its edge? (For the vegetation to keep off.)
pub fn near_trail(points: &[TrailPoint], clear: f64, x: f64, z: f64) -> bool {
    points.iter().any(|p| (p.x - x).hypot(p.z - z) < p.neg.max(p.pos) + clear)
}

/// The ground levelled under a trail: the height of the path along its length (smoothed over a long stretch, then drawn toward a
/// straight ramp from one end to the other), and how far each point of the ground is pulled toward it.
#[derive(Debug, Clone)]
pub struct TrailGrade {
    points: Vec<TrailPoint>,
    levels: Vec<f64>,
    strength: f64,
    shoulder: f64,
    near: Near,
}

/// The path's points sorted into squares of the ground, so that a height asks only for those around it: the
/// ground asks for every one of its vertices, most of them far from the path.
#[derive(Debug, Clone)]
struct Near {
    /// The side of a square: beyond this distance no point of the path changes the ground.
    reach: f64,
    origin: (f64, f64),
    size: (usize, usize),
    /// For each square, the points of the square and of the eight around it, in path order.
    cells: Vec<Vec<u32>>,
}

impl Near {
    fn new(points: &[TrailPoint], reach: f64) -> Near {
        let low = points.iter().fold((f64::MAX, f64::MAX), |m, p| (m.0.min(p.x), m.1.min(p.z)));
        let high = points.iter().fold((f64::MIN, f64::MIN), |m, p| (m.0.max(p.x), m.1.max(p.z)));
        // a square of margin on each side: a place there can still be within reach
        let origin = (low.0 - reach, low.1 - reach);
        let size = (((high.0 - origin.0) / reach) as usize + 2, ((high.1 - origin.1) / reach) as usize + 2);
        let mut cells = vec![Vec::new(); size.0 * size.1];
        for (i, p) in points.iter().enumerate() {
            let (cx, cz) = (((p.x - origin.0) / reach) as usize, ((p.z - origin.1) / reach) as usize);
            for z in cz.saturating_sub(1)..=(cz + 1).min(size.1 - 1) {
                for x in cx.saturating_sub(1)..=(cx + 1).min(size.0 - 1) {
                    cells[z * size.0 + x].push(i as u32);
                }
            }
        }
        Near { reach, origin, size, cells }
    }

    /// The points that may be within `reach` of `(x, z)`: all of those that are, and a few more.
    fn around(&self, x: f64, z: f64) -> &[u32] {
        let (cx, cz) = ((x - self.origin.0) / self.reach, (z - self.origin.1) / self.reach);
        if cx < 0.0 || cz < 0.0 || cx >= self.size.0 as f64 || cz >= self.size.1 as f64 {
            return &[];
        }
        &self.cells[cz as usize * self.size.0 + cx as usize]
    }
}

/// The grade of `spec` over the ground whose natural height is `base(x, z)` (model radii). `None` when the trail is off or does
/// not level (`level` 0).
pub fn trail_grade(spec: &TrailSpec, base: &dyn Fn(f64, f64) -> f64) -> Option<TrailGrade> {
    let points = trail_points(spec);
    if points.len() < 3 || spec.level <= 0.0 {
        return None;
    }
    let mut levels: Vec<f64> = points.iter().map(|p| base(p.x, p.z)).collect();
    // Smooth along the path over about 8 radii each way (three passes of a moving average: close to a Gaussian), so the bumps
    // of the relief do not go into the path.
    let window = ((8.0 / STEP) as usize).max(2);
    for _ in 0..3 {
        let prev = levels.clone();
        let n = prev.len();
        let mut run: f64 = (0..=window.min(n - 1)).map(|i| prev[i]).sum::<f64>() + prev[0] * window as f64;
        for (i, level) in levels.iter_mut().enumerate() {
            *level = run / (2 * window + 1) as f64;
            let (add, drop) = ((i + window + 1).min(n - 1), i.saturating_sub(window));
            run += prev[add] - prev[drop];
        }
    }
    // Then toward a straight ramp from each end to the middle: the profile along the path is nearly linear. The middle is anchored
    // to the natural height of the ground at the model (where it stands), so the model is never buried or lifted: around it the
    // path is exactly that ramp.
    let n = levels.len();
    let mid = (0..n).min_by(|&a, &b| (points[a].x.hypot(points[a].z)).total_cmp(&points[b].x.hypot(points[b].z))).unwrap_or(n / 2);
    let anchor = base(points[mid].x, points[mid].z);
    let (first, last) = (levels[0], levels[n - 1]);
    for (i, h) in levels.iter_mut().enumerate() {
        let ramp = if i <= mid { first + (anchor - first) * i as f64 / mid.max(1) as f64 } else { anchor + (last - anchor) * (i - mid) as f64 / (n - 1 - mid).max(1) as f64 };
        // 75% toward the ramp, fully so within a few radii of the model
        let near = (-((i as f64 - mid as f64) * STEP / 3.0).powi(2)).exp();
        let k = 0.75 + 0.25 * near;
        *h += (ramp - *h) * k;
    }
    let shoulder = spec.shoulder.max(0.05);
    let near = Near::new(&points, points.iter().map(|p| p.neg.max(p.pos)).fold(0.0, f64::max) + shoulder);
    Some(TrailGrade { points, levels, strength: spec.level.clamp(0.0, 1.0), shoulder, near })
}

impl TrailGrade {
    /// The ground's height at `(x, z)` with the path levelled into it; `base` is the natural height.
    pub fn height(&self, base: &dyn Fn(f64, f64) -> f64, x: f64, z: f64) -> f64 {
        let h = base(x, z);
        let (mut best, mut at) = (f64::MAX, 0usize);
        for &i in self.near.around(x, z) {
            let p = &self.points[i as usize];
            let d = (p.x - x).hypot(p.z - z);
            if d < best {
                best = d;
                at = i as usize;
            }
        }
        // out of reach of the path: the natural ground
        if best > self.near.reach {
            return h;
        }
        let p = self.points[at];
        let edge = p.neg.max(p.pos);
        // Fully levelled on the path, blending out over the banks; the two ends fade into the natural ground.
        let across = 1.0 - smoothstep(edge, edge + self.shoulder, best);
        let t = at as f64 / (self.points.len() - 1) as f64;
        let ends = smoothstep(0.0, 0.07, t) * (1.0 - smoothstep(0.93, 1.0, t));
        h + (self.levels[at] - h) * across * self.strength * ends
    }
}

/// The trail painted on the ground: a picture seen from above, which the ground's shader lays over its own earth. Being
/// part of the ground itself, the path can neither be pierced by the relief nor flicker over it, however bumpy it is.
#[derive(Debug, Clone, PartialEq)]
pub struct TrailPaint {
    /// The rectangle of the ground it covers, in world units: its corner of smallest `x` and `z`, and its extent.
    pub origin: [f32; 2],
    pub size: [f32; 2],
    pub width: u32,
    pub height: u32,
    /// RGBA8, rows along `+z`: the colour is a multiplier of the path's earth (128 = half of 2), alpha how much of it shows.
    pub pixels: Vec<u8>,
}

/// The finest texel, in model radii.
const TEXEL: f64 = 0.02;

/// The picture of the trail, at most `max_side` texels on its longer side; `None` when the trail is off.
pub fn trail_paint(spec: &TrailSpec, ctx: &ModelContext, max_side: u32) -> Option<TrailPaint> {
    let points = trail_points(spec);
    if points.len() < 3 {
        return None;
    }
    // A vertex of the ribbon the picture is drawn from: where it is (radii), across (-1 to 1 between the edges), along (radii).
    #[derive(Clone, Copy)]
    struct Vertex {
        x: f64,
        z: f64,
        c: f64,
        length: f64,
        u: f64,
    }
    // a little beyond the edges, where they dissolve
    const CROSS: [f64; 5] = [-1.1, -0.6, 0.0, 0.6, 1.1];
    let mut length = 0.0;
    let rows: Vec<[Vertex; 5]> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i > 0 {
                length += (p.x - points[i - 1].x).hypot(p.z - points[i - 1].z);
            }
            CROSS.map(|c| {
                let extent = if c < 0.0 { p.neg } else { p.pos };
                Vertex { x: p.x - p.dir.1 * c * extent, z: p.z + p.dir.0 * c * extent, c, length, u: i as f64 / (points.len() - 1) as f64 }
            })
        })
        .collect();
    let all = || rows.iter().flatten();
    let low = all().fold((f64::MAX, f64::MAX), |m, v| (m.0.min(v.x), m.1.min(v.z)));
    let high = all().fold((f64::MIN, f64::MIN), |m, v| (m.0.max(v.x), m.1.max(v.z)));
    let side = (high.0 - low.0).max(high.1 - low.1);
    // two empty texels all round, so that the picture ends on nothing
    let texel = (side / (max_side.max(8) - 4) as f64).max(TEXEL);
    let low = (low.0 - 2.0 * texel, low.1 - 2.0 * texel);
    let width = (((high.0 - low.0) / texel).ceil() as u32 + 2).min(max_side.max(8));
    let height = (((high.1 - low.1) / texel).ceil() as u32 + 2).min(max_side.max(8));
    let mut pixels = [96u8, 96, 96, 0].repeat((width * height) as usize);
    // how near the middle of the path each texel was drawn: where the ribbon folds over itself, the nearest wins
    let mut nearest = vec![f32::MAX; (width * height) as usize];
    let seed = spec.seed;
    let m = spec.moss.clamp(0.0, 1.0) as f32;
    let (kr, kg, kb) = (0.45 + (0.55 - 0.45) * m, 0.45 + (0.3 - 0.45) * m, 0.45 + (0.7 - 0.45) * m);
    let mut triangle = |v: [Vertex; 3]| {
        let at = v.map(|v| ((v.x - low.0) / texel - 0.5, (v.z - low.1) / texel - 0.5));
        let area = (at[1].0 - at[0].0) * (at[2].1 - at[0].1) - (at[2].0 - at[0].0) * (at[1].1 - at[0].1);
        if area.abs() < 1e-9 {
            return;
        }
        let bounds = |k: fn((f64, f64)) -> f64, last: u32| {
            let (a, b) = at.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(k(*p)), r.1.max(k(*p))));
            (a.floor().max(0.0) as u32, (b.ceil().max(0.0) as u32).min(last - 1))
        };
        let ((x0, x1), (z0, z1)) = (bounds(|p| p.0, width), bounds(|p| p.1, height));
        for j in z0..=z1 {
            for i in x0..=x1 {
                let (px, pz) = (i as f64, j as f64);
                let edge = |a: (f64, f64), b: (f64, f64)| ((b.0 - a.0) * (pz - a.1) - (px - a.0) * (b.1 - a.1)) / area;
                let w = [edge(at[1], at[2]), edge(at[2], at[0]), edge(at[0], at[1])];
                if w.iter().any(|&w| w < -1e-6) {
                    continue;
                }
                let mix = |f: fn(Vertex) -> f64| w[0] * f(v[0]) + w[1] * f(v[1]) + w[2] * f(v[2]);
                let (c, length, u) = (mix(|v| v.c), mix(|v| v.length), mix(|v| v.u));
                let k = (j * width + i) as usize;
                if c.abs() as f32 >= nearest[k] {
                    continue;
                }
                nearest[k] = c.abs() as f32;
                // Trodden earth: two ruts either side of the middle, patches of mud and dust, darker and greener toward the edges.
                let rut = (-((c.abs() - 0.45) / 0.14).powi(2)).exp() as f32;
                let patch = fbm2(c * 2.5 + seed as f64, length * 0.9, seed + 17, 3) as f32;
                let grit = fbm2(c * 9.0 + 4.0, length * 4.0, seed + 19, 2) as f32;
                let border = (c.abs().min(1.0) as f32).powi(3);
                let tone = (0.75 + 0.7 * (patch - 0.5) + 0.35 * (grit - 0.5) - 0.28 * rut).max(0.25);
                // The ends dissolve into the ground; a trail leaving the model has no fade at its start.
                let end = 1.0 - smoothstep(0.0, 0.1, 1.0 - u);
                let start = if spec.from_model { 0.0 } else { 1.0 - smoothstep(0.0, 0.1, u) };
                let cover = (1.0 - smoothstep(0.88, 1.06, c.abs())) * (1.0 - end.max(start));
                let byte = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
                pixels[k * 4..k * 4 + 4].copy_from_slice(&[byte(0.5 * tone * (1.0 - kr * border)), byte(0.5 * tone * (1.0 - kg * border)), byte(0.5 * tone * (1.0 - kb * border)), byte(cover as f32)]);
            }
        }
    };
    for pair in rows.windows(2) {
        for k in 0..CROSS.len() - 1 {
            triangle([pair[0][k], pair[0][k + 1], pair[1][k]]);
            triangle([pair[0][k + 1], pair[1][k + 1], pair[1][k]]);
        }
    }
    let world = |v: f64, c: f64| (c + v * ctx.radius) as f32;
    Some(TrailPaint {
        origin: [world(low.0, ctx.center[0]), world(low.1, ctx.center[2])],
        size: [(width as f64 * texel * ctx.radius) as f32, (height as f64 * texel * ctx.radius) as f32],
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trail_goes_through_the_centre_winds_and_starts_narrow() {
        let spec = TrailSpec::default();
        let pts = trail_points(&spec);
        assert!(pts.len() > 100);
        // through the centre, exactly
        let mid = pts[pts.len() / 2];
        assert!(mid.x.hypot(mid.z) < 0.2, "at the centre: {:?}", mid);
        // it winds: the farthest point from the straight line is clearly off it
        let a = spec.angle.to_radians();
        let (dx, dz) = (a.sin(), a.cos());
        let off = pts.iter().map(|p| (p.x * dz - p.z * dx).abs()).fold(0.0, f64::max);
        assert!(off > spec.meander * 0.4, "winding: {off}");
        // it spans its length and starts narrow, then widens
        let (first, last) = (pts[0], pts[pts.len() - 1]);
        assert!((first.x - last.x).hypot(first.z - last.z) > spec.length * 0.7);
        assert!(first.half_width < mid.half_width * 0.5, "starts narrow: {} vs {}", first.half_width, mid.half_width);
        // it starts on the side opposite its direction (angle 0 = toward +Z, so the start is at -Z)
        assert!(first.z < 0.0 && last.z > 0.0, "from -Z to +Z");
    }

    #[test]
    fn rough_edges_are_uneven_and_a_clean_ribbon_is_not() {
        let widths = |rough: f64| -> Vec<f64> { trail_points(&TrailSpec { rough, ..TrailSpec::default() }).iter().skip(100).take(100).map(|p| p.neg).collect() };
        let spread = |w: Vec<f64>| {
            let m = w.iter().sum::<f64>() / w.len() as f64;
            (w.iter().map(|x| (x - m).powi(2)).sum::<f64>() / w.len() as f64).sqrt() / m
        };
        let (clean, ragged) = (spread(widths(0.0)), spread(widths(1.0)));
        assert!(ragged > clean * 1.8 + 0.05, "ragged edges vary much more: {ragged} vs {clean}");
        // the two edges are not mirror images
        let pts = trail_points(&TrailSpec::default());
        assert!(pts.iter().skip(100).take(60).any(|p| (p.neg - p.pos).abs() > 0.1 * p.half_width));
    }

    #[test]
    fn the_vegetation_keeps_off_it_and_it_can_be_turned_off() {
        let spec = TrailSpec::default();
        let pts = trail_points(&spec);
        assert!(near_trail(&pts, 0.0, 0.0, 0.0), "the centre is on the trail");
        assert!(near_trail(&pts, 0.6, 0.0, 0.9), "within the clearing");
        assert!(!near_trail(&pts, 0.6, 30.0, 5.0), "far from it");
        assert!(trail_points(&TrailSpec { enabled: false, ..spec.clone() }).is_empty());
        let ctx = ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 };
        assert!(trail_paint(&TrailSpec { enabled: false, ..spec }, &ctx, 256).is_none());
    }

    #[test]
    fn the_paint_covers_the_path_and_nothing_else() {
        let spec = TrailSpec::default();
        let ctx = ModelContext { center: [50.0, 0.0, -30.0], radius: 100.0, ground_y: 0.0 };
        let paint = trail_paint(&spec, &ctx, 1024).unwrap();
        assert!(paint.width <= 1024 && paint.height <= 1024);
        assert_eq!(paint.pixels.len(), (paint.width * paint.height * 4) as usize);
        let cover = |x: f64, z: f64| {
            let i = (((50.0 + x * 100.0) as f32 - paint.origin[0]) / paint.size[0] * paint.width as f32) as i64;
            let j = (((-30.0 + z * 100.0) as f32 - paint.origin[1]) / paint.size[1] * paint.height as f32) as i64;
            if i < 0 || j < 0 || i >= paint.width as i64 || j >= paint.height as i64 { 0 } else { paint.pixels[(j as usize * paint.width as usize + i as usize) * 4 + 3] }
        };
        let points = trail_points(&spec);
        for p in points.iter().skip(points.len() / 5).take(points.len() * 3 / 5) {
            assert_eq!(cover(p.x, p.z), 255, "on the path at {} {}", p.x, p.z);
            let off = 2.0 * p.neg.max(p.pos) + 0.5;
            let (x, z) = (p.x - p.dir.1 * off, p.z + p.dir.0 * off);
            // (unless another bend of the path passes there)
            if !near_trail(&points, 0.3, x, z) {
                assert_eq!(cover(x, z), 0, "beside it at {x} {z}");
            }
        }
        // no empty texel is left out of the border: sampling beyond the picture finds nothing
        assert!((0..paint.width).all(|i| paint.pixels[i as usize * 4 + 3] == 0));
    }
}

#[cfg(test)]
mod grade_tests {
    use super::*;

    fn bumpy(x: f64, z: f64) -> f64 {
        0.5 * (x / 2.3).sin() * (z / 1.9).cos() + 0.25 * (x / 0.9 + z / 1.3).sin()
    }

    #[test]
    fn the_path_is_levelled_into_a_smooth_slope_and_the_far_ground_is_left_alone() {
        let spec = TrailSpec::default();
        let grade = trail_grade(&spec, &bumpy).expect("a trail that levels");
        let pts = trail_points(&spec);
        // along the middle of the path, the profile varies far less than the bumpy ground it crosses
        let (mut natural, mut levelled) = (Vec::new(), Vec::new());
        for p in pts.iter().skip(40).take(pts.len() - 80) {
            natural.push(bumpy(p.x, p.z));
            levelled.push(grade.height(&bumpy, p.x, p.z));
        }
        let spread = |v: &Vec<f64>| {
            let m = v.iter().sum::<f64>() / v.len() as f64;
            (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
        };
        assert!(spread(&levelled) < spread(&natural) * 0.35, "levelled {} vs natural {}", spread(&levelled), spread(&natural));
        // consecutive points differ very little: a gentle slope, no bumps
        let steps: f64 = levelled.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
        assert!(steps < 0.05, "no jump between neighbouring points of the path: {steps}");
        // far from the path nothing changes
        for (x, z) in [(30.0, 5.0), (-25.0, 20.0), (12.0, -34.0)] {
            assert_eq!(grade.height(&bumpy, x, z), bumpy(x, z));
        }
        // the model stands at the centre: the path is at its natural height there, never buried or lifted
        for (x, z) in [(0.0, 0.0), (0.3, -0.2), (-0.4, 0.5)] {
            assert!((grade.height(&bumpy, x, z) - bumpy(0.0, 0.0)).abs() < 0.08, "at the model: {} vs {}", grade.height(&bumpy, x, z), bumpy(0.0, 0.0));
        }
        // level 0 or off: no grade
        assert!(trail_grade(&TrailSpec { level: 0.0, ..spec.clone() }, &bumpy).is_none());
        assert!(trail_grade(&TrailSpec { enabled: false, ..spec }, &bumpy).is_none());
    }

    #[test]
    fn the_banks_blend_between_the_path_and_the_natural_ground_without_a_cliff() {
        let spec = TrailSpec { shoulder: 2.0, ..TrailSpec::default() };
        let grade = trail_grade(&spec, &bumpy).unwrap();
        let mid = trail_points(&spec)[trail_points(&spec).len() / 2];
        let perp = (-mid.dir.1, mid.dir.0);
        let heights: Vec<f64> = (0..40).map(|i| {
            let u = i as f64 * 0.15;
            grade.height(&bumpy, mid.x + perp.0 * u, mid.z + perp.1 * u)
        }).collect();
        let worst = heights.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
        assert!(worst < 0.25, "no cliff across the bank: {worst}");
    }
}

#[cfg(test)]
mod half_tests {
    use super::*;

    #[test]
    fn a_trail_from_the_model_is_the_far_half_of_the_trail() {
        let across = trail_points(&TrailSpec { angle: 90.0, ..TrailSpec::default() });
        let half = trail_points(&TrailSpec { angle: 90.0, from_model: true, ..TrailSpec::default() });
        assert!(half.len() > 20 && half.len() < across.len() * 3 / 4, "about half the points: {} of {}", half.len(), across.len());
        let start = half[0];
        assert!(start.x.hypot(start.z) < 0.2, "it starts at the model: {start:?}");
        // it only goes toward `angle` (+X here), never behind the model
        assert!(half.iter().all(|p| p.x > -0.3), "nothing behind the model");
        let end = half.last().unwrap();
        assert!(end.x > 15.0, "and goes out: {end:?}");
    }

    #[test]
    fn the_squares_change_no_height() {
        for (angle, seed, from_model) in [(0.0, 1, false), (37.0, 5, true), (112.0, 9, false)] {
            let spec = TrailSpec { enabled: true, level: 0.8, angle, seed, from_model, ..TrailSpec::default() };
            let base = |x: f64, z: f64| (x * 0.21).sin() + (z * 0.17).cos();
            let grade = trail_grade(&spec, &base).unwrap();
            let mut plain = grade.clone();
            // one square holding every point: the search over the whole path
            plain.near = Near { reach: 1e9, origin: (-5e8, -5e8), size: (1, 1), cells: vec![(0..grade.points.len() as u32).collect()] };
            for i in -150..=150 {
                for k in -150..=150 {
                    let (x, z) = (i as f64 * 0.37, k as f64 * 0.37);
                    assert_eq!(grade.height(&base, x, z), plain.height(&base, x, z), "at {x} {z}");
                }
            }
        }
    }
}
