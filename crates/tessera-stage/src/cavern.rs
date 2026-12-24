//! A cavern: a closed chamber round the model, a sphere, an ovoid or a cylinder with a domed top, seen from the inside, its walls and
//! roof rough and noisy like rock. It is a shell of triangles made on the CPU from a noise, so the rock has real relief (plates, ridges,
//! hollows), and it is coloured by vertex (slate in layers, darker in the hollows), so it needs no texture.
//!
//! Its `glow` is a light of its own that the rock gives off, an ambient light for the decor only: it brightens the walls without
//! brightening the model, which an ambient or hemisphere light cannot do.

use crate::mesh::rgb;
use crate::noise::{fbm2, value_noise};
use crate::state::ModelContext;
use crate::terrain::TerrainMesh;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CavernSpec {
    /// Shown or not.
    pub enabled: bool,
    /// Radius of the floor plan, in model radii.
    pub radius: f64,
    /// How much longer it is along Z than across (1 = round, 1.3 = an oval room).
    pub stretch: f64,
    /// Height of the roof above the floor, in model radii.
    pub height: f64,
    /// Where the widest part of the chamber lies, as a share of the height (0 = at the floor, like a dome; 0.5 = a ball).
    pub belly: f64,
    /// 0 = a smooth ovoid, 1 = straight walls under a domed roof (a cylinder).
    pub cylinder: f64,
    /// How rough the walls are: the depth of the relief, in model radii.
    pub roughness: f64,
    /// Size of the features of the relief, in model radii (small = fine grain, large = big slabs).
    pub scale: f64,
    /// Sharp plates and ridges on top of the soft relief (0-1).
    pub ridge: f64,
    /// Rock colours (`0xRRGGBB`), taken in layers and patches over the walls.
    pub colors: Vec<u32>,
    /// The light the rock gives off by itself (0 = none): the ambient light of the decor.
    pub glow: f64,
    pub seed: i32,
}

impl Default for CavernSpec {
    fn default() -> Self {
        CavernSpec { enabled: true, radius: 9.0, stretch: 1.0, height: 6.0, belly: 0.25, cylinder: 0.0, roughness: 0.7, scale: 1.6, ridge: 0.5, colors: vec![0x4a4d50, 0x55585b, 0x3d4043, 0x4d4a44], glow: 0.25, seed: 7 }
    }
}

/// Noise on a point of space, in `[-1, 1]`: three planes of 2D noise, so it has no seam and no preferred direction.
fn noise3(p: [f64; 3], seed: i32) -> f64 {
    let a = fbm2(p[0] + 7.0, p[2], seed, 3);
    let b = fbm2(p[1] + 3.0, p[0] + 5.0, seed + 11, 3);
    let c = fbm2(p[2] + 9.0, p[1] + 1.0, seed + 23, 3);
    ((a + b + c) / 3.0 - 0.5) * 3.2
}

/// Sharp plates: ridged noise (1 along the crests, 0 in the valleys), in `[0, 1]`.
fn plates(p: [f64; 3], seed: i32) -> f64 {
    let ridged = |x: f64, y: f64, s: i32| {
        let mut sum = 0.0;
        let (mut amp, mut freq) = (0.6, 1.0);
        for i in 0..3 {
            let n = value_noise(x * freq, y * freq, 4096, s + i * 7);
            let r = 1.0 - (2.0 * n - 1.0).abs();
            sum += amp * r * r;
            amp *= 0.5;
            freq *= 2.1;
        }
        sum / 1.05
    };
    ((ridged(p[0], p[2], seed + 31) + ridged(p[1], p[0], seed + 37) + ridged(p[2], p[1], seed + 41)) / 3.0).clamp(0.0, 1.0)
}

/// The point of the smooth chamber (before the relief) in the direction `(phi, theta)` (phi 0 at the top, pi at the bottom), as
/// an offset from the centre of the floor plan, in model radii.
fn base_point(c: &CavernSpec, phi: f64, theta: f64) -> [f64; 3] {
    // A superellipsoid: the exponent drops toward 0.3 as it goes from an ovoid to a cylinder.
    let e = 1.0 - 0.7 * c.cylinder.clamp(0.0, 1.0);
    let (sp, cp) = (phi.sin().max(0.0), phi.cos());
    let radial = sp.powf(e);
    // The widest part is at `belly` of the height: the top half is the roof, the lower half falls toward the floor.
    let belly = c.belly.clamp(0.0, 0.9);
    // Below the widest part the shell carries on under the floor (hidden by the ground), so the walls meet the floor at the side instead of
    // closing into a bowl above it.
    let y = if cp >= 0.0 { belly + (1.0 - belly) * cp.powf(e.max(0.5)) } else { belly - (belly + 0.35) * cp.abs().powf(e.max(0.5)) };
    [radial * theta.cos() * c.radius, y * c.height, radial * theta.sin() * c.radius * c.stretch]
}

/// The mesh of the cavern (world space, drawn as a surface, double-sided), standing on the floor under the model. Empty when it is off.
pub fn cavern_mesh(c: &CavernSpec, ctx: &ModelContext) -> TerrainMesh {
    let mut mesh = TerrainMesh::default();
    if !c.enabled || c.radius <= 0.0 || c.height <= 0.0 {
        return mesh;
    }
    let (lat, lon) = (64usize, 128usize);
    let colors: Vec<[f32; 3]> = if c.colors.is_empty() { vec![[0.3; 3]] } else { c.colors.iter().map(|&x| rgb(x)).collect() };
    let grid = |i: usize, j: usize| -> ([f64; 3], f32) {
        let phi = (i as f64 / lat as f64) * std::f64::consts::PI;
        let theta = (j % lon) as f64 / lon as f64 * std::f64::consts::TAU;
        let mut p = base_point(c, phi, theta);
        // Pushed in or out along the direction from the middle of the chamber, by a soft relief and sharp plates.
        let mid = [0.0, c.height * 0.45, 0.0];
        let d = [p[0] - mid[0], p[1] - mid[1], p[2] - mid[2]];
        let dl = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9);
        let q = [p[0] / c.scale, p[1] / c.scale, p[2] / c.scale];
        let soft = noise3(q, c.seed);
        let sharp = plates(q, c.seed) * 2.0 - 1.0;
        let n = soft * (1.0 - 0.6 * c.ridge) + sharp * 0.9 * c.ridge;
        // Less relief at the very bottom, where the wall meets the floor.
        let foot = ((p[1] / (c.height * 0.15)).clamp(0.0, 1.0)).powf(0.6);
        let k = c.roughness * n * foot;
        for a in 0..3 {
            p[a] += d[a] / dl * k;
        }
        (p, n as f32)
    };
    let world = |p: [f64; 3]| -> [f32; 3] { [(ctx.center[0] + p[0] * ctx.radius) as f32, (ctx.ground_y - 0.2 + p[1] * ctx.radius) as f32, (ctx.center[2] + p[2] * ctx.radius) as f32] };
    let n_verts = (lat + 1) * lon;
    let mut pts: Vec<[f64; 3]> = Vec::with_capacity(n_verts);
    let mut relief: Vec<f32> = Vec::with_capacity(n_verts);
    for i in 0..=lat {
        for j in 0..lon {
            let (p, n) = grid(i, j);
            pts.push(p);
            relief.push(n);
        }
    }
    let centre = [0.0, c.height * 0.45, 0.0];
    // Flat shading: every triangle is a facet with its own normal, turned toward the inside, and its own tone, so the relief reads as plates
    // and slabs of rock instead of a soft cloud.
    let mut facet = 0u32;
    let mut push = |mesh: &mut TerrainMesh, ia: usize, ib: usize, ic: usize| {
        let (p0, p1, p2) = (pts[ia], pts[ib], pts[ic]);
        let (u, v) = ([p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]], [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]]);
        let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l < 1e-9 {
            return; // no area: the poles
        }
        n = [n[0] / l, n[1] / l, n[2] / l];
        let mid = [(p0[0] + p1[0] + p2[0]) / 3.0, (p0[1] + p1[1] + p2[1]) / 3.0, (p0[2] + p1[2] + p2[2]) / 3.0];
        let to = [centre[0] - mid[0], centre[1] - mid[1], centre[2] - mid[2]];
        if n[0] * to[0] + n[1] * to[1] + n[2] * to[2] < 0.0 {
            n = [-n[0], -n[1], -n[2]];
        }
        // colour: layers of rock (horizontal beds that wobble), patches, darker in the hollows and lighter on the plates, a tone per facet
        let r = (relief[ia] + relief[ib] + relief[ic]) / 3.0;
        let bed = fbm2(mid[1] / (c.scale * 0.5) + c.seed as f64, (mid[0] + mid[2]) * 0.08, c.seed + 51, 3);
        let patch = fbm2(mid[0] / (c.scale * 2.5) + 3.0, mid[2] / (c.scale * 2.5), c.seed + 53, 2);
        let pick = ((bed * 0.6 + patch * 0.4) * colors.len() as f64 * 1.4) as usize % colors.len();
        facet = facet.wrapping_add(1);
        let jitter = 0.82 + 0.36 * crate::noise::hash2((facet % 4093) as i32, (facet / 7) as i32, c.seed);
        let shade = ((0.7 + 0.6 * r.clamp(-1.0, 1.0)) * jitter as f32).max(0.2);
        let col = colors[pick];
        let base = mesh.positions.len() as u32;
        for p in [p0, p1, p2] {
            let w = world(p);
            mesh.positions.push(w);
            mesh.normals.push([n[0] as f32, n[1] as f32, n[2] as f32]);
            mesh.tints.push([col[0] * shade, col[1] * shade, col[2] * shade]);
            mesh.local.push([0.0, 0.0]);
            mesh.uv.push([w[0], w[2]]);
        }
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
    };
    for i in 0..lat {
        for j in 0..lon {
            let (a, b, cc, d) = (i * lon + j, i * lon + (j + 1) % lon, (i + 1) * lon + j, (i + 1) * lon + (j + 1) % lon);
            push(&mut mesh, a, cc, b);
            push(&mut mesh, b, cc, d);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> ModelContext {
        ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 }
    }

    fn extent(m: &TerrainMesh) -> ([f32; 3], [f32; 3]) {
        m.positions.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])]))
    }

    #[test]
    fn the_chamber_is_a_closed_shell_that_roofs_the_model() {
        let c = CavernSpec { roughness: 0.0, ..CavernSpec::default() };
        let m = cavern_mesh(&c, &ctx());
        assert!(m.indices.len() > 20000 && m.indices.len().is_multiple_of(3));
        assert_eq!(m.positions.len(), m.indices.len(), "flat shading: every triangle has its own three vertices");
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
        assert!(m.positions.iter().all(|p| p.iter().all(|x| x.is_finite())));
        assert_eq!(m.positions.len(), m.normals.len());
        assert_eq!(m.positions.len(), m.tints.len());
        let (lo, hi) = extent(&m);
        // the roof is at the height asked, and the walls reach the radius asked (smooth shell: exact up to the grid)
        assert!((hi[1] - c.height as f32 * 100.0).abs() < 2.0, "roof height: {}", hi[1]);
        assert!(hi[0] > c.radius as f32 * 100.0 * 0.97 && lo[0] < -(c.radius as f32) * 100.0 * 0.97, "wide: {lo:?} {hi:?}");
        // it carries on under the floor (hidden by the ground): no bowl above the floor
        assert!(lo[1] < -100.0, "under the floor: {}", lo[1]);
        assert!(m.positions.iter().all(|p| p[1] > -c.height as f32 * 100.0 * 0.4), "not absurdly deep");
    }

    #[test]
    fn the_normals_face_the_inside_and_the_roughness_makes_a_relief() {
        let c = CavernSpec::default();
        let m = cavern_mesh(&c, &ctx());
        let centre = [0.0f32, c.height as f32 * 45.0, 0.0];
        let mut inward = 0;
        for (p, n) in m.positions.iter().zip(&m.normals) {
            let to = [centre[0] - p[0], centre[1] - p[1], centre[2] - p[2]];
            if n[0] * to[0] + n[1] * to[1] + n[2] * to[2] > 0.0 {
                inward += 1;
            }
        }
        assert_eq!(inward, m.normals.len(), "every normal points into the chamber");
        // with roughness the wall is not at a constant distance from the middle; without it, almost
        let spread = |c: &CavernSpec| {
            let m = cavern_mesh(c, &ctx());
            let r: Vec<f32> = m.positions.iter().filter(|p| p[1] > 150.0 && p[1] < 350.0).map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt()).collect();
            let (lo, hi) = r.iter().fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
            hi - lo
        };
        assert!(spread(&c) > spread(&CavernSpec { roughness: 0.0, ..c.clone() }) + 40.0, "the walls are rough");
    }

    #[test]
    fn the_shape_goes_from_an_ovoid_to_a_cylinder_and_off_means_nothing() {
        let wall_radius_at_half_height = |cyl: f64| {
            let c = CavernSpec { cylinder: cyl, roughness: 0.0, belly: 0.0, ..CavernSpec::default() };
            let m = cavern_mesh(&c, &ctx());
            let band: Vec<f32> = m.positions.iter().filter(|p| (p[1] - c.height as f32 * 50.0).abs() < 12.0).map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt()).collect();
            band.iter().cloned().fold(0.0, f32::max)
        };
        assert!(wall_radius_at_half_height(1.0) > wall_radius_at_half_height(0.0) + 40.0, "a cylinder is wider at mid height than an ovoid");
        assert!(cavern_mesh(&CavernSpec { enabled: false, ..CavernSpec::default() }, &ctx()).indices.is_empty());
        // a longer room
        let oval = cavern_mesh(&CavernSpec { stretch: 1.4, roughness: 0.0, ..CavernSpec::default() }, &ctx());
        let (lo, hi) = extent(&oval);
        assert!((hi[2] - lo[2]) > (hi[0] - lo[0]) * 1.3, "longer along Z");
    }
}
