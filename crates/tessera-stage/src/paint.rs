//! Paint on the ground: lines, arrows, chevrons, hatching and parking bays, as exact flat polygons that follow the relief.
//!
//! Coordinates are model radii on the ground plane, `[x, z]`, like the solids. An angle is in degrees: 0 points toward +Z,
//! 90 toward +X. Shapes that share a colour, a wear and a layer are drawn as one mesh.

use crate::mesh::rgb;
use crate::state::{MaterialSpec, ModelContext};
use crate::terrain::TerrainMesh;

type P = [f64; 2];

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaintShape {
    /// A rectangle centred on `at`: `size` is across and along the direction `angle`.
    Rect { at: P, size: P, #[serde(default)] angle: f64 },
    /// A line through `points` with mitred corners; `dash` is (painted, gap) lengths.
    Line { points: Vec<P>, width: f64, #[serde(default)] dash: Option<P> },
    /// A road arrow centred on `at`, pointing toward `angle`: a shaft `width` wide and a head (`head`: width, length).
    Arrow { at: P, angle: f64, length: f64, width: f64, head: P },
    /// A chevron whose point is at `at`, toward `angle`: arms `width` apart at their ends, running back by `depth`.
    Chevron { at: P, angle: f64, width: f64, depth: f64, thickness: f64 },
    /// Hatching clipped to a rectangle: stripes `stripe` wide every `stripe + gap`, turned by `slant` degrees from across
    /// (0: a crossing's bars, 45: hazard stripes).
    Zebra { at: P, size: P, #[serde(default)] angle: f64, stripe: f64, gap: f64, #[serde(default)] slant: f64 },
    /// A row of `count` parking bays centred on `at`, opening onto the side opposite to `angle`: `width` each, `depth` long.
    Bays { at: P, angle: f64, count: u32, width: f64, depth: f64, line: f64, #[serde(default)] back_line: bool },
}

impl Default for PaintShape {
    fn default() -> Self {
        PaintShape::Rect { at: [0.0, 0.0], size: [1.0, 1.0], angle: 0.0 }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PaintSpec {
    pub id: String,
    pub shape: PaintShape,
    pub color: u32,
    pub roughness: f64,
    /// How worn the paint is, 0 (new) to 1: the ground shows through in patches.
    pub wear: f64,
    /// Paint of a higher layer lies over a lower one (lines over a painted bay).
    pub layer: u8,
    pub visible: bool,
    /// Concrete or asphalt of its own (a road laid on grass); without one the paint only takes the puddles and stains of the ground.
    pub material: Option<MaterialSpec>,
}

impl Default for PaintSpec {
    fn default() -> Self {
        PaintSpec { id: String::new(), shape: PaintShape::default(), color: 0xdddddd, roughness: 0.6, wear: 0.0, layer: 0, visible: true, material: None }
    }
}

/// The paint of one colour, wear and layer.
#[derive(Debug, Clone, PartialEq)]
pub struct PaintBatch {
    pub color: u32,
    pub roughness: f64,
    pub wear: f64,
    pub material: Option<MaterialSpec>,
    pub mesh: TerrainMesh,
}

/// Height of the first layer above the ground, and between two layers, in model radii.
const LIFT: f64 = 0.0025;
const LAYER: f64 = 0.0016;
/// Longest edge of a triangle on a ground with a relief, in model radii.
const DRAPE: f64 = 0.4;

/// The frame of a shape: `(across, along)` to ground coordinates.
fn frame(at: P, angle: f64) -> impl Fn(f64, f64) -> P {
    let (s, c) = angle.to_radians().sin_cos();
    move |u, v| [at[0] + u * c + v * s, at[1] - u * s + v * c]
}

fn rect(at: P, size: P, angle: f64) -> Vec<P> {
    let f = frame(at, angle);
    let (w, l) = (size[0] / 2.0, size[1] / 2.0);
    vec![f(-w, -l), f(w, -l), f(w, l), f(-w, l)]
}

/// The part of a convex polygon where `keep` is positive or zero (`keep` is linear).
fn clip(poly: &[P], keep: impl Fn(P) -> f64) -> Vec<P> {
    let mut out = Vec::new();
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (da, db) = (keep(a), keep(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            let t = da / (da - db);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

/// A polyline `width` wide as one quad per segment, the corners mitred (limited on very sharp turns).
fn stroke(points: &[P], width: f64) -> Vec<Vec<P>> {
    let mut pts: Vec<P> = Vec::new();
    for &p in points {
        if pts.last().is_none_or(|q| (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-9) {
            pts.push(p);
        }
    }
    if pts.len() < 2 {
        return Vec::new();
    }
    let normals: Vec<P> = pts
        .windows(2)
        .map(|s| {
            let (dx, dz) = (s[1][0] - s[0][0], s[1][1] - s[0][1]);
            let l = dx.hypot(dz);
            [-dz / l, dx / l]
        })
        .collect();
    let offset = |i: usize| -> P {
        let a = normals[i.saturating_sub(1).min(normals.len() - 1)];
        let b = normals[i.min(normals.len() - 1)];
        let k = width / 2.0 / (1.0 + a[0] * b[0] + a[1] * b[1]).max(0.25);
        [(a[0] + b[0]) * k, (a[1] + b[1]) * k]
    };
    (0..pts.len() - 1)
        .map(|i| {
            let (p, q, o, r) = (pts[i], pts[i + 1], offset(i), offset(i + 1));
            vec![[p[0] + o[0], p[1] + o[1]], [q[0] + r[0], q[1] + r[1]], [q[0] - r[0], q[1] - r[1]], [p[0] - o[0], p[1] - o[1]]]
        })
        .collect()
}

/// The painted pieces of a polyline.
fn dashes(points: &[P], on: f64, off: f64) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    let mut piece: Vec<P> = points.first().copied().into_iter().collect();
    let (mut painted, mut left) = (true, on);
    for s in points.windows(2) {
        let (mut a, b) = (s[0], s[1]);
        let mut len = (b[0] - a[0]).hypot(b[1] - a[1]);
        while len > left {
            let t = left / len;
            a = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            len -= left;
            if painted {
                piece.push(a);
                out.push(std::mem::take(&mut piece));
            } else {
                piece = vec![a];
            }
            painted = !painted;
            left = if painted { on } else { off };
        }
        left -= len;
        if painted {
            piece.push(b);
        }
    }
    if painted && piece.len() > 1 {
        out.push(piece);
    }
    out
}

impl PaintShape {
    /// The shape moved by `point` and turned by `turn` degrees.
    pub(crate) fn moved(&mut self, point: &dyn Fn(P) -> P, turn: f64) {
        match self {
            PaintShape::Line { points, .. } => points.iter_mut().for_each(|p| *p = point(*p)),
            PaintShape::Rect { at, angle, .. } | PaintShape::Arrow { at, angle, .. } | PaintShape::Chevron { at, angle, .. } | PaintShape::Zebra { at, angle, .. } | PaintShape::Bays { at, angle, .. } => {
                *at = point(*at);
                *angle += turn;
            }
        }
    }

    /// The shape as convex polygons on the ground plane. Empty for sizes that paint nothing.
    pub fn polygons(&self) -> Vec<Vec<P>> {
        match self {
            PaintShape::Rect { at, size, angle } => {
                if size[0] > 0.0 && size[1] > 0.0 {
                    vec![rect(*at, *size, *angle)]
                } else {
                    Vec::new()
                }
            }
            PaintShape::Line { points, width, dash } => {
                if *width <= 0.0 {
                    return Vec::new();
                }
                match dash {
                    // a dash shorter than a thousandth of a radius would make millions of pieces
                    Some([on, off]) if *on > 1e-3 && *off > 1e-3 => dashes(points, *on, *off).iter().flat_map(|p| stroke(p, *width)).collect(),
                    _ => stroke(points, *width),
                }
            }
            PaintShape::Arrow { at, angle, length, width, head } => {
                let f = frame(*at, *angle);
                let (tip, neck, tail) = (length / 2.0, length / 2.0 - head[1], -length / 2.0);
                let mut out = vec![vec![f(-head[0] / 2.0, neck), f(head[0] / 2.0, neck), f(0.0, tip)]];
                if neck > tail {
                    out.push(vec![f(-width / 2.0, tail), f(width / 2.0, tail), f(width / 2.0, neck), f(-width / 2.0, neck)]);
                }
                out
            }
            PaintShape::Chevron { at, angle, width, depth, thickness } => {
                let f = frame(*at, *angle);
                [-1.0, 1.0].iter().map(|side| vec![f(0.0, 0.0), f(side * width / 2.0, -depth), f(side * width / 2.0, -depth - thickness), f(0.0, -thickness)]).collect()
            }
            PaintShape::Zebra { at, size, angle, stripe, gap, slant } => {
                let period = stripe + gap;
                if *stripe <= 0.0 || period <= 1e-3 || size[0] <= 0.0 || size[1] <= 0.0 {
                    return Vec::new();
                }
                let area = rect(*at, *size, *angle);
                // bars run along the rectangle; `slant` turns them
                let (s, c) = (angle + slant).to_radians().sin_cos();
                let across = move |p: P| (p[0] - at[0]) * c - (p[1] - at[1]) * s;
                let reach = size[0].hypot(size[1]) / 2.0;
                let first = (-reach / period).floor() as i64;
                let last = (reach / period).ceil() as i64;
                (first..=last)
                    .filter_map(|k| {
                        let from = k as f64 * period - stripe / 2.0;
                        let part = clip(&clip(&area, |p| across(p) - from), |p| from + stripe - across(p));
                        (part.len() >= 3).then_some(part)
                    })
                    .collect()
            }
            PaintShape::Bays { at, angle, count, width, depth, line, back_line } => {
                if *count == 0 || *width <= 0.0 || *depth <= 0.0 || *line <= 0.0 {
                    return Vec::new();
                }
                let f = frame(*at, *angle);
                let half = *count as f64 * width / 2.0;
                let mut out: Vec<Vec<P>> = (0..=(*count).min(1000))
                    .map(|k| {
                        let u = -half + k as f64 * width;
                        vec![f(u - line / 2.0, -depth / 2.0), f(u + line / 2.0, -depth / 2.0), f(u + line / 2.0, depth / 2.0), f(u - line / 2.0, depth / 2.0)]
                    })
                    .collect();
                if *back_line {
                    let (a, b) = (-half - line / 2.0, half + line / 2.0);
                    out.push(vec![f(a, depth / 2.0), f(b, depth / 2.0), f(b, depth / 2.0 + line), f(a, depth / 2.0 + line)]);
                }
                out
            }
        }
    }
}

/// Splits a triangle until no edge is longer than `max`, so that it can lie on a relief.
fn drape(tri: [P; 3], max: f64, depth: u32, out: &mut Vec<[P; 3]>) {
    let len = |i: usize| (tri[(i + 1) % 3][0] - tri[i][0]).hypot(tri[(i + 1) % 3][1] - tri[i][1]);
    let longest = (0..3).max_by(|&a, &b| len(a).total_cmp(&len(b))).unwrap_or(0);
    if depth == 0 || len(longest) <= max {
        out.push(tri);
        return;
    }
    let (a, b, c) = (tri[longest], tri[(longest + 1) % 3], tri[(longest + 2) % 3]);
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    drape([a, m, c], max, depth - 1, out);
    drape([m, b, c], max, depth - 1, out);
}

/// The meshes of a ground's paint round a model. `height` is the ground's height (model radii) at `(x, z)`; `flat` says the
/// ground has no relief, so the polygons need no subdivision.
pub fn paint_batches(specs: &[PaintSpec], ctx: &ModelContext, height: &dyn Fn(f64, f64) -> f64, flat: bool) -> Vec<PaintBatch> {
    let mut batches: Vec<(u8, PaintBatch)> = Vec::new();
    for spec in specs.iter().filter(|s| s.visible) {
        let wear = spec.wear.clamp(0.0, 1.0);
        let found = batches.iter().position(|(l, b)| *l == spec.layer && b.color == spec.color && b.roughness == spec.roughness && b.wear == wear && b.material == spec.material);
        let at = found.unwrap_or_else(|| {
            batches.push((spec.layer, PaintBatch { color: spec.color, roughness: spec.roughness, wear, material: spec.material, mesh: TerrainMesh::default() }));
            batches.len() - 1
        });
        let mesh = &mut batches[at].1.mesh;
        let lift = LIFT + LAYER * spec.layer as f64;
        for poly in spec.shape.polygons() {
            let mut tris = Vec::new();
            for i in 1..poly.len().saturating_sub(1) {
                let tri = [poly[0], poly[i], poly[i + 1]];
                if flat {
                    tris.push(tri);
                } else {
                    drape(tri, DRAPE, 10, &mut tris);
                }
            }
            for [x, z] in tris.into_iter().flatten() {
                let world = [(ctx.center[0] + x * ctx.radius) as f32, (ctx.ground_y + (height(x, z) + lift) * ctx.radius) as f32, (ctx.center[2] + z * ctx.radius) as f32];
                mesh.indices.push(mesh.positions.len() as u32);
                mesh.positions.push(world);
                mesh.normals.push([0.0, 1.0, 0.0]);
                mesh.tints.push([1.0; 3]);
                mesh.local.push([0.0, 0.0]);
                mesh.uv.push([world[0], world[2]]);
            }
        }
    }
    batches.sort_by_key(|(layer, _)| *layer);
    batches.into_iter().map(|(_, b)| b).filter(|b| !b.mesh.indices.is_empty()).collect()
}

/// The colour of a batch as sRGB components, for drawings that do not use the renderer.
pub fn paint_rgb(batch: &PaintBatch) -> [f32; 3] {
    rgb(batch.color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(p: &[P]) -> f64 {
        (0..p.len()).map(|i| p[i][0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * p[i][1]).sum::<f64>().abs() / 2.0
    }

    fn total(s: PaintShape) -> f64 {
        s.polygons().iter().map(|p| area(p)).sum()
    }

    #[test]
    fn shapes_cover_the_area_they_describe() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} instead of {b}");
        near(total(PaintShape::Rect { at: [1.0, 2.0], size: [2.0, 3.0], angle: 30.0 }), 6.0);
        // a bent line keeps its width through the mitred corner
        near(total(PaintShape::Line { points: vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0]], width: 0.1, dash: None }), 0.4);
        // half of a dashed line is painted, across a corner too
        near(total(PaintShape::Line { points: vec![[0.0, 0.0], [4.0, 0.0]], width: 0.1, dash: Some([0.5, 0.5]) }), 0.2);
        near(total(PaintShape::Chevron { at: [0.0, 0.0], angle: 180.0, width: 1.0, depth: 0.3, thickness: 0.2 }), 0.2);
        near(total(PaintShape::Arrow { at: [0.0, 0.0], angle: 90.0, length: 2.0, width: 0.2, head: [0.8, 0.5] }), 0.2 * 1.5 + 0.8 * 0.5 / 2.0);
        // hatching stays inside its rectangle, whatever its slant
        let zebra = PaintShape::Zebra { at: [0.0, 0.0], size: [1.0, 2.0], angle: 0.0, stripe: 0.2, gap: 0.2, slant: 45.0 };
        assert!(zebra.polygons().iter().flatten().all(|p| p[0].abs() <= 0.5 + 1e-9 && p[1].abs() <= 1.0 + 1e-9));
        let t = total(zebra);
        assert!(t > 0.7 && t < 1.3, "about half of 2.0: {t}");
    }

    #[test]
    fn paint_of_one_colour_is_one_mesh_lying_on_the_ground() {
        let ctx = ModelContext { center: [0.0, 50.0, 0.0], radius: 100.0, ground_y: 10.0 };
        let white = |id: &str, x: f64| PaintSpec { id: id.into(), shape: PaintShape::Rect { at: [x, 0.0], size: [0.1, 2.0], angle: 0.0 }, ..PaintSpec::default() };
        let dark = PaintSpec { color: 0x222222, shape: PaintShape::Rect { at: [0.0, 0.0], size: [3.0, 3.0], angle: 0.0 }, ..PaintSpec::default() };
        let over = PaintSpec { layer: 1, ..white("c", 0.5) };
        let batches = paint_batches(&[over, white("a", 1.0), white("b", -1.0), dark], &ctx, &|_, _| 0.0, true);
        assert_eq!(batches.len(), 3);
        assert_eq!(batches[0].mesh.indices.len(), 12, "the two white lines together");
        assert!(batches[2].mesh.positions[0][1] > batches[0].mesh.positions[0][1], "the higher layer is drawn last and lies higher");
        assert!(batches.iter().all(|b| b.mesh.positions.iter().all(|p| p[1] > 10.0 && p[1] < 11.0)));
        // on a relief the triangles are split and follow it
        let draped = paint_batches(&[white("a", 0.0)], &ctx, &|_, z| z * 0.1, false);
        assert!(draped[0].mesh.indices.len() > 6);
        assert!(draped[0].mesh.positions.iter().any(|p| p[1] > 19.0));
    }
}
