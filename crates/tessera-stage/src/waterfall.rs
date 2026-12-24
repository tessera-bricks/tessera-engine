//! Waterfalls that run down the relief. A waterfall starts on a wall of the ground at a given angle round the model,
//! then follows the line of steepest descent (like water): it drops over each riser of the benches and spreads over each
//! bench, down to the floor, where a pool of foam ends it. It is a ribbon of triangles lying on the ground, coloured
//! blue and white along the flow (more white where the ground is steep), so it conforms to whatever relief it is on.
//!
//! The mesh is built on the CPU from the ground's height function, like the props of `scatter`, and drawn like any surface.
//! It is opaque and not animated by itself: `flow` slides its streaks along the stream, so keying it animates the fall.

use crate::mesh::{mix, rgb};
use crate::noise::fbm2;
use crate::state::ModelContext;
use crate::terrain::{water_shade, TerrainMesh};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WaterfallSpec {
    pub id: String,
    /// Shown or not.
    pub enabled: bool,
    /// Where it starts: degrees round the model's centre, 0 = toward +Z (the side the camera starts on), turning toward +X.
    pub angle: f64,
    /// Height it starts at, as a share (0-1) of the highest ground met along that direction: 1 = the crest.
    pub top: f64,
    /// Width at the foot, in model radii (it starts narrower).
    pub width: f64,
    /// How white the water is (0-1): foam on the steep parts.
    pub foam: f64,
    /// Slides the streaks along the stream, in lengths of streak; key it to make the water run.
    pub flow: f64,
    /// Radius of the pool of foam at the foot, in model radii (0 = none).
    pub pool: f64,
    /// Fluctuations of blue and black in the calm water (0 = flat colour).
    pub variation: f64,
    /// How far the water runs, in model radii along its course (0 = down to the floor): on a floor with dunes it would otherwise wander
    /// across them as a stream; a short length ends it as a stream at the foot of the wall.
    pub length: f64,
    /// The colour of the calm water (`0xRRGGBB`); given dark, lighting brightens it.
    pub color: u32,
    pub seed: i32,
}

impl Default for WaterfallSpec {
    fn default() -> Self {
        WaterfallSpec { id: "falls".into(), enabled: true, angle: 180.0, top: 0.85, width: 0.9, foam: 0.7, flow: 0.0, pool: 1.0, variation: 1.0, length: 0.0, color: 0x1f5a6a, seed: 3 }
    }
}

/// Spacing of the points of the stream, in model radii.
const STEP: f64 = 0.12;
/// Highest ground the stream stops at (the floor of a shaped ground is 0 to 0.06).
const FLOOR: f64 = 0.07;

fn slope_with(height: &dyn Fn(f64, f64) -> f64, x: f64, z: f64, e: f64) -> (f64, f64) {
    ((height(x + e, z) - height(x - e, z)) / (2.0 * e), (height(x, z + e) - height(x, z - e)) / (2.0 * e))
}

/// The local slope, for the ribbon's normals and the steepness of the water.
fn slope_at(height: &dyn Fn(f64, f64) -> f64, x: f64, z: f64) -> (f64, f64) {
    slope_with(height, x, z, 0.12)
}

/// The slope that steers the water: three scales, mostly the wide ones, so that the small pits and bumps of the relief do not
/// stop the stream (a pit would trap the plain steepest descent).
fn steer_slope(height: &dyn Fn(f64, f64) -> f64, x: f64, z: f64) -> (f64, f64) {
    let (a, b, c) = (slope_with(height, x, z, 0.12), slope_with(height, x, z, 0.8), slope_with(height, x, z, 2.0));
    (0.2 * a.0 + 0.5 * b.0 + 0.3 * c.0, 0.2 * a.1 + 0.5 * b.1 + 0.3 * c.1)
}

/// The points `(x, z)` of the stream, in model radii from the centre, from its source down to the floor. Empty when the
/// ground has no relief along `angle`. `max_r` bounds the search (the ground's size).
pub fn waterfall_path(spec: &WaterfallSpec, height: &dyn Fn(f64, f64) -> f64, max_r: f64) -> Vec<(f64, f64)> {
    let a = spec.angle.to_radians();
    let (dx, dz) = (a.sin(), a.cos());
    let n = (max_r / 0.1) as usize;
    let along: Vec<f64> = (0..=n).map(|i| height(dx * i as f64 * 0.1, dz * i as f64 * 0.1)).collect();
    let peak = along.iter().cloned().fold(f64::MIN, f64::max);
    if peak < 0.3 {
        return Vec::new();
    }
    let want = peak * spec.top.clamp(0.05, 0.97);
    let Some(mut start) = along.iter().position(|&h| h >= want) else { return Vec::new() };
    // On the plateau or the crest the ground is flat and the water has no way to go: back toward the model to the edge, where the
    // ground begins to fall, and the water starts there (it then runs over the edge).
    while start > 0 {
        let p = (dx * start as f64 * 0.1, dz * start as f64 * 0.1);
        let g = steer_slope(height, p.0, p.1);
        if g.0.hypot(g.1) > 0.04 {
            break;
        }
        start -= 1;
    }
    let mut p = (dx * start as f64 * 0.1, dz * start as f64 * 0.1);
    let mut dir = {
        let g = steer_slope(height, p.0, p.1);
        let l = g.0.hypot(g.1);
        // still no slope (a plateau that never falls along this line): it runs toward the model
        if l > 1e-6 { (-g.0 / l, -g.1 / l) } else { (-dx, -dz) }
    };
    let mut out = vec![p];
    for _ in 0..700 {
        let g = steer_slope(height, p.0, p.1);
        let gl = g.0.hypot(g.1);
        // Water follows the steepest descent; on a bench (no slope) it keeps its way, so it crosses to the next riser. It keeps
        // a good part of its momentum, so that it flows smoothly.
        // On low ground (the floor at the foot of the wall) it keeps nearly straight, so it does not swirl on the small bumps of the dunes.
        let w = if height(p.0, p.1) < 0.5 { 0.03 } else { (gl * 3.0).clamp(0.0, 1.0) * 0.5 + 0.1 };
        let want_dir = if gl > 1e-6 { (-g.0 / gl, -g.1 / gl) } else { dir };
        let (mx, mz) = (dir.0 * (1.0 - w) + want_dir.0 * w, dir.1 * (1.0 - w) + want_dir.1 * w);
        let l = mx.hypot(mz).max(1e-9);
        dir = (mx / l, mz / l);
        p = (p.0 + dir.0 * STEP, p.1 + dir.1 * STEP);
        out.push(p);
        // With no length the water stops at the floor; with one it runs on (as a stream over the floor) until it has run that far.
        let run = out.len() as f64 * STEP;
        let done = if spec.length > 0.0 { run >= spec.length } else { height(p.0, p.1) <= FLOOR };
        if done || p.0.hypot(p.1) > max_r {
            break;
        }
    }
    out
}

/// The mesh of one waterfall (world space, drawn as a surface): empty when it is off or the ground has no relief there.
/// `height(x, z)` is the ground's height in model radii, as for `scatter_mesh`.
pub fn waterfall_mesh(spec: &WaterfallSpec, ctx: &ModelContext, height: &dyn Fn(f64, f64) -> f64, max_r: f64) -> TerrainMesh {
    let mut mesh = TerrainMesh::default();
    if !spec.enabled {
        return mesh;
    }
    let path = waterfall_path(spec, height, max_r);
    if path.len() < 3 {
        return mesh;
    }
    let lift = 0.01;
    // Held off the wall along its normal as well: on a steep wall a vertical lift would not separate it, and the bumps of the relief would pierce the ribbon.
    let off = 0.06 * ctx.radius as f32;
    let world = |x: f64, z: f64, h: f64| -> [f32; 3] { [(ctx.center[0] + x * ctx.radius) as f32, (ctx.ground_y - 0.2 + (h + lift) * ctx.radius) as f32, (ctx.center[2] + z * ctx.radius) as f32] };
    let normal = |x: f64, z: f64| -> [f32; 3] {
        let (gx, gz) = slope_at(height, x, z);
        let l = (gx * gx + 1.0 + gz * gz).sqrt();
        [(-gx / l) as f32, (1.0 / l) as f32, (-gz / l) as f32]
    };
    let deep = rgb(spec.color);
    // Foam is not full white: the lighting brightens every colour 2 to 3 times, so full white would be a flat sheet.
    let foam_col = [0.7f32, 0.76, 0.8];
    let seed = spec.seed;
    let cross = [-1.0f64, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 1.0];
    let total = path.len();
    let mut rows: Vec<[u32; 9]> = Vec::with_capacity(total);
    let mut length = 0.0;
    for i in 0..total {
        let (x, z) = path[i];
        if i > 0 {
            length += (x - path[i - 1].0).hypot(z - path[i - 1].1);
        }
        let (ax, az) = if i + 1 < total { (path[i + 1].0 - x, path[i + 1].1 - z) } else { (x - path[i - 1].0, z - path[i - 1].1) };
        let l = ax.hypot(az).max(1e-9);
        let perp = (-az / l, ax / l);
        let t = i as f64 / (total - 1) as f64;
        // Narrow at the top, wider toward the foot, a little ragged.
        let w = spec.width * (0.5 + 0.5 * t) * (0.85 + 0.3 * fbm2(length * 1.3 + seed as f64, 7.0, seed + 2, 2));
        let steep = (slope_at(height, x, z).0.hypot(slope_at(height, x, z).1) / 1.4).clamp(0.0, 1.0);
        let mut row = [0u32; 9];
        for (k, c) in cross.iter().enumerate() {
            let (vx, vz) = (x + perp.0 * c * w * 0.5, z + perp.1 * c * w * 0.5);
            let h = height(vx, vz);
            // Streaks run along the flow; `flow` slides them; the edges are darker.
            let streak = fbm2(c * 3.0 + seed as f64 * 1.7, (length - spec.flow) * 1.6, seed + 11, 3) as f32;
            // White only on the crests of the streaks, more of it where the ground is steep: between the crests the running water
            // shows its depth, dark and blue.
            let crest = ((streak - 0.5) * 2.5 + 0.5).clamp(0.0, 1.0);
            let lum = crest * 0.7 + steep as f32 * spec.foam as f32 * 0.4;
            let white = ((lum - 0.58) / 0.25).clamp(0.0, 1.0) * (1.0 - 0.45 * (*c as f32).abs().powi(3));
            // the water fluctuates between black and deep blue, in streaks that run along the flow
            let calm = fbm2(c * 3.5 + seed as f64 * 0.9, (length - spec.flow) * 0.7, seed + 31, 3) as f32 * 0.65 + streak * 0.35;
            // fractal noise stays close to its middle, so it is stretched a lot: clear patches of black and of deep blue, not a mild tint
            let shade = water_shade(((calm - 0.5) * 4.5 + 0.5).clamp(0.0, 1.0), spec.variation as f32);
            let tint = mix([deep[0] * 0.9 * shade[0], deep[1] * 0.9 * shade[1], deep[2] * 0.9 * shade[2]], foam_col, white);
            let n = normal(vx, vz);
            let p0 = world(vx, vz, h);
            let p = [p0[0] + n[0] * off, p0[1] + n[1] * off, p0[2] + n[2] * off];
            mesh.positions.push(p);
            mesh.normals.push(n);
            mesh.tints.push(tint);
            mesh.local.push([0.0, 0.0]);
            mesh.uv.push([p[0], p[2]]);
            row[k] = (mesh.positions.len() - 1) as u32;
        }
        rows.push(row);
    }
    for i in 0..total - 1 {
        for k in 0..8 {
            let (a, b, c, d) = (rows[i][k], rows[i][k + 1], rows[i + 1][k], rows[i + 1][k + 1]);
            // Both faces: the ribbon lies on walls of every orientation.
            mesh.indices.extend_from_slice(&[a, c, b, b, c, d, a, b, c, b, d, c]);
        }
    }
    // The pool of foam where the stream meets the floor: a ragged fan, white at the heart and bluer at the edge.
    if spec.pool > 0.0 {
        let (x, z) = path[total - 1];
        let centre = mesh.positions.len() as u32;
        mesh.positions.push(world(x, z, height(x, z)));
        mesh.normals.push([0.0, 1.0, 0.0]);
        mesh.tints.push(foam_col);
        mesh.local.push([0.0, 0.0]);
        let c0 = mesh.positions[centre as usize];
        mesh.uv.push([c0[0], c0[2]]);
        let n = 20usize;
        for k in 0..n {
            let a = k as f64 / n as f64 * std::f64::consts::TAU;
            let r = spec.pool * (0.7 + 0.6 * fbm2(a.cos() * 2.0 + seed as f64, a.sin() * 2.0, seed + 21, 2));
            let (vx, vz) = (x + a.cos() * r, z + a.sin() * r);
            let p = world(vx, vz, height(vx, vz));
            mesh.positions.push(p);
            mesh.normals.push(normal(vx, vz));
            mesh.tints.push(mix(scale3(deep, 1.1), foam_col, 0.35 * spec.foam as f32));
            mesh.local.push([0.0, 0.0]);
            mesh.uv.push([p[0], p[2]]);
        }
        for k in 0..n {
            let (a, b) = (centre + 1 + k as u32, centre + 1 + ((k + 1) % n) as u32);
            mesh.indices.extend_from_slice(&[centre, b, a, centre, a, b]);
        }
    }
    mesh
}

fn scale3(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landscape::{canyon_height, CanyonStyle};

    fn style() -> CanyonStyle {
        // A closed ring of mountains with benches, like the jungle.
        CanyonStyle { shape: 1.0, depth: 8.0, floor_width: 8.0, slope_width: 6.0, crest: 3.0, steps: 5.0, meander: 0.0, roughness: 0.0, ..CanyonStyle::default() }
    }

    fn ground() -> impl Fn(f64, f64) -> f64 {
        let s = style();
        move |x, z| canyon_height(x, z, &s, 3, 2.0)
    }

    #[test]
    fn a_waterfall_runs_down_the_wall_to_the_floor() {
        let g = ground();
        let spec = WaterfallSpec { angle: 120.0, top: 0.9, ..WaterfallSpec::default() };
        let path = waterfall_path(&spec, &g, 40.0);
        assert!(path.len() > 10, "a stream, got {} points", path.len());
        let (first, last) = (g(path[0].0, path[0].1), g(path[path.len() - 1].0, path[path.len() - 1].1));
        assert!(first > 5.0, "it starts high on the wall: {first}");
        assert!(last <= FLOOR + 0.2, "and ends on the floor: {last}");
        // it comes down toward the middle of the ring, not along the wall
        let (r0, r1) = (path[0].0.hypot(path[0].1), path[path.len() - 1].0.hypot(path[path.len() - 1].1));
        assert!(r1 < r0, "inward: {r0} -> {r1}");
    }

    #[test]
    fn the_mesh_is_a_ribbon_and_a_pool_and_it_can_be_turned_off_or_have_nothing_to_run_on() {
        let g = ground();
        let ctx = ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 };
        let spec = WaterfallSpec { angle: 120.0, ..WaterfallSpec::default() };
        let m = waterfall_mesh(&spec, &ctx, &g, 40.0);
        assert!(m.indices.len() > 60 && m.indices.len().is_multiple_of(3));
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
        assert!(m.positions.iter().all(|p| p.iter().all(|c| c.is_finite())));
        assert_eq!(m.positions.len(), m.tints.len());
        assert_eq!(m.positions.len(), m.normals.len());
        let no_pool = waterfall_mesh(&WaterfallSpec { pool: 0.0, ..spec.clone() }, &ctx, &g, 40.0);
        assert!(no_pool.indices.len() < m.indices.len(), "the pool adds triangles");
        assert!(waterfall_mesh(&WaterfallSpec { enabled: false, ..spec.clone() }, &ctx, &g, 40.0).indices.is_empty());
        assert!(waterfall_mesh(&spec, &ctx, &|_, _| 0.0, 40.0).indices.is_empty(), "flat ground: no waterfall");
    }

    #[test]
    fn flow_slides_the_streaks_and_changes_nothing_else() {
        let g = ground();
        let ctx = ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 };
        let (a, b) = (WaterfallSpec { flow: 0.0, ..WaterfallSpec::default() }, WaterfallSpec { flow: 3.7, ..WaterfallSpec::default() });
        let (ma, mb) = (waterfall_mesh(&a, &ctx, &g, 40.0), waterfall_mesh(&b, &ctx, &g, 40.0));
        assert_eq!(ma.positions, mb.positions);
        assert_eq!(ma.indices, mb.indices);
        assert_ne!(ma.tints, mb.tints, "the colours move with the flow");
    }
}

#[cfg(test)]
mod start_tests {
    use super::*;

    /// A flat plateau at 5 radii high beyond a wall that rises between r = 4 and r = 8.
    fn plateau(x: f64, z: f64) -> f64 {
        let r = x.hypot(z);
        5.0 * ((r - 4.0) / 4.0).clamp(0.0, 1.0)
    }

    #[test]
    fn a_waterfall_starts_at_the_edge_of_the_plateau_and_can_be_cut_short() {
        // from the very crest (top = 1): the source is not lost on the flat top
        let spec = WaterfallSpec { angle: 0.0, top: 1.0, ..WaterfallSpec::default() };
        let path = waterfall_path(&spec, &plateau, 30.0);
        assert!(path.len() > 20, "it runs: {}", path.len());
        let first = path[0].0.hypot(path[0].1);
        assert!(first < 8.3, "it starts at the edge of the plateau, not out on it: {first}");
        let last = path.last().unwrap();
        assert!(plateau(last.0, last.1) <= FLOOR + 0.01, "and runs down to the floor");
        // a length ends it early
        let short = waterfall_path(&WaterfallSpec { length: 2.0, ..spec.clone() }, &plateau, 30.0);
        assert!(short.len() as f64 * STEP <= 2.0 + STEP * 2.0, "cut at its length: {}", short.len());
        // and a longer one than the fall runs on past the floor as a stream
        let long = waterfall_path(&WaterfallSpec { length: 25.0, ..spec.clone() }, &plateau, 60.0);
        assert!(long.len() > path.len() + 20, "it runs on: {} against {}", long.len(), path.len());
    }
}
