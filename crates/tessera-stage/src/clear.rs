//! What keeps clear of the model: the props and stones that would go into one of its parts, and the zone under it
//! where the ground stays flat.

use crate::noise::smoothstep;
use crate::state::ModelContext;

/// The rectangle the model covers on the ground, in model radii from its centre. Inside it, grown by `margin`, the
/// ground is level with the model's base; over the next `blend` it comes back to what it would be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footprint {
    min: [f64; 2],
    max: [f64; 2],
    blend: f64,
}

/// Least width of the way back to the natural ground, in model radii.
const BLEND: f64 = 0.6;

impl Footprint {
    /// Of the points of a model (`corners` of its parts); `None` without any. `margin` is at least the spacing of
    /// the ground's vertices, so that no triangle under the model has a raised corner.
    pub fn new(corners: &[[f32; 3]], ctx: &ModelContext, margin: f64) -> Option<Footprint> {
        let [lo, hi] = bounds_of(corners.iter())?;
        let at = |v: f32, k: usize| (v as f64 - ctx.center[k]) / ctx.radius;
        Some(Footprint { min: [at(lo[0], 0) - margin, at(lo[2], 2) - margin], max: [at(hi[0], 0) + margin, at(hi[2], 2) + margin], blend: margin.max(BLEND) })
    }

    /// 1 in the preserved zone, 0 away from it. `x`, `z` in model radii from the centre.
    pub fn weight(&self, x: f64, z: f64) -> f64 {
        let out = |v: f64, k: usize| (self.min[k] - v).max(v - self.max[k]).max(0.0);
        1.0 - smoothstep(0.0, self.blend, out(x, 0).hypot(out(z, 1)))
    }
}

/// The boxes of the model's parts, in the world.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Obstacles {
    boxes: Vec<[[f32; 3]; 2]>,
    /// The box of them all: what is outside it cannot touch any.
    bounds: [[f32; 3]; 2],
}

/// Room left round a part, in model radii.
const MARGIN: f64 = 0.015;

fn bounds_of<'a>(points: impl Iterator<Item = &'a [f32; 3]>) -> Option<[[f32; 3]; 2]> {
    points.fold(None, |b, p| {
        let [mut lo, mut hi] = b.unwrap_or([*p, *p]);
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
        Some([lo, hi])
    })
}

fn overlap(a: &[[f32; 3]; 2], b: &[[f32; 3]; 2]) -> bool {
    (0..3).all(|k| a[0][k] < b[1][k] && b[0][k] < a[1][k])
}

impl Obstacles {
    /// `corners`: the eight corners of each part's box, one part after the other. `radius`: the model's.
    pub fn new(corners: &[[f32; 3]], radius: f64) -> Obstacles {
        let margin = (radius * MARGIN) as f32;
        let boxes: Vec<_> = corners
            .chunks_exact(8)
            .filter_map(|c| bounds_of(c.iter()))
            .map(|[lo, hi]| [lo.map(|v| v - margin), hi.map(|v| v + margin)])
            .collect();
        let bounds = bounds_of(boxes.iter().flatten()).unwrap_or_default();
        Obstacles { boxes, bounds }
    }

    /// Whether the box `lo..hi` goes into one of the parts.
    pub fn touches(&self, lo: [f32; 3], hi: [f32; 3]) -> bool {
        let b = [lo, hi];
        !self.boxes.is_empty() && overlap(&self.bounds, &b) && self.boxes.iter().any(|p| overlap(p, &b))
    }

    /// [`Obstacles::touches`] for the box round `points`.
    pub fn touches_points(&self, points: &[[f32; 3]]) -> bool {
        bounds_of(points.iter()).is_some_and(|[lo, hi]| self.touches(lo, hi))
    }

    /// [`Obstacles::touches`] for a stone: the unit sphere through the column-major matrix `m`.
    pub fn touches_stone(&self, m: &[f32; 16]) -> bool {
        let half: [f32; 3] = std::array::from_fn(|k| (m[k] * m[k] + m[4 + k] * m[4 + k] + m[8 + k] * m[8 + k]).sqrt());
        self.touches(std::array::from_fn(|k| m[12 + k] - half[k]), std::array::from_fn(|k| m[12 + k] + half[k]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{scatter_mesh_at, scatter_mesh_clear, ModelContext, ScatterKind, ScatterSpec};

    fn cube(lo: [f32; 3], hi: [f32; 3]) -> Vec<[f32; 3]> {
        (0..8).map(|c| std::array::from_fn(|k| if c >> k & 1 == 1 { hi[k] } else { lo[k] })).collect()
    }

    #[test]
    fn the_trail_goes_just_under_the_model_and_comes_back_beside_it() {
        let ctx = ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 };
        let zone = Footprint::new(&cube([-50.0, 0.0, -90.0], [50.0, 60.0, 90.0]), &ctx, 0.25).unwrap();
        assert_eq!((zone.weight(0.0, 0.0), zone.weight(0.7, 1.1), zone.weight(3.0, 0.0)), (1.0, 1.0, 0.0));
        let spec = crate::TrailSpec::default();
        let top = |m: crate::TerrainMesh, near: bool| m.positions.iter().filter(|p| (p[0].hypot(p[2]) < 60.0) == near).map(|p| p[1]).fold(f32::MIN, f32::max);
        let flat = |_: f64, _: f64| 0.0;
        assert!(top(crate::trail_mesh(&spec, &ctx, &flat), true) > 0.5, "without a zone the path rises over the model's base");
        assert!(top(crate::trail_mesh_clear(&spec, &ctx, &flat, Some(&zone)), true) < 0.5);
        assert_eq!(top(crate::trail_mesh_clear(&spec, &ctx, &flat, Some(&zone)), false), top(crate::trail_mesh(&spec, &ctx, &flat), false));
    }

    #[test]
    fn only_what_goes_into_a_part_is_left_out_and_the_rest_does_not_move() {
        let ctx = ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 };
        let spec = ScatterSpec { kind: ScatterKind::Pebble, size: 0.1, size_var: 0.3, colors: vec![0x888888], ..ScatterSpec::default() };
        let points = [(0.0, 0.0), (2.0, 0.0), (-2.0, 0.0)];
        // a wheel standing on the first pebble
        let wheel = Obstacles::new(&cube([-20.0, 0.0, -5.0], [20.0, 40.0, 5.0]), ctx.radius);
        let all = scatter_mesh_at(&spec, &ctx, &|_, _| 0.0, &points);
        let clear = scatter_mesh_clear(&spec, &ctx, &|_, _| 0.0, &points, &wheel);
        let one = all.positions.len() / 3;
        assert_eq!(clear.positions, all.positions[one..], "the two others are where they were");
        assert_eq!(clear.indices.len(), all.indices.len() / 3 * 2);
        assert!(clear.indices.iter().all(|&i| (i as usize) < clear.positions.len()));
        assert!(!wheel.touches_stone(&[4.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 60.0, 0.0, 0.0, 1.0]));
        assert!(wheel.touches_stone(&[4.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 23.0, 0.0, 0.0, 1.0]));
    }
}
