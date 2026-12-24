//! Dunes, their colour variation and the stones scattered on them.
//! Distances are in model radii unless a function says world units.

use crate::noise::{fbm2, smoothstep, Mulberry32};
use crate::state::{ModelContext, RocksSpec, WallShape, WallSpec, WaterSpec};

/// What to bake into the ground's colours: ambient occlusion and the sun's cast shadows (both 0-1).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bake {
    pub ao: f64,
    pub shadow: f64,
    /// Radius (model radii) kept free of baked shade, fading in over the next 2.5 radii: the model
    /// stands in the light.
    pub clear: f64,
    /// Unit vector toward the sun.
    pub sun: Option<[f64; 3]>,
    /// Strength (0-1) of the colour patches laid over a shaped terrain's own colours (a plain ground has its own, see [`TerrainParams`]).
    pub variation: f64,
}

/// Shape of the terrain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainParams {
    /// Height of the highest dunes, in model radii. 0 = flat.
    pub relief: f64,
    /// Size of the dunes, in model radii.
    pub scale: f64,
    pub seed: i32,
    /// Radius of the flat zone around the model. `None` = [`FLAT_RADIUS`].
    pub flat: Option<f64>,
    /// Strength (0-1) of the colour variation painted on the vertices.
    pub variation: f64,
}

/// The area around the model that stays flat, so the model sits level.
pub const FLAT_RADIUS: f64 = 1.6;
/// Distance at which the dunes reach full height.
pub const FULL_RELIEF_RADIUS: f64 = 4.5;

/// Height at `(x, z)`, in model radii from the model's centre, as a height in model radii.
pub fn terrain_height(x: f64, z: f64, p: &TerrainParams) -> f64 {
    if p.relief <= 0.0 {
        return 0.0;
    }
    let r = x.hypot(z);
    let flat = p.flat.unwrap_or(FLAT_RADIUS);
    let mask = smoothstep(flat, flat + (FULL_RELIEF_RADIUS - FLAT_RADIUS), r);
    if mask == 0.0 {
        return 0.0;
    }
    let n = fbm2(x / p.scale, z / p.scale, p.seed, 4);
    // Squared, so valleys stay broad and flat and only the crests rise.
    p.relief * mask * n * n * 1.6
}

/// A shaped terrain (canyon, island...) with the noise dunes laid over its low ground: `shaped` is the height of the shape at `(x, z)`, the
/// dunes (see [`terrain_height`]) add to it where the ground is low (the valley floor, a beach, the sea floor) and fade out up the walls,
/// so the cliffs keep their shape. The zone round the model stays flat, as for any ground.
pub fn with_dunes(shaped: f64, x: f64, z: f64, p: &TerrainParams) -> f64 {
    if p.relief <= 0.0 {
        return shaped;
    }
    let low = 1.0 - smoothstep(0.4, 1.4, shaped);
    shaped + if low > 0.0 { terrain_height(x, z, p) * low } else { 0.0 }
}

/// Brightness and warmth of the ground at `(x, z)`: broad patches, multipliers around 1.
pub fn terrain_tint(x: f64, z: f64, seed: i32) -> [f64; 3] {
    let patches = fbm2(x / 7.0 + 40.0, z / 7.0 - 12.0, seed + 50, 3);
    let warmth = fbm2(x / 13.0 - 9.0, z / 13.0 + 71.0, seed + 60, 2);
    let brightness = 0.7 + patches * 0.6;
    let shift = (warmth - 0.5) * 0.16;
    [brightness * (1.0 + shift), brightness, brightness * (1.0 - shift)]
}

/// The colour multiplier of water for a noise value `n` in `[0, 1)`: toward black below the middle, toward a deeper, bluer water
/// above it. `variation` scales the contrast (0 = none).
pub fn water_shade(n: f32, variation: f32) -> [f32; 3] {
    let t = (n - 0.5) * 2.0;
    let v = variation.clamp(0.0, 1.5);
    if v == 0.0 {
        return [1.0; 3];
    }
    if t < 0.0 {
        let k = (1.0 + t * 0.9 * v).max(0.04);
        [k, k * 1.02, k * 1.05]
    } else {
        [(1.0 - 0.5 * t * v).max(0.1), 1.0 + 0.4 * t * v, 1.0 + 2.2 * t * v]
    }
}

/// The swell of a water at `(x, z)` (model radii from the centre), in `[-0.5, 0.5]` before the height: broad waves plus a finer chop.
fn wave_signal(x: f64, z: f64, w: &WaterSpec, seed: i32) -> f64 {
    let s = w.wave_scale.max(0.1);
    let broad = fbm2((x + w.wave_phase) / s + seed as f64, z / s, seed + 71, 4) - 0.5;
    let chop = fbm2((x + w.wave_phase * 1.7) / (s * 0.35), (z - w.wave_phase * 0.6) / (s * 0.35), seed + 73, 2) - 0.5;
    broad * 1.4 + chop * 0.5
}

/// 0 inside the dry zone (`hole` radii, the model keeps its level), 1 beyond it: how much of the sea floor's drop applies at `r`.
pub fn seabed_mask(r: f64, hole: f64) -> f64 {
    let start = if hole > 0.0 { hole } else { -1.6 };
    smoothstep(start, start + 1.6, r)
}

/// How much of the swell (and its foam) there is at `r` radii from the model: none in the calm zone round the model, then growing.
pub fn wave_mask(r: f64, w: &WaterSpec) -> f64 {
    let start = w.hole + w.calm.max(0.0);
    smoothstep(start, start + (w.calm * 0.6).max(2.0), r)
}

/// Height of the swell above the water's level, in model radii: nothing in the calm zone (`hole` + `calm` radii), growing beyond it.
pub fn wave_height(x: f64, z: f64, w: &WaterSpec, seed: i32) -> f64 {
    if w.wave_height <= 0.0 {
        return 0.0;
    }
    let mask = wave_mask(x.hypot(z), w);
    if mask == 0.0 {
        return 0.0;
    }
    w.wave_height * mask * wave_signal(x, z, w, seed) * 2.0
}

/// A surface of the staging (ground or wall) as a mesh in world space (Y up). The ground is a
/// square of side `2 * half` model radii, `segments` cells a side, raised by [`terrain_height`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TerrainMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Colour multiplier per vertex (1 = unchanged).
    pub tints: Vec<[f32; 3]>,
    /// Position on the square, -1..1 on both axes: `length` of it is the radial edge fade's input.
    pub local: Vec<[f32; 2]>,
    /// Texture position in world units (LDU): the shader divides by the tile size.
    pub uv: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl TerrainMesh {
    pub fn build(half: f64, ctx: &ModelContext, params: &TerrainParams, segments: usize, bake: &Bake) -> TerrainMesh {
        TerrainMesh::build_leveled(half, ctx, params, segments, bake, &|x, z| terrain_height(x, z, params))
    }

    /// Like [`TerrainMesh::build`] with another height function (the relief with a trail levelled into it).
    pub fn build_leveled(half: f64, ctx: &ModelContext, params: &TerrainParams, segments: usize, bake: &Bake, height: &dyn Fn(f64, f64) -> f64) -> TerrainMesh {
        let tint = |x: f64, z: f64, _h: f64, _ny: f64| -> [f32; 3] {
            if params.variation > 0.0 {
                let [r, g, b] = terrain_tint(x, z, params.seed);
                let s = params.variation;
                [(1.0 + (r - 1.0) * s) as f32, (1.0 + (g - 1.0) * s) as f32, (1.0 + (b - 1.0) * s) as f32]
            } else {
                [1.0; 3]
            }
        };
        TerrainMesh::build_with(half, ctx, segments, height, &tint, bake)
    }

    /// A canyon (see [`crate::landscape`]): `half` and `flat` in model radii.
    pub fn canyon(half: f64, ctx: &ModelContext, style: &crate::landscape::CanyonStyle, seed: i32, flat: f64, segments: usize, bake: &Bake) -> TerrainMesh {
        TerrainMesh::canyon_leveled(half, ctx, style, seed, segments, bake, &|x, z| crate::landscape::canyon_height(x, z, style, seed, flat))
    }

    /// Like [`TerrainMesh::canyon`] with another height function (a trail levelled into the relief).
    pub fn canyon_leveled(half: f64, ctx: &ModelContext, style: &crate::landscape::CanyonStyle, seed: i32, segments: usize, bake: &Bake, height: &dyn Fn(f64, f64) -> f64) -> TerrainMesh {
        TerrainMesh::canyon_with(half, ctx, style, seed, segments, bake, height, 0.0)
    }

    /// Like [`TerrainMesh::canyon_leveled`], the colours being read at the height plus `lift` (a relief sunk under the sea keeps its beaches at the waterline).
    pub fn canyon_with(half: f64, ctx: &ModelContext, style: &crate::landscape::CanyonStyle, seed: i32, segments: usize, bake: &Bake, height: &dyn Fn(f64, f64) -> f64, lift: f64) -> TerrainMesh {
        let tint = |x: f64, z: f64, h: f64, ny: f64| -> [f32; 3] {
            let c = crate::landscape::canyon_color(x, z, h + lift, ny, style, seed);
            if bake.variation > 0.0 {
                // broad patches of brightness and warmth over the strata, as on a plain ground
                let t = terrain_tint(x, z, seed);
                let s = bake.variation;
                return [(c[0] * (1.0 + (t[0] - 1.0) * s)) as f32, (c[1] * (1.0 + (t[1] - 1.0) * s)) as f32, (c[2] * (1.0 + (t[2] - 1.0) * s)) as f32];
            }
            [c[0] as f32, c[1] as f32, c[2] as f32]
        };
        TerrainMesh::build_with(half, ctx, segments, height, &tint, bake)
    }

    /// A flat plane of water at `level` radii, `half` radii out each way. Round the model, within `hole` radii, the plane
    /// sinks under the ground (a ramp, not a cut), so that the ground pierces it along a smooth circle and the model stays dry.
    pub fn water(half: f64, ctx: &ModelContext, level: f64, hole: f64, segments: usize, variation: f64, seed: i32) -> TerrainMesh {
        let spec = WaterSpec { level, hole, variation, ..WaterSpec::default() };
        TerrainMesh::water_waves(half, ctx, &spec, segments, seed, &|_, _| f64::MIN)
    }

    /// The water of `spec`: a plane with a swell made by noise (calm round the model), foam on the crests and along the shore.
    /// `ground(x, z)` is the height of the ground under it in model radii (for the shore foam).
    pub fn water_waves(half: f64, ctx: &ModelContext, spec: &WaterSpec, segments: usize, seed: i32, ground: &dyn Fn(f64, f64) -> f64) -> TerrainMesh {
        let base = [((spec.color >> 16) & 255) as f32 / 255.0, ((spec.color >> 8) & 255) as f32 / 255.0, (spec.color & 255) as f32 / 255.0];
        let tint = |x: f64, z: f64, _h: f64, _ny: f64| -> [f32; 3] {
            // Fluctuations of blue and black: broad patches and finer streaks, from the position on the water.
            let n = 0.65 * crate::noise::fbm2(x / 3.0 + seed as f64, z / 3.0, seed + 41, 3) + 0.35 * crate::noise::fbm2(x / 0.9 + 5.0, z / 0.5 + seed as f64, seed + 43, 2);
            let shade = water_shade(n as f32, spec.variation as f32);
            let mut foam = 0.0f64;
            if spec.foam > 0.0 && spec.wave_height > 0.0 {
                foam = spec.foam * smoothstep(0.2, 0.42, wave_signal(x, z, spec, seed)) * wave_mask(x.hypot(z), spec);
            }
            if spec.shore_foam > 0.0 {
                let depth = spec.level + wave_height(x, z, spec, seed) - ground(x, z);
                // Ragged: the edge of the foam wanders with a fine noise.
                let rag = 0.55 + 0.9 * crate::noise::fbm2(x * 1.7 + 11.0, z * 1.7, seed + 47, 3);
                if depth > -0.05 {
                    foam = foam.max(smoothstep(spec.shore_foam * rag, 0.0, depth.max(0.0)));
                }
            }
            if foam <= 0.0 {
                return shade;
            }
            // Foam is a pale colour whatever the water's: the tint is that colour over the water's own.
            let foam_col = [0.72f32, 0.78, 0.82];
            let f = foam.clamp(0.0, 1.0) as f32;
            let mut out = shade;
            for i in 0..3 {
                out[i] = shade[i] + (foam_col[i] / base[i].max(0.03) - shade[i]) * f;
            }
            out
        };
        let height = |x: f64, z: f64| spec.level + wave_height(x, z, spec, seed);
        let mut m = TerrainMesh::build_with(half, ctx, segments, &height, &tint, &Bake::default());
        let (cx, cz) = (ctx.center[0], ctx.center[2]);
        let (r, band) = (spec.hole * ctx.radius, 1.6 * ctx.radius);
        for p in m.positions.iter_mut() {
            let d = (p[0] as f64 - cx).hypot(p[2] as f64 - cz);
            let sink = ((r - d) / band).clamp(0.0, 1.0);
            p[1] -= (sink * ctx.radius * 0.6) as f32;
        }
        m
    }

    /// The general ground: `height(x, z)` and `tint(x, z, height, normal_y)` take model radii
    /// from the centre; the height is in radii too. `bake` darkens the colours where the relief
    /// shuts out the sky (ambient occlusion) or the sun (cast shadows).
    pub fn build_with(half: f64, ctx: &ModelContext, segments: usize, terrain: &dyn Fn(f64, f64) -> f64, tint: &dyn Fn(f64, f64, f64, f64) -> [f32; 3], bake: &Bake) -> TerrainMesh {
        let n = segments + 1;
        let (cx, cz) = (ctx.center[0], ctx.center[2]);
        let world_half = half * ctx.radius;
        let step = 2.0 * world_half / segments as f64;
        // Grid point (i, j) is at local (-1 + 2i/seg, 1 - 2j/seg); j runs from +1 to -1 down the plane
        // like three's PlaneGeometry, so z = -y grows with j.
        let local = |i: usize, j: usize| (-1.0 + 2.0 * i as f64 / segments as f64, 1.0 - 2.0 * j as f64 / segments as f64);
        // Heights in world units, computed once: the normals, the occlusion and the shadows read them.
        let heights: Vec<f64> = (0..n * n)
            .map(|k| {
                let (x, y) = local(k % n, k / n);
                terrain(x * half, -y * half) * ctx.radius
            })
            .collect();
        let height = |i: usize, j: usize| heights[j * n + i];
        let occlusion = |i: usize, j: usize| -> f64 {
            if bake.ao <= 0.0 {
                return 0.0;
            }
            let hp = height(i, j);
            let mut occ = 0.0;
            const DIRS: usize = 10;
            for d in 0..DIRS {
                let a = std::f64::consts::TAU * (d as f64 + 0.5) / DIRS as f64;
                let (dx, dz) = (a.cos(), a.sin());
                let mut top = 0.0f64;
                for r in [0.12, 0.3, 0.7, 1.4, 2.6, 4.5] {
                    let cells = r * ctx.radius / step;
                    let (si, sj) = ((i as f64 + dx * cells).round(), (j as f64 + dz * cells).round());
                    if si < 0.0 || sj < 0.0 || si > segments as f64 || sj > segments as f64 {
                        break;
                    }
                    top = top.max((height(si as usize, sj as usize) - hp) / (r * ctx.radius));
                }
                // sin of the horizon's elevation: 0 open sky, 1 a wall.
                occ += top / (1.0 + top * top).sqrt();
            }
            occ / DIRS as f64
        };
        let shadow = |i: usize, j: usize| -> f64 {
            let Some(s) = bake.sun.filter(|_| bake.shadow > 0.0) else { return 0.0 };
            let hl = s[0].hypot(s[2]).max(1e-6);
            let (dx, dz, slope) = (s[0] / hl, s[2] / hl, s[1] / hl);
            let hp = height(i, j);
            let soft = 0.18 * ctx.radius;
            let mut shade = 0.0f64;
            let mut t = 1.5f64;
            while t < 60.0 * ctx.radius / step {
                let (si, sj) = ((i as f64 + dx * t).round(), (j as f64 + dz * t).round());
                if si < 0.0 || sj < 0.0 || si > segments as f64 || sj > segments as f64 {
                    break;
                }
                let ray = hp + t * step * slope;
                shade = shade.max(((height(si as usize, sj as usize) - ray) / soft).clamp(0.0, 1.0));
                if shade >= 1.0 {
                    break;
                }
                t *= 1.04;
                t += 0.6;
            }
            shade
        };
        let mut m = TerrainMesh::default();
        for j in 0..n {
            for i in 0..n {
                let (x, y) = local(i, j);
                m.positions.push([(cx + x * world_half) as f32, (ctx.ground_y - 0.2 + height(i, j)) as f32, (ctx.center[2] + -y * world_half) as f32]);
                // Central differences on the grid give the slope.
                let (i0, i1, j0, j1) = (i.saturating_sub(1), (i + 1).min(segments), j.saturating_sub(1), (j + 1).min(segments));
                let dx = (height(i1, j) - height(i0, j)) / ((i1 - i0) as f64 * step);
                // j grows toward -y in local space, which is +z in the world.
                let dz = (height(i, j1) - height(i, j0)) / ((j1 - j0) as f64 * step);
                let len = (dx * dx + 1.0 + dz * dz).sqrt();
                m.normals.push([(-dx / len) as f32, (1.0 / len) as f32, (-dz / len) as f32]);
                let mut t = tint(x * half, -y * half, height(i, j) / ctx.radius, 1.0 / len);
                let open = crate::noise::smoothstep(bake.clear, bake.clear + 2.5, (x * half).hypot(y * half));
                let k = if open <= 0.0 {
                    1.0
                } else {
                    let full = (1.0 - bake.ao * occlusion(i, j) * 1.15).clamp(0.2, 1.0) * (1.0 - bake.shadow * 0.75 * shadow(i, j)).clamp(0.2, 1.0);
                    (1.0 + (full - 1.0) * open) as f32
                };
                t = [t[0] * k, t[1] * k, t[2] * k];
                m.tints.push(t);
                m.local.push([x as f32, y as f32]);
                m.uv.push([(cx + x * world_half) as f32, (cz - y * world_half) as f32]);
            }
        }
        for j in 0..segments {
            for i in 0..segments {
                let (a, b, c, d) = ((j * n + i) as u32, (j * n + i + 1) as u32, ((j + 1) * n + i) as u32, ((j + 1) * n + i + 1) as u32);
                // Counter-clockwise seen from above (+Y).
                m.indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        m
    }
}

impl TerrainMesh {
    /// A flat round ground of `radius` world units around the model's centre (a circle of
    /// `segments` sides: `local` has length 1 on the rim).
    pub fn disc(radius: f64, ctx: &ModelContext, segments: usize) -> TerrainMesh {
        let (cx, cz) = (ctx.center[0], ctx.center[2]);
        let y = (ctx.ground_y - 0.2) as f32;
        let mut m = TerrainMesh::default();
        let mut push = |lx: f64, lz: f64| {
            m.positions.push([(cx + lx * radius) as f32, y, (cz + lz * radius) as f32]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.tints.push([1.0; 3]);
            m.local.push([lx as f32, -lz as f32]);
            m.uv.push([(cx + lx * radius) as f32, (cz + lz * radius) as f32]);
        };
        push(0.0, 0.0);
        for i in 0..segments {
            let a = std::f64::consts::TAU * i as f64 / segments as f64;
            push(a.cos(), a.sin());
        }
        for i in 0..segments {
            // Counter-clockwise seen from above (+Y): +z points toward the viewer's "down" on a map.
            m.indices.extend_from_slice(&[0, (1 + (i + 1) % segments) as u32, (1 + i) as u32]);
        }
        m
    }

    /// The side of a raised platform: a vertical band from `ctx.ground_y - 0.2 - height` up to the
    /// top surface (which sits at `ctx.ground_y - 0.2`), facing outward. A disc is `segments` flat
    /// strips, a square four.
    /// The top of a raised stage, at the model's floor line: a disc of `radius` model radii, or a square of that half side. It has the
    /// same outline as [`TerrainMesh::platform_side`] (given the radius in world units).
    pub fn platform_top(shape: crate::state::GroundShape, radius: f64, ctx_model: &ModelContext) -> TerrainMesh {
        match shape {
            crate::state::GroundShape::Disc => TerrainMesh::disc(radius * ctx_model.radius, ctx_model, 96),
            crate::state::GroundShape::Square => TerrainMesh::build(radius, ctx_model, &TerrainParams { relief: 0.0, scale: 1.0, seed: 0, flat: Some(1e9), variation: 0.0 }, 2, &Bake::default()),
        }
    }

    pub fn platform_side(shape: crate::state::GroundShape, radius: f64, height: f64, ctx: &ModelContext, segments: usize) -> TerrainMesh {
        let (cx, cz) = (ctx.center[0], ctx.center[2]);
        let top = ctx.ground_y - 0.2;
        let bottom = top - height;
        let mut m = TerrainMesh::default();
        // The outline as points on the plan with their outward normals, closed (first = last).
        let outline: Vec<([f64; 2], [f64; 2])> = match shape {
            crate::state::GroundShape::Disc => (0..=segments)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / segments as f64;
                    ([cx + a.cos() * radius, cz + a.sin() * radius], [a.cos(), a.sin()])
                })
                .collect(),
            crate::state::GroundShape::Square => {
                // Corners get both normals: repeat them so each side is flat.
                let c = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0]];
                let mut v = Vec::new();
                for k in 0..4 {
                    let (a, b) = (c[k], c[k + 1]);
                    let n = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                    v.push(([cx + a[0] * radius, cz + a[1] * radius], n));
                    v.push(([cx + b[0] * radius, cz + b[1] * radius], n));
                }
                v
            }
        };
        let mut along = 0.0f64;
        for (i, (p, n)) in outline.iter().enumerate() {
            if i > 0 {
                let q = outline[i - 1].0;
                along += ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
            }
            for (y, v) in [(bottom, 0.0), (top, height)] {
                m.positions.push([p[0] as f32, y as f32, p[1] as f32]);
                m.normals.push([n[0] as f32, 0.0, n[1] as f32]);
                m.tints.push([1.0; 3]);
                m.local.push([0.0, 0.0]);
                m.uv.push([along as f32, v as f32]);
            }
        }
        let rows = outline.len();
        for i in 0..rows - 1 {
            // A square's sides are separate strips: skip the jump between one side's end and the next's start.
            if shape == crate::state::GroundShape::Square && i % 2 == 1 {
                continue;
            }
            let b = (i * 2) as u32;
            m.indices.extend_from_slice(&[b, b + 1, b + 3, b, b + 3, b + 2]);
        }
        m
    }

    /// A wall standing at `spec.distance` from the model, facing it. With a `cove` the wall curves
    /// down into the floor (a quarter circle tangent to both) so there is no corner line. The plan
    /// view is one straight wall, an arc of a circle or a "C" (see [`WallShape`]).
    pub fn wall(spec: &WallSpec, ctx: &ModelContext) -> TerrainMesh {
        let height = spec.height * ctx.radius;
        let gap = spec.distance * ctx.radius;
        let (cx, cz) = (ctx.center[0], ctx.center[2]);
        // (unit vector along the wall's width, unit normal toward the model)
        let th = spec.angle.to_radians();
        let (tangent, normal) = ([th.cos(), 0.0, th.sin()], [-th.sin(), 0.0, th.cos()]);
        let plan = wall_plan(spec, ctx.radius);
        // The profile, from the floor up: (how far the surface sits toward the model from the wall's line,
        // height above the floor, surface normal as (toward-the-model, up), distance along the surface).
        let r = (spec.cove * ctx.radius).min(gap).min(height);
        let mut profile: Vec<(f64, f64, [f64; 2], f64)> = Vec::new();
        if r > 1e-6 {
            const STEPS: usize = 12;
            for k in 0..=STEPS {
                let a = k as f64 / STEPS as f64 * std::f64::consts::FRAC_PI_2;
                profile.push((r - r * a.sin(), r - r * a.cos(), [-a.sin(), a.cos()], r * a));
            }
            let arc = r * std::f64::consts::FRAC_PI_2;
            profile.push((0.0, height, [-1.0, 0.0], arc + (height - r)));
        } else {
            profile.push((0.0, 0.0, [-1.0, 0.0], 0.0));
            profile.push((0.0, height, [-1.0, 0.0], height));
        }
        let mut m = TerrainMesh::default();
        for (back, y, n, along) in &profile {
            for pt in &plan {
                // plan coordinates: `a` along the tangent, `d` away from the model's centre; the wall's own
                // surface moves `back` toward the model along its inward normal
                let (a, d) = (pt.a + pt.na * back, pt.d + pt.nd * back);
                let p = [0, 1, 2].map(|k| match k {
                    1 => ctx.ground_y + y,
                    _ => [cx, 0.0, cz][k] + tangent[k] * a - normal[k] * d,
                });
                m.positions.push(p.map(|v| v as f32));
                // n.0 is toward the model (horizontal, along the plan normal), n.1 is up.
                let h = -n[0];
                m.normals.push([0, 1, 2].map(|k| if k == 1 { n[1] } else { (tangent[k] * pt.na - normal[k] * pt.nd) * h }).map(|v| v as f32));
                m.tints.push([1.0; 3]);
                m.local.push([0.0, 0.0]);
                m.uv.push([pt.u as f32, *along as f32]);
            }
        }
        let cols = plan.len();
        for row in 0..profile.len() - 1 {
            for col in 0..cols - 1 {
                let b = (row * cols + col) as u32;
                let up = b + cols as u32;
                m.indices.extend_from_slice(&[b, b + 1, up + 1, b, up + 1, up]);
            }
        }
        m
    }
}

/// One point of a wall's plan view: where it stands (`a` along the wall's width, `d` away from the model's centre), the
/// horizontal normal toward the model `(na, nd)`, and the distance along the wall (for the texture).
struct PlanPoint {
    a: f64,
    d: f64,
    na: f64,
    nd: f64,
    u: f64,
}

/// The plan view of a wall, from one end to the other, in the order that keeps the faces turned toward the model.
fn wall_plan(spec: &WallSpec, radius: f64) -> Vec<PlanPoint> {
    use std::f64::consts::FRAC_PI_2;
    let gap = spec.distance * radius;
    let width = spec.width * radius;
    let mut pts: Vec<(f64, f64, f64, f64)> = Vec::new();
    match spec.shape {
        WallShape::Flat => {
            pts.push((-width / 2.0, gap, 0.0, -1.0));
            pts.push((width / 2.0, gap, 0.0, -1.0));
        }
        WallShape::Circle => {
            let arc = spec.arc.clamp(10.0, 360.0).to_radians();
            let steps = ((arc.to_degrees() / 7.5).ceil() as usize).max(2);
            for k in 0..=steps {
                let th = -arc / 2.0 + arc * k as f64 / steps as f64;
                pts.push((gap * th.sin(), gap * th.cos(), -th.sin(), -th.cos()));
            }
        }
        WallShape::C => {
            let wing = (spec.wing * radius).max(0.0);
            // a corner is never tighter than the cove: the cove moves the surface inward and would fold over itself
            let rc = (spec.corner.max(spec.cove) * radius).clamp(0.0, (width / 2.0).min(wing));
            let steps = if rc > 1e-6 { 8 } else { 1 };
            pts.push((-width / 2.0, gap - wing, 1.0, 0.0));
            for k in 0..=steps {
                let f = FRAC_PI_2 * k as f64 / steps as f64;
                pts.push((-width / 2.0 + rc - rc * f.cos(), gap - rc + rc * f.sin(), f.cos(), -f.sin()));
            }
            for k in 0..=steps {
                let f = FRAC_PI_2 * k as f64 / steps as f64;
                pts.push((width / 2.0 - rc + rc * f.sin(), gap - rc + rc * f.cos(), -f.sin(), -f.cos()));
            }
            pts.push((width / 2.0, gap - wing, -1.0, 0.0));
        }
    }
    let mut out = Vec::with_capacity(pts.len());
    let mut u = 0.0;
    for (i, &(a, d, na, nd)) in pts.iter().enumerate() {
        if i > 0 {
            u += (a - pts[i - 1].0).hypot(d - pts[i - 1].1);
        }
        out.push(PlanPoint { a, d, na, nd, u });
    }
    out
}

pub const ROCK_COUNT: u32 = 40;
pub const ROCK_SIZE: f64 = 0.1;
pub const ROCK_MIN_RADIUS: f64 = 1.5;
pub const ROCK_MAX_RADIUS: f64 = 8.0;

/// Column-major 4x4 matrices placing the stones on the terrain: random spots in a ring around the
/// model, each squashed, turned and sunk a little. Deterministic for a seed.
pub fn rock_matrices(rocks: &RocksSpec, ctx: &ModelContext, terrain: &TerrainParams, max_allowed_radius: f64) -> Vec<[f32; 16]> {
    rock_matrices_on(rocks, ctx, terrain.seed, terrain.flat, &|x, z| terrain_height(x, z, terrain), max_allowed_radius)
}

/// [`rock_matrices`] on any ground: `height(x, z)` in model radii.
pub fn rock_matrices_on(rocks: &RocksSpec, ctx: &ModelContext, seed: i32, flat: Option<f64>, height: &dyn Fn(f64, f64) -> f64, max_allowed_radius: f64) -> Vec<[f32; 16]> {
    rock_matrices_with(rocks, ctx, seed, flat, height, max_allowed_radius, false)
}

/// Like [`rock_matrices_on`] for a ground with real slopes (a shaped relief): each stone is placed on the lowest ground under it
/// and sunk well into it, so that none floats over the downhill side. (The plain dunes keep their own placement, which the
/// reference tests check.)
pub fn rock_matrices_buried(rocks: &RocksSpec, ctx: &ModelContext, seed: i32, flat: Option<f64>, height: &dyn Fn(f64, f64) -> f64, max_allowed_radius: f64) -> Vec<[f32; 16]> {
    rock_matrices_with(rocks, ctx, seed, flat, height, max_allowed_radius, true)
}

fn rock_matrices_with(rocks: &RocksSpec, ctx: &ModelContext, seed: i32, flat: Option<f64>, height: &dyn Fn(f64, f64) -> f64, max_allowed_radius: f64, buried: bool) -> Vec<[f32; 16]> {
    let count = rocks.count.unwrap_or(ROCK_COUNT).min(crate::scatter::MAX_PROPS);
    let size = rocks.size.unwrap_or(ROCK_SIZE) * ctx.radius;
    // By default stones keep clear of the flat zone around the model.
    let min_r = rocks.min_radius.or(flat).unwrap_or(ROCK_MIN_RADIUS);
    let max_r = rocks.max_radius.unwrap_or(ROCK_MAX_RADIUS).min(max_allowed_radius);
    // The reference tests pin the stones the default shape parameters give.
    let size_var = rocks.size_variation.unwrap_or(1.0).clamp(0.0, 2.0);
    let irregular = rocks.irregularity.unwrap_or(1.0).clamp(0.0, 2.0);
    let tall = rocks.height.unwrap_or(1.0).clamp(0.05, 4.0);
    let spin = rocks.spin.unwrap_or(1.0).clamp(0.0, 1.0);
    let tilt = rocks.tilt.unwrap_or(0.0).clamp(0.0, 90.0).to_radians();
    let mut random = Mulberry32::new((seed + 101 + rocks.seed.unwrap_or(0)) as u32);
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let angle = random.next() * std::f64::consts::TAU;
        // sqrt: uniform over the ring's area, not crowded toward the model.
        let r = (min_r * min_r + random.next() * (max_r * max_r - min_r * min_r)).sqrt();
        let (x, z) = (angle.cos() * r, angle.sin() * r);
        let s = size * ((1.0 - 0.55 * size_var) + random.next() * 1.1 * size_var).max(0.05);
        let sx = s * ((1.0 - 0.3 * irregular) + random.next() * 0.6 * irregular).max(0.1);
        let sz = s * ((1.0 - 0.3 * irregular) + random.next() * 0.6 * irregular).max(0.1);
        let sy = s * (0.4 + random.next() * 0.4) * tall;
        let rot = random.next() * std::f64::consts::TAU * spin;
        let (c, si) = (rot.cos(), rot.sin());
        let (ground, sink) = if buried {
            // The lowest ground under the stone, 0.2 under the model's floor line like the ground mesh itself: it is sunk
            // into the slope on its uphill side instead of floating on its downhill side.
            let low = crate::scatter::lowest_under(height, x, z, sx.max(sz) / ctx.radius);
            (ctx.ground_y - 0.2 + low * ctx.radius, 0.3)
        } else {
            (ctx.ground_y + height(x, z) * ctx.radius, 0.25)
        };
        let px = ctx.center[0] + x * ctx.radius;
        let pz = ctx.center[2] + z * ctx.radius;
        // Rotation about y, then scale; sunk (by a quarter of its height, or buried by more on a shaped relief).
        let mut m = [c * sx, 0.0, -si * sx, 0.0, 0.0, sy, 0.0, 0.0, si * sz, 0.0, c * sz, 0.0, px, ground + sy * sink, pz, 1.0];
        if tilt > 0.0 {
            // leaning over: a turn about X and one about Z, each up to `tilt`, before the heading
            let (ax, az) = ((random.next() * 2.0 - 1.0) * tilt, (random.next() * 2.0 - 1.0) * tilt);
            let (cx, sxn, cz, szn) = (ax.cos(), ax.sin(), az.cos(), az.sin());
            // R = Ry(rot) * Rx(ax) * Rz(az), columns of R * diag(sx, sy, sz)
            let rx = [[1.0, 0.0, 0.0], [0.0, cx, -sxn], [0.0, sxn, cx]];
            let rz = [[cz, -szn, 0.0], [szn, cz, 0.0], [0.0, 0.0, 1.0]];
            let ry = [[c, 0.0, si], [0.0, 1.0, 0.0], [-si, 0.0, c]];
            let mul = |a: [[f64; 3]; 3], b: [[f64; 3]; 3]| {
                let mut o = [[0.0; 3]; 3];
                for i in 0..3 {
                    for j in 0..3 {
                        o[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
                    }
                }
                o
            };
            let r3 = mul(ry, mul(rx, rz));
            let scale = [sx, sy, sz];
            for col in 0..3 {
                for row in 0..3 {
                    m[col * 4 + row] = r3[row][col] * scale[col];
                }
            }
        }
        out.push(m.map(|v| v as f32));
    }
    out
}

#[cfg(test)]
mod water_tests {
    use super::*;

    #[test]
    fn water_is_a_flat_plane_that_sinks_under_the_ground_round_the_model() {
        let ctx = ModelContext { center: [0.0, 0.0, 0.0], radius: 100.0, ground_y: 0.0 };
        let m = TerrainMesh::water(20.0, &ctx, 0.05, 3.0, 64, 0.8, 1);
        let surface = -0.2 + 5.0;
        for p in &m.positions {
            let d = (p[0] as f64).hypot(p[2] as f64);
            if d >= 300.0 {
                assert!((p[1] - surface).abs() < 1e-3, "flat outside the hole, at {d}");
            }
            if d < 300.0 - 160.0 {
                assert!(p[1] < surface - 50.0, "well under the ground inside the hole, at {d}: {}", p[1]);
            }
        }
        // blue and black fluctuate, and none at all when the variation is 0
        let (lo, hi) = m.tints.iter().fold((f32::MAX, f32::MIN), |(l, h), t| (l.min(t[2]), h.max(t[2])));
        assert!(lo < 0.7 && hi > 1.3, "blue/black range: {lo}..{hi}");
        assert!(TerrainMesh::water(20.0, &ctx, 0.05, 3.0, 64, 0.0, 1).tints.iter().all(|t| *t == [1.0; 3]), "variation 0 leaves the colour as it is");
        // nothing is cut: the whole grid is drawn
        let dry = TerrainMesh::water(20.0, &ctx, 0.05, 0.0, 64, 0.0, 1);
        assert_eq!(m.indices.len(), dry.indices.len());
    }

    #[test]
    fn the_swell_is_calm_round_the_model_and_foam_shows_on_crests_and_along_the_shore() {
        let ctx = ModelContext { center: [0.0, 0.0, 0.0], radius: 1.0, ground_y: 0.0 };
        let spec = WaterSpec { level: 0.2, color: 0x0b3d4f, hole: 1.5, calm: 3.0, wave_height: 0.3, wave_scale: 3.0, foam: 1.0, shore_foam: 0.4, variation: 0.0, ..WaterSpec::default() };
        // land to the east (x > 10), a seabed at 0 elsewhere
        let ground = |x: f64, _z: f64| if x > 10.0 { 0.2 + (x - 10.0) * 0.5 } else { 0.0 };
        let m = TerrainMesh::water_waves(20.0, &ctx, &spec, 160, 1, &ground);
        assert_eq!(wave_height(0.5, 0.5, &spec, 1), 0.0, "no swell in the dry hole");
        assert!((0..400).any(|i| wave_height(5.0 + i as f64 * 0.1, 3.0, &spec, 1).abs() > 0.05), "a swell farther out");
        let white = |t: &[f32; 3]| t[0] > 3.0;
        let shore = m.positions.iter().zip(&m.tints).filter(|(p, _)| (p[0] as f64) > 8.0 && (p[0] as f64) < 10.5).any(|(_, t)| white(t));
        let open_sea = m.positions.iter().zip(&m.tints).filter(|(p, _)| (p[0] as f64) < -6.0).any(|(_, t)| white(t));
        assert!(shore, "foam along the shore");
        assert!(open_sea, "foam on the crests");
    }

    #[test]
    fn the_sea_floor_sinks_outside_the_dry_zone_only() {
        assert_eq!(seabed_mask(0.5, 2.0), 0.0, "the dry zone keeps the model's level");
        assert_eq!(seabed_mask(5.0, 2.0), 1.0, "the floor is fully sunk beyond it");
        assert_eq!(seabed_mask(0.0, 0.0), 1.0, "without a dry zone the floor is sunk under the model too");
    }
}

#[cfg(test)]
mod dunes_tests {
    use super::*;

    #[test]
    fn dunes_lie_on_low_ground_and_fade_up_the_walls() {
        let p = TerrainParams { relief: 1.0, scale: 3.0, seed: 5, flat: None, variation: 0.0 };
        // no dunes asked: the shape is untouched
        assert_eq!(with_dunes(0.2, 9.0, 4.0, &TerrainParams { relief: 0.0, ..p }), 0.2);
        // the floor gets them (somewhere they rise), a high wall does not
        let bumps = (0..200).map(|i| with_dunes(0.0, 6.0 + i as f64 * 0.37, 3.0, &p)).fold(0.0f64, f64::max);
        assert!(bumps > 0.1, "dunes rise on the floor: {bumps}");
        assert_eq!(with_dunes(5.0, 9.0, 4.0, &p), 5.0, "a wall keeps its height");
        // the model's zone stays flat
        assert_eq!(with_dunes(0.0, 0.5, 0.5, &p), 0.0);
    }
}
